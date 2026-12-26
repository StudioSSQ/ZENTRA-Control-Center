//! Proxy HTTP transparente do ZENTRA Core (Fatias 4 e 5a).
//!
//! Encaminha a requisicao autenticada pela cadeia global (`derive_chain`) com
//! fallback D4: erros de conexao, 5xx, 429, 401/403 e 3xx passam para o proximo
//! provedor habilitado; outros 4xx (pedido do cliente) voltam como vieram sem
//! fallback. O fallback so acontece antes de enviar cabecalhos ao cliente: a
//! resposta e repassada em streaming (`bytes_stream` -> `StreamBody`), sem
//! coletar em memoria. Para permitir o reenvio do corpo ao proximo provedor, o
//! corpo da REQUISICAO e coletado em memoria ate `MAX_REQUEST_BODY_BYTES`
//! (acima disso: 413), e o corpo e reenviado do buffer em cada tentativa.
//!
//! Cabecalhos hop-by-hop sao removidos; `Host` e `Authorization` do cliente nao
//! sao repassados (o `Host` e definido pelo cliente HTTP de saida e o
//! `Authorization` e trocado pela credencial DPAPI do provedor).
//!
//! Nada aqui e logado com token, credencial ou corpo de requisicao/resposta.

use crate::zcore::providers::Provider;
use futures_util::TryStreamExt;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited, StreamBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_TYPE, HOST};
use hyper::{Request, Response, StatusCode};
use std::path::Path;
use std::time::Instant;

/// Corpo de resposta unificado do servidor do Core.
pub type RespBody = BoxBody<Bytes, std::io::Error>;

/// Limite do corpo de requisicao guardado para replay no fallback (16 MiB).
/// Acima disso a requisicao recebe 413 `{"error":"request body too large"}`.
pub const MAX_REQUEST_BODY_BYTES: usize = 16 * 1024 * 1024;

/// Tamanho maximo do nome de modelo registrado no evento `core-request-ok`.
const MAX_MODEL_LOG_CHARS: usize = 120;

/// Cabecalhos hop-by-hop que nunca sao repassados (RFC 9110 §7.6.1 + proxy-*).
pub const HOP_BY_HOP_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "transfer-encoding",
    "te",
    "trailer",
    "upgrade",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
];

fn is_hop_by_hop(name: &HeaderName) -> bool {
    let lower = name.as_str();
    HOP_BY_HOP_HEADERS.contains(&lower) || lower.starts_with("proxy-")
}

/// Resposta JSON pequena (corpos fixos, sem dado do usuario).
pub fn json_response(status: StatusCode, json: &str) -> Response<RespBody> {
    let body: RespBody = Full::new(Bytes::from(json.to_string()))
        .map_err(|never: std::convert::Infallible| match never {})
        .boxed();
    let mut response = Response::new(body);
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

/// Erro sanitizado para o cliente: `{"error":"<code>"}`. Nunca inclui stack,
/// caminho interno, token ou credencial.
pub fn json_error(status: StatusCode, code: &str) -> Response<RespBody> {
    json_response(status, &format!("{{\"error\":\"{code}\"}}"))
}

/// Extrai o token de `Authorization: Bearer <token>` (esquema sem distincao de
/// maiusculas). Retorna `None` quando ausente, malformado ou vazio.
pub fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, rest) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = rest.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

/// Remove o prefixo `/v1` que o Core expoe ao cliente (D11:
/// `http://127.0.0.1:8765/v1`). O provedor recebe `{base_url}` + caminho sem o
/// `/v1` do Core (ex.: base `https://host/v1` + `/chat/completions`). Caminhos
/// sem `/v1` seguem como vieram.
pub fn strip_core_prefix(path_and_query: &str) -> String {
    if path_and_query == "/v1" {
        return "/".to_string();
    }
    if let Some(rest) = path_and_query.strip_prefix("/v1/") {
        return format!("/{rest}");
    }
    if let Some(rest) = path_and_query.strip_prefix("/v1?") {
        return format!("/?{rest}");
    }
    path_and_query.to_string()
}

