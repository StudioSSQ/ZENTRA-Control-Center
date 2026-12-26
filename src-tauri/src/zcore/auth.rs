//! Token de autenticacao do ZENTRA Core (zcore) — Fatia 2.
//!
//! Ciclo de vida do token unico do Core: geracao aleatoria (32 bytes via
//! `SystemFunction036`/advapi32), persistencia cifrada com DPAPI da conta
//! Windows atual em `<pasta de dados>/core.token`, validacao em tempo constante
//! e rotacao manual sem periodo de graca.
//!
//! Portabilidade: o blob DPAPI so decifra na mesma conta de usuario Windows
//! (e, na pratica, na mesma maquina); copiar `core.token` para outra conta ou
//! maquina nao permite recuperar o token (o arquivo e tratado como corrompido
//! e um novo token e criado).
//!
//! Nada aqui sobe servidor, registra comando Tauri ou expoe UI.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const TOKEN_FILE: &str = "core.token";
pub const TOKEN_SCHEMA_VERSION: u32 = 1;
pub const TOKEN_BYTES: usize = 32;
pub const TOKEN_HEX_LEN: usize = TOKEN_BYTES * 2;

/// Conteudo persistido em `core.token`: metadados + blob DPAPI em base64.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TokenFile {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    pub created_at_ms: u64,
    pub created_at: String,
    #[serde(default)]
    pub rotated_at_ms: u64,
    #[serde(default)]
    pub rotated_at: String,
    pub blob: String,
}

/// Estado publico do token para os consumidores (Fatias 3/4). `token` fica
/// apenas em memoria; nunca e escrito em claro nem vai para log.
#[derive(Clone, Debug, PartialEq)]
pub struct TokenState {
    pub token: String,
    pub created_at_ms: u64,
    pub created_at: String,
    pub rotated_at_ms: u64,
    pub rotated_at: String,
}

pub fn token_file(root: &Path) -> PathBuf {
    root.join(TOKEN_FILE)
}

// ---------------------------------------------------------------------------
// Aleatoriedade (Windows: RtlGenRandom; outros: stub de erro)
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[link(name = "advapi32")]
extern "system" {
    fn SystemFunction036(buffer: *mut u8, length: u32) -> u8;
}

#[cfg(windows)]
fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    if len == 0 || len > u32::MAX as usize {
        return Err("Tamanho inválido para geração aleatória.".to_string());
    }
    let mut buf = vec![0u8; len];
    let ok = unsafe { SystemFunction036(buf.as_mut_ptr(), len as u32) };
    if ok == 0 {
        return Err("Falha ao gerar bytes aleatórios do sistema.".to_string());
    }
    Ok(buf)
}

#[cfg(not(windows))]
fn random_bytes(_len: usize) -> Result<Vec<u8>, String> {
    Err("Geração de token disponível apenas no Windows.".to_string())
}

