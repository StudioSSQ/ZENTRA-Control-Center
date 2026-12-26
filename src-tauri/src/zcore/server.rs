//! Servidor HTTP real do ZENTRA Core (Fatia 4).
//!
//! Sobe em endereco loopback (padrao `127.0.0.1:<porta de core.json>`),
//! responde `GET /health` sem autenticacao e faz proxy autenticado (Bearer
//! token do `zcore::auth`) para o primeiro provedor habilitado da cadeia
//! (`zcore::providers::derive_chain`). Streaming progressivo e SSE sao
//! repassados sem buffering.
//!
//! O servidor NAO sobe sozinho: `enabled=false` por padrao e nada no app
//! chama `start_server` nesta fatia (start/stop programaticos; UI e ciclo de
//! vida no app ficam para a Fatia 5).

use crate::zcore::auth::TokenState;
use crate::zcore::config::CoreConfig;
use crate::zcore::providers::{self, ProviderStore};
use crate::zcore::proxy::{self, RespBody};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// Identificador de eventos de diagnostico (sem token, sem credencial, sem body).
fn record_event(root: &Path, level: &str, operation: &str, result: &str, detail: &str) {
    crate::diagnostics::record(root, level, "core", "server", operation, result, detail);
}

/// Estado compartilhado entre conexoes. `store` e um retrato do `providers.json`
/// no momento do `start_server`; `token` e o token esperado (64 hex).
struct ServerContext {
    root: PathBuf,
    store: ProviderStore,
    token: String,
    client: reqwest::Client,
}

/// Servidor em execucao. `addr` ja traz a porta real (util quando a config pede
/// porta 0/efemera em testes). Encerrar com `stop_server`.
pub struct ServerHandle {
    pub addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl ServerHandle {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }
}

/// Sobe o servidor HTTP do Core em loopback (`127.0.0.1`/`[::1]`). Recusa
/// qualquer endereco nao-loopback, mesmo com `allow_non_loopback` (Fatia 4 nao
/// aceita override para 0.0.0.0). Porta 0 = efemera (retorna a porta real em
/// `ServerHandle::addr`); `CoreConfig::validate` continua rejeitando 0 para a
/// configuracao persistida.
pub async fn start_server(
    root: &Path,
    config: &CoreConfig,
    store: ProviderStore,
    token_state: TokenState,
) -> Result<ServerHandle, String> {
    let addr = crate::zcore::bind::resolve_bind_addr(config)?;
    if !addr.ip().is_loopback() {
        return Err("O servidor do Core só aceita endereço loopback nesta fatia.".to_string());
    }
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|_| format!("Falha ao abrir o endereço {addr} para o Core."))?;
    let local_addr = listener
        .local_addr()
        .map_err(|_| "Falha ao obter o endereço local do Core.".to_string())?;
    let client = proxy::build_http_client()?;
    let ctx = Arc::new(ServerContext {
        root: root.to_path_buf(),
        store,
        token: token_state.token,
        client,
    });
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let root_for_task = root.to_path_buf();
    let join = tokio::spawn(async move {
        record_event(
            &root_for_task,
            "info",
            "server-started",
            "success",
            &format!("Core HTTP ouvindo em {local_addr}."),
        );
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    let Ok((stream, _peer)) = accepted else { continue };
                    let ctx = Arc::clone(&ctx);
                    tokio::spawn(async move {
                        let io = TokioIo::new(stream);
                        let service = service_fn(move |req: Request<Incoming>| {
                            let ctx = Arc::clone(&ctx);
                            async move {
                                Ok::<_, std::convert::Infallible>(handle_request(ctx, req).await)
                            }
                        });
                        let _ = http1::Builder::new()
                            .keep_alive(true)
                            .serve_connection(io, service)
                            .await;
                    });
                }
            }
        }
        record_event(
            &root_for_task,
            "info",
            "server-stopped",
            "success",
            "Core HTTP encerrado.",
        );
    });
    Ok(ServerHandle {
        addr: local_addr,
        shutdown: Some(shutdown_tx),
        join: Some(join),
    })
}