/// Monta o destino `{base_url}{path_and_query}` (ex.: `https://host/v1` +
/// `/chat/completions`). Barra final do base e normalizada.
pub fn build_upstream_url(base_url: &str, path_and_query: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if path_and_query.starts_with('/') {
        format!("{base}{path_and_query}")
    } else {
        format!("{base}/{path_and_query}")
    }
}

/// A requisicao do cliente tem corpo a encaminhar? (Content-Length > 0 ou
/// Transfer-Encoding presente). Em GET sem corpo nao anexamos body ao pedido de
/// saida para nao gerar chunked vazio.
pub fn request_has_body(headers: &HeaderMap) -> bool {
    let has_length = headers
        .get(hyper::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|n| n > 0)
        .unwrap_or(false);
    let has_te = headers.contains_key(hyper::header::TRANSFER_ENCODING);
    has_length || has_te
}

/// Cabecalhos do cliente que seguem para o provedor: tudo exceto hop-by-hop,
/// tokens listados em `Connection`, `Host`, `Authorization` (trocado pela
/// credencial do provedor), `Content-Length` (o cliente HTTP de saida define o
/// enquadramento a partir do corpo) e `Expect`.
pub fn filter_request_headers(headers: &HeaderMap) -> Vec<(HeaderName, HeaderValue)> {
    let mut skip: Vec<String> = headers
        .get_all(hyper::header::CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect();
    skip.sort();
    skip.dedup();
    let mut out = Vec::new();
    for (name, value) in headers.iter() {
        let lower = name.as_str();
        if is_hop_by_hop(name)
            || lower == HOST.as_str()
            || lower == AUTHORIZATION.as_str()
            || lower == hyper::header::CONTENT_LENGTH.as_str()
            || lower == "expect"
            || skip.iter().any(|token| token == lower)
        {
            continue;
        }
        out.push((name.clone(), value.clone()));
    }
    out
}

/// Cabecalhos da resposta do provedor que voltam ao cliente: tudo exceto
/// hop-by-hop e `Content-Length` (o corpo volta em streaming).
pub fn filter_response_headers(headers: &HeaderMap) -> Vec<(HeaderName, HeaderValue)> {
    let mut out = Vec::new();
    for (name, value) in headers.iter() {
        if is_hop_by_hop(name) || name.as_str() == hyper::header::CONTENT_LENGTH.as_str() {
            continue;
        }
        out.push((name.clone(), value.clone()));
    }
    out
}

/// Monta o cliente HTTP de saida: timeout de conexao de 30s, SEM timeout total
/// (streaming SSE pode durar muito), sem seguir redirecionamentos (3xx volta
/// ao cliente/fallback como veio).
pub fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Falha ao iniciar o cliente HTTP do Core.".to_string())
}

/// Motivo de fallback D4 para a resposta HTTP do provedor, ou `None` quando a
/// resposta deve voltar ao cliente sem tentar o proximo:
/// - 2xx → sucesso (`None`);
/// - 3xx → `Some("3xx")`;
/// - 429 → `Some("429")`; 401 → `Some("401")`; 403 → `Some("403")`;
/// - outros 5xx → `Some("http-5xx")`;
/// - outros 4xx (400, 404, 422, ...) e 1xx → `None` (pedido do cliente).
pub fn fallback_reason(status: StatusCode) -> Option<&'static str> {
    if status.is_success() {
        None
    } else if status.is_redirection() {
        Some("3xx")
    } else if status.as_u16() == 429 {
        Some("429")
    } else if status.as_u16() == 401 {
        Some("401")
    } else if status.as_u16() == 403 {
        Some("403")
    } else if status.is_server_error() {
        Some("http-5xx")
    } else {
        None
    }
}

fn skip_json_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    i
}