fn hex_encode_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn is_valid_token_format(token: &str) -> bool {
    token.len() == TOKEN_HEX_LEN
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Gera um token novo: 32 bytes aleatorios do sistema em 64 caracteres hex minusculos.
pub fn generate_token() -> Result<String, String> {
    let bytes = random_bytes(TOKEN_BYTES)?;
    Ok(hex_encode_lower(&bytes))
}

// ---------------------------------------------------------------------------
// Base64 local (sem dependencia nova)
// ---------------------------------------------------------------------------

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn b64_encode(input: &[u8]) -> String {
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64_TABLE[((n >> 18) & 63) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn b64_value(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some((c - b'A') as u32),
        b'a'..=b'z' => Some((c - b'a' + 26) as u32),
        b'0'..=b'9' => Some((c - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(crate) fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return Err("Conteúdo Base64 inválido (tamanho).".to_string());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().filter(|&&b| b == b'=').count();
        if pad > 2 {
            return Err("Conteúdo Base64 inválido (preenchimento).".to_string());
        }
        let mut n = 0u32;
        for (i, &b) in chunk.iter().enumerate() {
            let v = if b == b'=' {
                if i < 4 - pad {
                    return Err("Conteúdo Base64 inválido.".to_string());
                }
                0
            } else {
                b64_value(b).ok_or_else(|| "Conteúdo Base64 inválido.".to_string())?
            };
            n = (n << 6) | v;
        }
        out.push(((n >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if pad < 1 {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Comparacao em tempo constante
// ---------------------------------------------------------------------------

/// Igualdade em tempo constante para o mesmo tamanho; tamanhos diferentes
/// retornam `false` imediatamente (o tamanho do token e publico: 64 hex).
pub fn subtle_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Valida o token apresentado contra o token esperado (em tempo constante).
pub fn validate_token(presented: &str, expected: &str) -> bool {
    if !is_valid_token_format(expected) || !is_valid_token_format(presented) {
        return false;
    }
    subtle_eq(presented.as_bytes(), expected.as_bytes())
}

// ---------------------------------------------------------------------------
// Persistencia cifrada (DPAPI via backup.rs) e escrita atomica
// ---------------------------------------------------------------------------

fn record_event(root: &Path, operation: &str, detail: &str) {
    crate::diagnostics::record(root, "info", "core", "auth", operation, "success", detail);
}

fn build_file_file(
    token: &str,
    created_at_ms: u64,
    created_at: &str,
    rotated_at_ms: u64,
    rotated_at: &str,
) -> Result<TokenFile, String> {
    let protected = crate::backup::dpapi_protect_bytes(token.as_bytes())?;
    Ok(TokenFile {
        schema_version: TOKEN_SCHEMA_VERSION,
        created_at_ms,
        created_at: created_at.to_string(),
        rotated_at_ms,
        rotated_at: rotated_at.to_string(),
        blob: b64_encode(&protected),
    })
}

fn write_token_file(root: &Path, file: &TokenFile) -> Result<(), String> {
    let json = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    crate::settings::atomic_write(&token_file(root), json.as_bytes())
}

fn strip_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

/// Le `core.token` e devolve o token em claro (somente em memoria) se o
/// arquivo existir, o JSON for valido e o blob DPAPI decifrar para um token
/// bem formado. Caso contrario devolve `None`.
fn read_token_file(root: &Path) -> Option<TokenState> {
    let raw = fs::read_to_string(token_file(root)).ok()?;
    let parsed: TokenFile = serde_json::from_str(strip_bom(&raw)).ok()?;
    if parsed.schema_version != TOKEN_SCHEMA_VERSION {
        return None;
    }
    let protected = b64_decode(&parsed.blob).ok()?;
    let plain = crate::backup::dpapi_unprotect_bytes(&protected).ok()?;
    let token = String::from_utf8(plain).ok()?;
    if !is_valid_token_format(&token) {
        return None;
    }
    Some(TokenState {
        token,
        created_at_ms: parsed.created_at_ms,
        created_at: parsed.created_at,
        rotated_at_ms: parsed.rotated_at_ms,
        rotated_at: parsed.rotated_at,
    })
}

/// Carrega o token existente em `<pasta de dados>/core.token`; se o arquivo
/// nao existir, estiver corrompido ou nao decifrar (outra conta/maquina),
/// gera um token novo, grava e registra o evento `core-token-created`.
pub fn load_or_create_token(root: &Path) -> Result<TokenState, String> {
    if let Some(existing) = read_token_file(root) {
        return Ok(existing);
    }
    let token = generate_token()?;
    let ms = crate::settings::now_ms();
    let iso = crate::settings::format_iso_utc(ms);
    let file = build_file_file(&token, ms, &iso, ms, &iso)?;
    write_token_file(root, &file)?;
    record_event(
        root,
        "core-token-created",
        "Token de autenticação do Core criado e protegido por DPAPI.",
    );
    Ok(TokenState {
        token,
        created_at_ms: ms,
        created_at: iso.clone(),
        rotated_at_ms: ms,
        rotated_at: iso,
    })
}

/// Rotaciona o token: gera um novo, mantem `created_at`, atualiza
/// `rotated_at_ms`/`rotated_at` e substitui o blob. O token anterior deixa de
/// ser aceito imediatamente (sem periodo de graca). Cria o arquivo se ele
/// ainda nao existir. Se o arquivo existente estiver corrompido, comeca com
/// `created_at` novo (nesse caso o evento e `core-token-created`).
pub fn rotate_token(root: &Path) -> Result<TokenState, String> {
    let existing = read_token_file(root);
    let token = generate_token()?;
    let ms = crate::settings::now_ms();
    let iso = crate::settings::format_iso_utc(ms);
    let (created_ms, created_iso) = match &existing {
        Some(state) => (state.created_at_ms, state.created_at.clone()),
        None => (ms, iso.clone()),
    };
    let file = build_file_file(&token, created_ms, &created_iso, ms, &iso)?;
    write_token_file(root, &file)?;
    let (operation, detail) = if existing.is_some() {
        (
            "core-token-rotated",
            "Token de autenticação do Core rotacionado; token anterior invalidado.",
        )
    } else {
        (
            "core-token-created",
            "Token de autenticação do Core criado e protegido por DPAPI.",
        )
    };
    record_event(root, operation, detail);
    Ok(TokenState {
        token,
        created_at_ms: created_ms,
        created_at: created_iso,
        rotated_at_ms: ms,
        rotated_at: iso,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "zentra-zcore-auth-{}-{}-{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn is_hex64(value: &str) -> bool {
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    #[test]
    fn generates_64_lowercase_hex_from_32_bytes() {
        let first = generate_token().expect("token 1");
        let second = generate_token().expect("token 2");
        assert!(is_hex64(&first));
        assert!(is_hex64(&second));
        assert_eq!(first.len(), 64);
        assert_eq!(first.len() / 2, 32);
        assert_ne!(first, second, "dois tokens gerados devem ser diferentes");
    }

    #[test]
    fn creates_and_reloads_same_token() {
        let dir = test_dir("persist");
        let created = load_or_create_token(&dir).expect("criar token");
        assert!(is_hex64(&created.token));
        assert!(created.created_at_ms > 0);
        assert!(created.created_at.ends_with('Z'));
        assert!(token_file(&dir).exists());

        let raw = fs::read_to_string(token_file(&dir)).expect("ler core.token");
        let json: serde_json::Value = serde_json::from_str(&raw).expect("json valido");
        assert_eq!(json["schemaVersion"], 1);
        assert!(json["created_at_ms"].as_u64().unwrap() > 0);
        assert!(json["created_at"].as_str().unwrap().ends_with('Z'));
        assert!(json["blob"].as_str().unwrap().len() > 20);
        assert!(
            json.get("token").is_none(),
            "token em claro nao pode existir no JSON"
        );

        let reloaded = load_or_create_token(&dir).expect("reler token");
        assert_eq!(reloaded.token, created.token);
        assert_eq!(reloaded.created_at_ms, created.created_at_ms);
        assert_eq!(reloaded.created_at, created.created_at);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_correct_wrong_and_wrong_length() {
        let token = generate_token().expect("token");
        assert!(validate_token(&token, &token));
        let mut wrong = token.clone();
        wrong.replace_range(0..1, if token.starts_with('0') { "1" } else { "0" });
        assert!(!validate_token(&wrong, &token));
        assert!(!validate_token(&token[..63], &token));
        assert!(!validate_token("", &token));
        assert!(!validate_token("nao-e-token", &token));
        assert!(subtle_eq(b"abc", b"abc"));
        assert!(!subtle_eq(b"abc", b"abd"));
        assert!(!subtle_eq(b"abc", b"ab"));
    }

    #[test]
    fn rotation_changes_token_and_rejects_old_one() {
        let dir = test_dir("rotate");
        let first = load_or_create_token(&dir).expect("criar token");
        std::thread::sleep(std::time::Duration::from_millis(15));
        let rotated = rotate_token(&dir).expect("rotacionar");
        assert_ne!(rotated.token, first.token);
        assert!(is_hex64(&rotated.token));
        assert_eq!(rotated.created_at_ms, first.created_at_ms);
        assert_eq!(rotated.created_at, first.created_at);
        assert!(rotated.rotated_at_ms >= rotated.created_at_ms);
        assert!(
            rotated.rotated_at_ms > first.rotated_at_ms || rotated.rotated_at != first.rotated_at,
            "rotated_at deve mudar na rotacao"
        );
        assert!(
            !validate_token(&first.token, &rotated.token),
            "token antigo rejeitado"
        );
        assert!(validate_token(&rotated.token, &rotated.token));

        let reloaded = load_or_create_token(&dir).expect("reler apos rotacao");
        assert_eq!(reloaded.token, rotated.token);
        assert_eq!(reloaded.rotated_at_ms, rotated.rotated_at_ms);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dpapi_blob_does_not_contain_plaintext_token() {
        let dir = test_dir("dpapi");
        let state = load_or_create_token(&dir).expect("criar token");
        let raw = fs::read_to_string(token_file(&dir)).expect("ler core.token");
        assert!(
            !raw.contains(&state.token),
            "token em claro nao pode estar no arquivo"
        );
        let json: TokenFile = serde_json::from_str(&raw).expect("json");
        let protected = b64_decode(&json.blob).expect("base64");
        assert!(
            !protected
                .windows(state.token.len())
                .any(|w| w == state.token.as_bytes()),
            "bytes cifrados nao podem conter o token em claro"
        );
        let plain = crate::backup::dpapi_unprotect_bytes(&protected).expect("decifrar DPAPI");
        assert_eq!(String::from_utf8(plain).unwrap(), state.token);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_file_is_replaced_with_new_token() {
        let dir = test_dir("corrupt");
        fs::write(token_file(&dir), b"{ nao e json").unwrap();
        let state = load_or_create_token(&dir).expect("recriar token");
        assert!(is_hex64(&state.token));
        let reloaded = load_or_create_token(&dir).expect("reler");
        assert_eq!(reloaded.token, state.token);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_generation_fails_cleanly() {
        assert!(generate_token().is_err());
    }
}