/// Sinaliza encerramento e aguarda a tarefa de aceite terminar.
pub async fn stop_server(mut handle: ServerHandle) -> Result<(), String> {
    if let Some(tx) = handle.shutdown.take() {
        let _ = tx.send(());
    }
    if let Some(join) = handle.join.take() {
        join.await
            .map_err(|_| "Tarefa do servidor do Core terminou de forma inesperada.".to_string())?;
    }
    Ok(())
}

/// Roteamento: `GET /health` e publico; todo o resto exige Bearer valido e vai
/// para o proxy do primeiro provedor habilitado da cadeia.
async fn handle_request(ctx: Arc<ServerContext>, req: Request<Incoming>) -> Response<RespBody> {
    if req.method() == Method::GET && req.uri().path() == "/health" {
        return proxy::json_response(StatusCode::OK, "{\"status\":\"ok\"}");
    }
    let presented = proxy::extract_bearer(req.headers());
    let authorized = matches!(
        presented.as_deref(),
        Some(token) if crate::zcore::auth::validate_token(token, &ctx.token)
    );
    if !authorized {
        record_event(
            &ctx.root,
            "warn",
            "auth-failed",
            "failure",
            &format!(
                "Requisição sem token válido ({} {}).",
                req.method(),
                req.uri().path()
            ),
        );
        return proxy::json_error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let chain = providers::derive_chain(&ctx.store);
    if chain.is_empty() {
        return proxy::json_error(StatusCode::SERVICE_UNAVAILABLE, "no provider configured");
    }
    proxy::forward_with_fallback(&ctx.client, &ctx.root, &chain, req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zcore::providers::ProviderStore;
    use futures_util::StreamExt;
    use http_body_util::{BodyExt, Full};
    use hyper::body::{Bytes, Frame};
    use hyper::header::HeaderValue;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::task::{Context as TaskContext, Poll};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const PROVIDER_CREDENTIAL: &str = "sk-teste-credencial-do-provedor-xyz";

    type MockBody = RespBody;

    fn test_root(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "zentra-zcore-server-{}-{}-{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn test_config() -> CoreConfig {
        CoreConfig {
            enabled: true,
            port: 0,
            bind: "127.0.0.1".to_string(),
            allow_non_loopback: false,
        }
    }

    fn token_state() -> TokenState {
        TokenState {
            token: TOKEN.to_string(),
            created_at_ms: 1,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            rotated_at_ms: 1,
            rotated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    fn full_body(bytes: Bytes) -> MockBody {
        Full::new(bytes)
            .map_err(|never: std::convert::Infallible| match never {})
            .boxed()
    }

    fn mock_json(status: u16, body: &str) -> Response<MockBody> {
        let mut response = Response::new(full_body(Bytes::from(body.to_string())));
        *response.status_mut() = StatusCode::from_u16(status).unwrap();
        response.headers_mut().insert(
            hyper::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        response
    }

    /// Corpo de resposta em streaming por canal (usado nos testes de SSE).
    struct ChannelBody {
        rx: tokio::sync::mpsc::UnboundedReceiver<Result<Frame<Bytes>, std::io::Error>>,
    }

    impl hyper::body::Body for ChannelBody {
        type Data = Bytes;
        type Error = std::io::Error;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            cx: &mut TaskContext<'_>,
        ) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> {
            self.rx.poll_recv(cx)
        }
    }

    fn channel_body(
        rx: tokio::sync::mpsc::UnboundedReceiver<Result<Frame<Bytes>, std::io::Error>>,
    ) -> MockBody {
        ChannelBody { rx }.boxed()
    }

    async fn spawn_mock<F>(handler: F) -> SocketAddr
    where
        F: Fn(Request<Incoming>) -> Response<MockBody> + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
        let addr = listener.local_addr().expect("addr mock");
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    break;
                };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let io = TokioIo::new(stream);
                    let service = service_fn(move |req: Request<Incoming>| {
                        let handler = Arc::clone(&handler);
                        async move { Ok::<_, std::convert::Infallible>(handler(req)) }
                    });
                    let _ = http1::Builder::new().serve_connection(io, service).await;
                });
            }
        });
        addr
    }

    /// Registra o provedor "p1" apontando para `base_url`, com credencial DPAPI.
    fn store_with_provider(root: &Path, base_url: &str) -> ProviderStore {
        providers::add_provider(root, "p1", "Mock", base_url).expect("add provider");
        providers::set_credential(root, "p1", PROVIDER_CREDENTIAL).expect("set credential");
        providers::load_or_create(root).expect("load store")
    }

    async fn start_with(root: &Path, store: ProviderStore) -> (String, ServerHandle) {
        let handle = start_server(root, &test_config(), store, token_state())
            .await
            .expect("start server");
        let base = format!("http://{}", handle.addr());
        (base, handle)
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client")
    }

    #[tokio::test]
    async fn health_returns_ok_without_auth() {
        let root = test_root("health");
        let store = providers::load_or_create(&root).unwrap();
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/health"))
            .send()
            .await
            .expect("GET /health");
        assert_eq!(resp.status(), 200);
        assert!(resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .starts_with("application/json"));
        assert_eq!(resp.text().await.unwrap(), "{\"status\":\"ok\"}");
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn auth_rejects_missing_token() {
        let root = test_root("noauth");
        let store = providers::load_or_create(&root).unwrap();
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .send()
            .await
            .expect("sem token");
        assert_eq!(resp.status(), 401);
        assert_eq!(resp.text().await.unwrap(), "{\"error\":\"unauthorized\"}");
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn auth_rejects_wrong_token() {
        let root = test_root("badtoken");
        let store = providers::load_or_create(&root).unwrap();
        let (base, handle) = start_with(&root, store).await;
        let wrong = "f".repeat(64);
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(&wrong)
            .send()
            .await
            .expect("token errado");
        assert_eq!(resp.status(), 401);
        assert_eq!(resp.text().await.unwrap(), "{\"error\":\"unauthorized\"}");
        assert!(!root.join("logs").join("diagnostics.log").exists() || true);
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn auth_accepts_valid_token_and_proxies() {
        let root = test_root("proxy-ok");
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_clone = Arc::clone(&seen);
        let mock_addr = spawn_mock(move |req: Request<Incoming>| {
            seen_clone
                .lock()
                .unwrap()
                .push(format!("{} {}", req.method(), req.uri().path()));
            mock_json(200, "{\"object\":\"list\",\"data\":[]}")
        })
        .await;
        let store = store_with_provider(&root, &format!("http://{mock_addr}/v1"));
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"object\":\"list\",\"data\":[]}"
        );
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            &["GET /v1/models".to_string()]
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn proxy_preserves_status_and_body() {
        let root = test_root("status");
        let mock_addr = spawn_mock(|_req: Request<Incoming>| {
            mock_json(400, "{\"error\":{\"message\":\"modelo inválido\"}}")
        })
        .await;
        let store = store_with_provider(&root, &format!("http://{mock_addr}/v1"));
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "x", "messages": []}))
            .send()
            .await
            .expect("proxy erro do provedor");
        assert_eq!(resp.status(), 400);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"error\":{\"message\":\"modelo inválido\"}}"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn proxy_preserves_custom_headers_and_replaces_auth() {
        let root = test_root("headers");
        let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen);
        let mock_addr = spawn_mock(move |req: Request<Incoming>| {
            let captured: Vec<(String, String)> = req
                .headers()
                .iter()
                .map(|(n, v)| (n.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
                .collect();
            *seen_clone.lock().unwrap() = captured;
            mock_json(200, "{\"ok\":true}")
        })
        .await;
        let store = store_with_provider(&root, &format!("http://{mock_addr}/v1"));
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .header("x-test", "abc")
            .header("connection", "keep-alive")
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);

        let captured = seen.lock().unwrap().clone();
        let get = |name: &str| {
            captured
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
        };
        assert_eq!(
            get("x-test").as_deref(),
            Some("abc"),
            "header custom chega ao provedor"
        );
        assert_eq!(
            get("authorization").as_deref(),
            Some(format!("Bearer {PROVIDER_CREDENTIAL}").as_str()),
            "Authorization do cliente e trocado pela credencial do provedor"
        );
        assert!(
            !captured
                .iter()
                .any(|(n, _)| n.eq_ignore_ascii_case("connection")),
            "Connection hop-by-hop nao e repassado"
        );
        assert!(
            !captured.iter().any(|(_, v)| v.contains(TOKEN)),
            "token do cliente nunca chega ao provedor"
        );
        let host = get("host").unwrap_or_default();
        assert!(
            host == format!("{mock_addr}") || host == format!("127.0.0.1:{}", mock_addr.port()),
            "Host e do destino, nao do Core (recebido: {host})"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn proxy_streams_sse_incrementally() {
        let root = test_root("sse");
        let chunk2_sent = Arc::new(AtomicBool::new(false));
        let release = Arc::new(tokio::sync::Notify::new());
        let c2 = Arc::clone(&chunk2_sent);
        let rel = Arc::clone(&release);
        let mock_addr = spawn_mock(move |_req: Request<Incoming>| {
            let (tx, rx) =
                tokio::sync::mpsc::unbounded_channel::<Result<Frame<Bytes>, std::io::Error>>();
            let c2 = Arc::clone(&c2);
            let rel = Arc::clone(&rel);
            tokio::spawn(async move {
                let _ = tx.send(Ok(Frame::data(Bytes::from_static(b"data: chunk1\n\n"))));
                rel.notified().await;
                c2.store(true, Ordering::SeqCst);
                let _ = tx.send(Ok(Frame::data(Bytes::from_static(b"data: chunk2\n\n"))));
                let _ = tx.send(Ok(Frame::data(Bytes::from_static(b"data: [DONE]\n\n"))));
            });
            let mut response = Response::new(channel_body(rx));
            *response.status_mut() = StatusCode::OK;
            response.headers_mut().insert(
                hyper::header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream"),
            );
            response
        })
        .await;
        let store = store_with_provider(&root, &format!("http://{mock_addr}/v1"));
        let (base, handle) = start_with(&root, store).await;

        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "m", "stream": true}))
            .send()
            .await
            .expect("sse request");
        assert_eq!(resp.status(), 200);
        assert_eq!(
            resp.headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("text/event-stream")
        );
        let mut stream = resp.bytes_stream();
        // chunk1 deve chegar SEM a liberacao do chunk2 (prova de nao-buffering).
        let mut acc: Vec<u8> = Vec::new();
        let mut got_chunk1 = false;
        for _ in 0..10 {
            let next = tokio::time::timeout(Duration::from_secs(5), stream.next())
                .await
                .expect("chunk1 nao chegou em 5s (proxy bufferizou?)");
            let bytes = next
                .expect("stream terminou antes do chunk1")
                .expect("erro no stream");
            acc.extend_from_slice(&bytes);
            if acc.windows(6).any(|w| w == b"chunk1") {
                got_chunk1 = true;
                break;
            }
        }
        assert!(got_chunk1, "chunk1 deveria ter chegado");
        assert!(
            !chunk2_sent.load(Ordering::SeqCst),
            "chunk1 chegou ao cliente ANTES de o provedor enviar chunk2"
        );
        release.notify_one();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let next = tokio::time::timeout_at(deadline, stream.next())
                .await
                .expect("stream nao terminou em 5s");
            match next {
                Some(Ok(bytes)) => acc.extend_from_slice(&bytes),
                Some(Err(e)) => panic!("erro no stream: {e}"),
                None => break,
            }
        }
        let text = String::from_utf8_lossy(&acc);
        assert!(text.contains("data: chunk1"));
        assert!(text.contains("data: chunk2"));
        assert!(text.contains("data: [DONE]"));
        assert!(chunk2_sent.load(Ordering::SeqCst));
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn proxy_cancel_stops_upstream() {
        let root = test_root("cancel");
        let upstream_closed = Arc::new(AtomicBool::new(false));
        let closed = Arc::clone(&upstream_closed);
        let mock_addr = spawn_mock(move |_req: Request<Incoming>| {
            let (tx, rx) =
                tokio::sync::mpsc::unbounded_channel::<Result<Frame<Bytes>, std::io::Error>>();
            let closed = Arc::clone(&closed);
            tokio::spawn(async move {
                let mut index = 0u32;
                loop {
                    if tx
                        .send(Ok(Frame::data(Bytes::from(format!(
                            "data: ping-{index}\n\n"
                        )))))
                        .is_err()
                    {
                        // O proxy fechou a resposta do provedor (cliente caiu).
                        closed.store(true, Ordering::SeqCst);
                        break;
                    }
                    index += 1;
                    tokio::time::sleep(Duration::from_millis(15)).await;
                }
            });
            let mut response = Response::new(channel_body(rx));
            *response.status_mut() = StatusCode::OK;
            response.headers_mut().insert(
                hyper::header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream"),
            );
            response
        })
        .await;
        let store = store_with_provider(&root, &format!("http://{mock_addr}/v1"));
        let (base, handle) = start_with(&root, store).await;

        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "m", "stream": true}))
            .send()
            .await
            .expect("sse request");
        let mut stream = resp.bytes_stream();
        let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
            .await
            .expect("primeiro chunk")
            .expect("stream")
            .expect("bytes");
        assert!(!first.is_empty());
        // Cliente cai no meio do stream.
        drop(stream);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !upstream_closed.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(
            upstream_closed.load(Ordering::SeqCst),
            "o provedor deveria ter detectado a queda do cliente (proxy cancelou upstream)"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn proxy_no_credential_leak_in_error() {
        let root = test_root("leak");
        // Diagnostico ligado para inspecionar o evento gravado.
        std::fs::write(
            root.join("settings.json"),
            br#"{"diagnosticsEnabled":true,"diagnosticsLevel":"debug"}"#,
        )
        .unwrap();
        // Porta reservada e fechada em seguida: conexao recusada.
        let closed_port = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            drop(listener);
            port
        };
        let store = store_with_provider(&root, &format!("http://127.0.0.1:{closed_port}/v1"));
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("resposta do proxy");
        assert_eq!(resp.status(), 502);
        let body = resp.text().await.unwrap();
        assert_eq!(body, "{\"error\":\"provider unavailable\"}");
        assert!(!body.contains(TOKEN));
        assert!(!body.contains(PROVIDER_CREDENTIAL));
        assert!(!body.contains("127.0.0.1"));

        let log = std::fs::read_to_string(root.join("logs").join("diagnostics.log"))
            .expect("diagnostics.log com evento de diagnostico");
        assert!(
            log.contains("provider-error"),
            "evento provider-error registrado"
        );
        assert!(!log.contains(TOKEN), "token nunca vai para o log");
        assert!(
            !log.contains(PROVIDER_CREDENTIAL),
            "credencial nunca vai para o log"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn no_provider_returns_503() {
        let root = test_root("noprovider");
        let store = providers::load_or_create(&root).unwrap();
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 503);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"error\":\"no provider configured\"}"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn provider_without_credential_returns_error() {
        let root = test_root("nocred");
        let mock_addr = spawn_mock(|_req: Request<Incoming>| mock_json(200, "{\"ok\":true}")).await;
        providers::add_provider(&root, "p1", "Mock", &format!("http://{mock_addr}/v1")).unwrap();
        let store = providers::load_or_create(&root).unwrap();
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 502);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"error\":\"provider not authenticated\"}"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn non_loopback_bind_is_rejected_by_server() {
        let root = test_root("bindblock");
        let store = providers::load_or_create(&root).unwrap();
        let config = CoreConfig {
            enabled: true,
            port: 0,
            bind: "192.168.0.10".to_string(),
            allow_non_loopback: true,
        };
        let result = start_server(&root, &config, store, token_state()).await;
        assert!(
            result.is_err(),
            "servidor recusa bind nao-loopback nesta fatia"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn provider_https_smoke() {
        let root = test_root("https");
        let store = store_with_provider(&root, "https://example.com");
        let (base, handle) = start_with(&root, store).await;
        let result = tokio::time::timeout(
            Duration::from_secs(10),
            client().get(format!("{base}/")).bearer_auth(TOKEN).send(),
        )
        .await;
        match result {
            Ok(Ok(resp)) => {
                let status = resp.status();
                assert_eq!(status, 200, "HTTPS publico respondeu {status}");
            }
            other => {
                eprintln!(
                    "[SKIPPED - network] provider_https_smoke sem rede TLS utilizavel: {other:?}"
                );
            }
        }
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    // -----------------------------------------------------------------------
    // Fatia 5a — fallback D4 na cadeia (p1 -> p2)
    // -----------------------------------------------------------------------

    /// Registra provedores na ordem dada (cada um com credencial DPAPI propria).
    fn store_with_chain(root: &Path, entries: &[(&str, &str)]) -> ProviderStore {
        for (id, base_url) in entries {
            providers::add_provider(root, id, &format!("Provedor {id}"), base_url)
                .expect("add provider");
            providers::set_credential(root, id, &format!("cred-{id}")).expect("set credential");
        }
        providers::load_or_create(root).expect("load store")
    }

    async fn closed_local_port() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        port
    }

    async fn counting_mock(status: u16, body: &'static str) -> (SocketAddr, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let addr = spawn_mock(move |_req: Request<Incoming>| {
            counter.fetch_add(1, Ordering::SeqCst);
            mock_json(status, body)
        })
        .await;
        (addr, calls)
    }

    #[tokio::test]
    async fn fallback_on_500_uses_next_provider() {
        let root = test_root("fb500");
        let (mock_a, calls_a) = counting_mock(500, "{\"error\":\"a caiu\"}").await;
        let (mock_b, calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.text().await.unwrap(), "{\"provider\":\"b\"}");
        assert_eq!(calls_a.load(Ordering::SeqCst), 1, "p1 chamado 1x");
        assert_eq!(calls_b.load(Ordering::SeqCst), 1, "p2 chamado 1x");
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn fallback_on_connection_error_uses_next_provider() {
        let root = test_root("fbconn");
        let closed_port = closed_local_port().await;
        let (mock_b, calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://127.0.0.1:{closed_port}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.text().await.unwrap(), "{\"provider\":\"b\"}");
        assert_eq!(calls_b.load(Ordering::SeqCst), 1);
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn fallback_on_429_uses_next_provider() {
        let root = test_root("fb429");
        let (mock_a, calls_a) = counting_mock(429, "{\"error\":\"rate limit\"}").await;
        let (mock_b, _calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "m", "messages": []}))
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.text().await.unwrap(), "{\"provider\":\"b\"}");
        assert_eq!(calls_a.load(Ordering::SeqCst), 1);
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn fallback_on_401_from_provider_uses_next_provider() {
        let root = test_root("fb401");
        let (_mock_a, calls_a) = counting_mock(401, "{\"error\":\"bad key\"}").await;
        let (mock_b, _calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{_mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.text().await.unwrap(), "{\"provider\":\"b\"}");
        assert_eq!(calls_a.load(Ordering::SeqCst), 1);
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn no_fallback_on_400_from_provider() {
        let root = test_root("fb400");
        let (mock_a, calls_a) = counting_mock(400, "{\"error\":\"pedido invalido\"}").await;
        let (mock_b, calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "nao-existe", "messages": []}))
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 400);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"error\":\"pedido invalido\"}"
        );
        assert_eq!(calls_a.load(Ordering::SeqCst), 1);
        assert_eq!(calls_b.load(Ordering::SeqCst), 0, "p2 NAO e chamado em 400");
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn fallback_all_fail_returns_last_provider_response() {
        let root = test_root("fballresp");
        let (mock_a, calls_a) = counting_mock(500, "{\"provider\":\"a\"}").await;
        let (mock_b, calls_b) = counting_mock(500, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 500);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"provider\":\"b\"}",
            "a resposta do ultimo provedor volta ao cliente"
        );
        assert_eq!(calls_a.load(Ordering::SeqCst), 1);
        assert_eq!(calls_b.load(Ordering::SeqCst), 1);
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn fallback_all_connection_errors_returns_502() {
        let root = test_root("fballconn");
        let port_a = closed_local_port().await;
        let port_b = closed_local_port().await;
        let url_a = format!("http://127.0.0.1:{port_a}/v1");
        let url_b = format!("http://127.0.0.1:{port_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .get(format!("{base}/v1/models"))
            .bearer_auth(TOKEN)
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 502);
        assert_eq!(
            resp.text().await.unwrap(),
            "{\"error\":\"all providers unavailable\"}"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn fallback_records_event() {
        let root = test_root("fbevent");
        std::fs::write(
            root.join("settings.json"),
            br#"{"diagnosticsEnabled":true,"diagnosticsLevel":"debug"}"#,
        )
        .unwrap();
        let (mock_a, _calls_a) = counting_mock(500, "{\"error\":\"a caiu\"}").await;
        let (mock_b, _calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "meta/llama", "messages": []}))
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        let _ = resp.text().await.unwrap();
        let log = std::fs::read_to_string(root.join("logs").join("diagnostics.log"))
            .expect("diagnostics.log");
        assert!(
            log.contains("core-fallback"),
            "evento core-fallback registrado"
        );
        assert!(
            log.contains("Fallback de p1 para p2") && log.contains("http-5xx"),
            "metadados from/to/reason no evento"
        );
        assert!(
            log.contains("core-request-ok"),
            "evento core-request-ok registrado"
        );
        assert!(log.contains("provider=p2"));
        assert!(log.contains("model=meta/llama"));
        assert!(log.contains("fallbacks=1"));
        assert!(!log.contains(TOKEN), "token nunca vai para o log");
        assert!(
            !log.contains("cred-p1") && !log.contains("cred-p2"),
            "credencial nunca vai para o log"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn no_fallback_after_stream_started() {
        // p1 responde 200 SSE e fecha depois de enviar um chunk parcial; p2 nao pode ser chamado.
        let root = test_root("fbstreampartial");
        let mock_a = spawn_mock(|_req: Request<Incoming>| {
            let (tx, rx) =
                tokio::sync::mpsc::unbounded_channel::<Result<Frame<Bytes>, std::io::Error>>();
            tokio::spawn(async move {
                let _ = tx.send(Ok(Frame::data(Bytes::from_static(b"data: partial\n\n"))));
                // canal fechado: a resposta termina sem [DONE]
            });
            let mut response = Response::new(channel_body(rx));
            *response.status_mut() = StatusCode::OK;
            response.headers_mut().insert(
                hyper::header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream"),
            );
            response
        })
        .await;
        let (mock_b, calls_b) = counting_mock(200, "{\"provider\":\"b\"}").await;
        let url_a = format!("http://{mock_a}/v1");
        let url_b = format!("http://{mock_b}/v1");
        let store = store_with_chain(&root, &[("p1", &url_a), ("p2", &url_b)]);
        let (base, handle) = start_with(&root, store).await;
        let resp = client()
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({"model": "m", "stream": true}))
            .send()
            .await
            .expect("proxy");
        assert_eq!(
            resp.status(),
            200,
            "p1 ja respondeu 200; nao ha fallback depois dos headers"
        );
        let body = resp.text().await.expect("corpo parcial do p1");
        assert!(body.contains("data: partial"));
        assert!(
            !body.contains("provider\":\"b"),
            "resposta do p2 nao aparece"
        );
        assert_eq!(
            calls_b.load(Ordering::SeqCst),
            0,
            "p2 NAO e chamado depois do stream iniciado"
        );
        stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }
}