/// Fim (exclusivo) de uma string JSON que comeca em `start` (aspas).
fn scan_json_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// Fim (exclusivo) de um valor JSON qualquer a partir de `start`.
fn skip_json_value(bytes: &[u8], start: usize) -> Option<usize> {
    let i = skip_json_ws(bytes, start);
    match *bytes.get(i)? {
        b'"' => scan_json_string_end(bytes, i),
        b'{' | b'[' => {
            let mut depth: usize = 0;
            let mut j = i;
            while j < bytes.len() {
                match bytes[j] {
                    b'"' => {
                        j = scan_json_string_end(bytes, j)?;
                    }
                    b'{' | b'[' => {
                        depth += 1;
                        j += 1;
                    }
                    b'}' | b']' => {
                        depth = depth.saturating_sub(1);
                        j += 1;
                        if depth == 0 {
                            return Some(j);
                        }
                    }
                    _ => j += 1,
                }
            }
            None
        }
        _ => {
            let mut j = i;
            while j < bytes.len()
                && !matches!(bytes[j], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n')
            {
                j += 1;
            }
            if j == i {
                None
            } else {
                Some(j)
            }
        }
    }
}

/// Localiza o span (inicio, fim exclusivo) do valor string do campo `model`
/// no objeto JSON de nivel superior. Em chave duplicada, vale a ultima
/// ocorrencia (mesma regra do `serde_json::Value`). Ignora `model` aninhado.
fn top_level_model_string_span(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut i = skip_json_ws(bytes, 0);
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    let mut found = None;
    loop {
        i = skip_json_ws(bytes, i);
        if bytes.get(i) == Some(&b'}') {
            break;
        }
        let key_end = scan_json_string_end(bytes, i)?;
        let key: String = serde_json::from_slice(&bytes[i..key_end]).ok()?;
        i = skip_json_ws(bytes, key_end);
        if bytes.get(i) != Some(&b':') {
            return None;
        }
        i = skip_json_ws(bytes, i + 1);
        let value_start = i;
        let value_end = skip_json_value(bytes, value_start)?;
        if key == "model" && bytes.get(value_start) == Some(&b'"') {
            found = Some((value_start, value_end));
        }
        i = skip_json_ws(bytes, value_end);
        match bytes.get(i) {
            Some(b',') => i += 1,
            Some(b'}') => break,
            _ => return None,
        }
    }
    found
}

/// Fatia 6: aplica o alias de modelo do provedor ao corpo JSON da requisicao.
/// - corpo vazio, aliases vazios, content-type nao-JSON ou JSON invalido →
///   devolve o corpo original (pass-through);
/// - body sem `model` string ou sem alias para o nome pedido → original;
/// - com alias → substitui SOMENTE os bytes do valor de `model`, mantendo
///   todos os demais bytes do corpo exatamente como recebidos (espacos, ordem
///   das chaves, escapes e conteudo). O corpo original fica intacto para o
///   proximo provedor.
pub fn apply_model_alias(
    body: &Bytes,
    headers: &HeaderMap,
    aliases: &std::collections::BTreeMap<String, String>,
) -> Bytes {
    if body.is_empty() || aliases.is_empty() {
        return body.clone();
    }
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !content_type.is_empty() && !content_type.contains("json") {
        return body.clone();
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return body.clone();
    };
    let Some(current) = value.get("model").and_then(|m| m.as_str()) else {
        return body.clone();
    };
    let Some(target) = aliases.get(current).or_else(|| aliases.get(current.trim())) else {
        return body.clone();
    };
    let Some((start, end)) = top_level_model_string_span(body) else {
        return body.clone();
    };
    let Ok(replacement) = serde_json::to_vec(&serde_json::Value::String(target.clone())) else {
        return body.clone();
    };
    let mut out = Vec::with_capacity(body.len() - (end - start) + replacement.len());
    out.extend_from_slice(&body[..start]);
    out.extend_from_slice(&replacement);
    out.extend_from_slice(&body[end..]);
    Bytes::from(out)
}

/// Extrai o `model` do corpo JSON (pass-through) para o evento
/// `core-request-ok`. Sanitiza caracteres de controle e limita o tamanho.
pub fn extract_model(body: &Bytes, headers: &HeaderMap) -> Option<String> {
    if body.is_empty() {
        return None;
    }
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !content_type.is_empty() && !content_type.contains("json") {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let raw = value.get("model")?.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let sanitized: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_MODEL_LOG_CHARS)
        .collect();
    if sanitized.is_empty() {
        None
    } else {
        Some(sanitized)
    }
}

fn record_provider_error(root: &Path, provider_id: &str, reason: &str) {
    crate::diagnostics::record(
        root,
        "warn",
        "core",
        "proxy",
        "provider-error",
        "failure",
        &format!("Provedor {provider_id} indisponível ({reason})."),
    );
}

/// Evento D5 de fallback: metadados `from`, `to` e `reason` (sanitizados).
fn record_fallback(root: &Path, from: &str, to: &str, reason: &str) {
    crate::diagnostics::record(
        root,
        "info",
        "core",
        "proxy",
        "core-fallback",
        "fallback",
        &format!("Fallback de {from} para {to} (motivo: {reason})."),
    );
}

/// Evento D5 de requisicao concluida com sucesso (2xx). Sem corpo, sem token,
/// sem credencial; `model` e o nome passado pelo cliente (sanitizado).
fn record_request_ok(
    root: &Path,
    provider_id: &str,
    model: Option<&str>,
    status: u16,
    duration_ms: u128,
    fallbacks_used: u32,
) {
    crate::diagnostics::record(
        root,
        "info",
        "core",
        "proxy",
        "core-request-ok",
        "success",
        &format!(
            "Requisição concluída: provider={provider_id} status={status} model={} duration_ms={duration_ms} fallbacks={fallbacks_used}.",
            model.unwrap_or("-")
        ),
    );
}

/// Converte a resposta do provedor em resposta do Core: mesmo status,
/// cabecalhos filtrados e corpo em streaming (sem buffering).
fn build_client_response(upstream: reqwest::Response) -> Response<RespBody> {
    let status =
        StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let out_headers = filter_response_headers(upstream.headers());
    let stream = upstream
        .bytes_stream()
        .map_ok(Frame::data)
        .map_err(std::io::Error::other);
    let response_body: RespBody = BodyExt::boxed(StreamBody::new(stream));
    let mut response = Response::new(response_body);
    *response.status_mut() = status;
    for (name, value) in out_headers {
        response.headers_mut().append(name, value);
    }
    response
}

/// Encaminha `req` pela cadeia `chain` (habilitados em ordem) aplicando o
/// fallback D4. Ver o doc do modulo para as regras. `chain` vazia → 503
/// `{"error":"no provider configured"}` (o chamador tambem pode responder
/// antes).
pub async fn forward_with_fallback(
    client: &reqwest::Client,
    root: &Path,
    chain: &[&Provider],
    req: Request<Incoming>,
) -> Response<RespBody> {
    if chain.is_empty() {
        return json_error(StatusCode::SERVICE_UNAVAILABLE, "no provider configured");
    }
    let started = Instant::now();
    let (parts, body) = req.into_parts();
    // D4: o corpo da requisicao e coletado em memoria (limite MAX_REQUEST_BODY_BYTES)
    // para poder ser reenviado ao proximo provedor; a resposta continua em streaming.
    let limited = Limited::new(body, MAX_REQUEST_BODY_BYTES);
    let request_body = match limited.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(error) => {
            if error
                .downcast_ref::<http_body_util::LengthLimitError>()
                .is_some()
            {
                return json_error(StatusCode::PAYLOAD_TOO_LARGE, "request body too large");
            }
            return json_error(StatusCode::BAD_REQUEST, "invalid body");
        }
    };
    let model = extract_model(&request_body, &parts.headers);
    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let upstream_path = strip_core_prefix(path_and_query);
    let forward_headers = filter_request_headers(&parts.headers);
    let method = match reqwest::Method::from_bytes(parts.method.as_str().as_bytes()) {
        Ok(method) => method,
        Err(_) => return json_error(StatusCode::BAD_REQUEST, "invalid method"),
    };
    let has_body = !request_body.is_empty();

    let total = chain.len();
    let mut fallbacks_used: u32 = 0;
    let mut last_connection_code: Option<&'static str> = None;

    for (idx, provider) in chain.iter().enumerate() {
        let is_last = idx + 1 == total;
        let next_id = if is_last {
            ""
        } else {
            chain[idx + 1].id.as_str()
        };

        let credential = match crate::zcore::providers::get_credential(root, &provider.id) {
            Ok(Some(value)) if !value.is_empty() => value,
            Ok(_) => {
                record_provider_error(root, &provider.id, "sem credencial");
                last_connection_code = Some("provider not authenticated");
                if is_last {
                    break;
                }
                record_fallback(root, &provider.id, next_id, "no-credential");
                fallbacks_used += 1;
                continue;
            }
            Err(_) => {
                record_provider_error(root, &provider.id, "credencial ilegivel");
                last_connection_code = Some("provider not authenticated");
                if is_last {
                    break;
                }
                record_fallback(root, &provider.id, next_id, "no-credential");
                fallbacks_used += 1;
                continue;
            }
        };

        let url = build_upstream_url(&provider.base_url, &upstream_path);
        let mut builder = client.request(method.clone(), url);
        for (name, value) in &forward_headers {
            builder = builder.header(name.clone(), value.clone());
        }
        builder = builder.header(AUTHORIZATION, format!("Bearer {credential}"));
        if has_body {
            // Fatia 6: o alias e aplicado por provedor a partir do corpo
            // original bufferizado, para o fallback reaplicar o do proximo.
            let provider_body =
                apply_model_alias(&request_body, &parts.headers, &provider.model_aliases);
            builder = builder.body(provider_body);
        }

        let upstream = match builder.send().await {
            Ok(response) => response,
            Err(_) => {
                record_provider_error(root, &provider.id, "falha de conexão ou tempo esgotado");
                last_connection_code = Some("provider unavailable");
                if is_last {
                    break;
                }
                record_fallback(root, &provider.id, next_id, "connection-error");
                fallbacks_used += 1;
                continue;
            }
        };

        let status =
            StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        match fallback_reason(status) {
            None => {
                // 2xx (sucesso) ou 4xx nao-retentavel: devolve ao cliente como veio.
                if status.is_success() {
                    record_request_ok(
                        root,
                        &provider.id,
                        model.as_deref(),
                        status.as_u16(),
                        started.elapsed().as_millis(),
                        fallbacks_used,
                    );
                }
                return build_client_response(upstream);
            }
            Some(reason) => {
                if is_last {
                    // Ultimo provedor respondeu (ex.: 500/401): devolve a resposta dele.
                    return build_client_response(upstream);
                }
                record_fallback(root, &provider.id, next_id, reason);
                fallbacks_used += 1;
                continue;
            }
        }
    }

    // Todos falharam sem resposta final do ultimo provedor (conexao/credencial).
    if total == 1 {
        let code = last_connection_code.unwrap_or("provider unavailable");
        return json_error(StatusCode::BAD_GATEWAY, code);
    }
    json_error(StatusCode::BAD_GATEWAY, "all providers unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn extracts_bearer_token_case_insensitively() {
        assert_eq!(
            extract_bearer(&headers(&[("authorization", "Bearer abc123")])),
            Some("abc123".to_string())
        );
        assert_eq!(
            extract_bearer(&headers(&[("authorization", "bearer token-x")])),
            Some("token-x".to_string())
        );
        assert_eq!(
            extract_bearer(&headers(&[("authorization", "Basic abc")])),
            None
        );
        assert_eq!(
            extract_bearer(&headers(&[("authorization", "Bearer   ")])),
            None
        );
        assert_eq!(extract_bearer(&headers(&[])), None);
    }

    #[test]
    fn strips_core_v1_prefix_before_joining_provider_base() {
        assert_eq!(
            strip_core_prefix("/v1/chat/completions"),
            "/chat/completions"
        );
        assert_eq!(strip_core_prefix("/v1/models?x=1"), "/models?x=1");
        assert_eq!(strip_core_prefix("/v1"), "/");
        assert_eq!(strip_core_prefix("/v1?x=1"), "/?x=1");
        assert_eq!(strip_core_prefix("/v10/models"), "/v10/models");
        assert_eq!(strip_core_prefix("/health"), "/health");
    }

    #[test]
    fn joins_base_url_and_path() {
        assert_eq!(
            build_upstream_url("https://api.exemplo.invalid/v1", "/chat/completions"),
            "https://api.exemplo.invalid/v1/chat/completions"
        );
        assert_eq!(
            build_upstream_url("https://api.exemplo.invalid/v1/", "/models?x=1"),
            "https://api.exemplo.invalid/v1/models?x=1"
        );
        assert_eq!(
            build_upstream_url("https://api.exemplo.invalid", "/health"),
            "https://api.exemplo.invalid/health"
        );
    }

    #[test]
    fn filters_hop_by_hop_host_auth_and_connection_tokens() {
        let input = headers(&[
            ("host", "127.0.0.1:8765"),
            ("authorization", "Bearer client-token"),
            ("connection", "keep-alive, X-Hop-Token"),
            ("keep-alive", "timeout=5"),
            ("transfer-encoding", "chunked"),
            ("te", "trailers"),
            ("trailer", "Expires"),
            ("upgrade", "h2c"),
            ("proxy-authorization", "Basic xyz"),
            ("proxy-connection", "keep-alive"),
            ("content-length", "12"),
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("x-test", "abc"),
            ("x-hop-token", "should-not-pass"),
        ]);
        let kept: Vec<(String, String)> = filter_request_headers(&input)
            .into_iter()
            .map(|(n, v)| (n.to_string(), v.to_str().unwrap().to_string()))
            .collect();
        let names: Vec<&str> = kept.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"content-type"));
        assert!(names.contains(&"accept"));
        assert!(names.contains(&"x-test"));
        for blocked in [
            "host",
            "authorization",
            "connection",
            "keep-alive",
            "transfer-encoding",
            "te",
            "trailer",
            "upgrade",
            "proxy-authorization",
            "proxy-connection",
            "content-length",
            "x-hop-token",
        ] {
            assert!(!names.contains(&blocked), "nao deveria repassar {blocked}");
        }
    }

    #[test]
    fn filters_response_hop_by_hop_and_content_length() {
        let input = headers(&[
            ("content-type", "text/event-stream"),
            ("content-length", "99"),
            ("transfer-encoding", "chunked"),
            ("connection", "keep-alive"),
            ("cache-control", "no-cache"),
        ]);
        let names: Vec<String> = filter_response_headers(&input)
            .into_iter()
            .map(|(n, _)| n.to_string())
            .collect();
        assert!(names.contains(&"content-type".to_string()));
        assert!(names.contains(&"cache-control".to_string()));
        assert!(!names.contains(&"content-length".to_string()));
        assert!(!names.contains(&"transfer-encoding".to_string()));
        assert!(!names.contains(&"connection".to_string()));
    }

    #[test]
    fn detects_request_body_by_framing_headers() {
        assert!(!request_has_body(&headers(&[])));
        assert!(!request_has_body(&headers(&[("content-length", "0")])));
        assert!(request_has_body(&headers(&[("content-length", "5")])));
        assert!(request_has_body(&headers(&[(
            "transfer-encoding",
            "chunked"
        )])));
    }

    #[test]
    fn fallback_reason_mapping_matches_d4_rules() {
        let code = |n: u16| StatusCode::from_u16(n).unwrap();
        assert_eq!(fallback_reason(code(200)), None);
        assert_eq!(fallback_reason(code(204)), None);
        assert_eq!(fallback_reason(code(301)), Some("3xx"));
        assert_eq!(fallback_reason(code(429)), Some("429"));
        assert_eq!(fallback_reason(code(401)), Some("401"));
        assert_eq!(fallback_reason(code(403)), Some("403"));
        assert_eq!(fallback_reason(code(500)), Some("http-5xx"));
        assert_eq!(fallback_reason(code(503)), Some("http-5xx"));
        assert_eq!(fallback_reason(code(400)), None);
        assert_eq!(fallback_reason(code(404)), None);
        assert_eq!(fallback_reason(code(422)), None);
    }

    #[test]
    fn extracts_and_sanitizes_model_from_json_body() {
        let body = Bytes::from_static(b"{\"model\":\"meta/llama-3.1-70b\",\"messages\":[]}");
        let json = headers(&[("content-type", "application/json")]);
        assert_eq!(
            extract_model(&body, &json).as_deref(),
            Some("meta/llama-3.1-70b"),
            "barra no nome do modelo e aceita"
        );
        assert_eq!(
            extract_model(&body, &HeaderMap::new()).as_deref(),
            Some("meta/llama-3.1-70b")
        );
        assert_eq!(extract_model(&Bytes::new(), &json), None);
        let bad_ct = headers(&[("content-type", "text/plain")]);
        assert_eq!(extract_model(&body, &bad_ct), None);
        let no_model = Bytes::from_static(b"{\"messages\":[]}");
        assert_eq!(extract_model(&no_model, &json), None);
        let ctrl = Bytes::from_static("{\"model\":\"a\\nb\\u0000c\"}".as_bytes());
        assert_eq!(extract_model(&ctrl, &json).as_deref(), Some("abc"));
        let long = format!("{{\"model\":\"{}\"}}", "m".repeat(200));
        let extracted = extract_model(&Bytes::from(long), &json).unwrap();
        assert_eq!(extracted.chars().count(), MAX_MODEL_LOG_CHARS);
    }

    fn aliases(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn alias_replaces_model_and_keeps_other_keys() {
        let body = Bytes::from_static(
            b"{ \"stream\" : false, \"model\" : \"gpt-4\", \"messages\" : [ {\"role\":\"user\",\"content\":\"oi\"} ] }",
        );
        let json = headers(&[("content-type", "application/json")]);
        let mapped = apply_model_alias(&body, &json, &aliases(&[("gpt-4", "nemotron-3.5")]));
        let expected = Bytes::from_static(
            b"{ \"stream\" : false, \"model\" : \"nemotron-3.5\", \"messages\" : [ {\"role\":\"user\",\"content\":\"oi\"} ] }",
        );
        assert_eq!(
            mapped, expected,
            "somente o valor de model muda; demais bytes ficam intactos"
        );
        let value: serde_json::Value = serde_json::from_slice(&mapped).unwrap();
        assert_eq!(value["model"], "nemotron-3.5");
        assert_eq!(value["messages"][0]["content"], "oi");
        assert_eq!(value["stream"], false);
        // Chave `model` aninhada nao e alterada; so o campo de nivel superior.
        let nested =
            Bytes::from_static(b"{\"messages\":[{\"model\":\"gpt-4\"}],\"model\":\"gpt-4\"}");
        let mapped_nested = apply_model_alias(&nested, &json, &aliases(&[("gpt-4", "real")]));
        assert_eq!(
            mapped_nested,
            Bytes::from_static(b"{\"messages\":[{\"model\":\"gpt-4\"}],\"model\":\"real\"}")
        );
    }

    #[test]
    fn alias_not_found_passes_through() {
        let body = Bytes::from_static(b"{\"model\":\"outro-modelo\",\"messages\":[]}");
        let json = headers(&[("content-type", "application/json")]);
        let mapped = apply_model_alias(&body, &json, &aliases(&[("gpt-4", "nemotron-3.5")]));
        assert_eq!(mapped, body);
    }

    #[test]
    fn non_json_body_passes_through() {
        let body = Bytes::from_static(b"model=gpt-4&messages=oi");
        let form = headers(&[("content-type", "application/x-www-form-urlencoded")]);
        let mapped = apply_model_alias(&body, &form, &aliases(&[("gpt-4", "nemotron-3.5")]));
        assert_eq!(mapped, body);
        let text = headers(&[("content-type", "text/plain")]);
        assert_eq!(
            apply_model_alias(&body, &text, &aliases(&[("gpt-4", "x")])),
            body
        );
        let invalid_json = Bytes::from_static(b"{ nao e json");
        assert_eq!(
            apply_model_alias(
                &invalid_json,
                &headers(&[("content-type", "application/json")]),
                &aliases(&[("gpt-4", "x")])
            ),
            invalid_json
        );
    }

    #[test]
    fn empty_aliases_are_a_noop() {
        let body = Bytes::from_static(b"{\"model\":\"gpt-4\",\"messages\":[]}");
        let json = headers(&[("content-type", "application/json")]);
        let mapped = apply_model_alias(&body, &json, &aliases(&[]));
        assert_eq!(mapped, body);
        let no_model = Bytes::from_static(b"{\"messages\":[]}");
        assert_eq!(
            apply_model_alias(&no_model, &json, &aliases(&[("gpt-4", "x")])),
            no_model
        );
    }
}
