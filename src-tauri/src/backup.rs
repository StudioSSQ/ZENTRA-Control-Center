//! Backups seletivos no formato versionado `.zentra-backup` (v1 legado e v2 com DPAPI).
//!
//! A v2 protege o payload com DPAPI (conta Windows atual), cobre os metadados com
//! `headerHash` e inclui `manifest` sem hashes do conteudo em claro. A v1 continua
//! restauravel por retrocompatibilidade (sem criptografia) e recebe `headerHash`.

use crate::settings::{self, atomic_write, format_iso_utc, format_stamp, now_ms, APP_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const BACKUP_FORMAT: &str = "zentra-backup";
pub const BACKUP_FORMAT_VERSION: u32 = 1;
pub const BACKUP_FORMAT_VERSION_V2: u32 = 2;
const MAX_BACKUP_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CATEGORY_FILES: usize = 2000;
/// Retencao: mantem ate 10 backups mais recentes por tipo (normais e pre-restore em pools separados).
const BACKUP_RETENTION_PER_POOL: usize = 10;
const BACKUP_EXT: &str = ".zentra-backup";

#[derive(Clone, Copy)]
struct CategoryDef {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    path: &'static str,
    is_dir: bool,
}

const CATEGORIES: &[CategoryDef] = &[
    CategoryDef {
        id: "preferences",
        label: "Preferências",
        description: "Configurações gerais: idioma, dicas, comportamento e diagnóstico.",
        path: "settings.json",
        is_dir: false,
    },
    CategoryDef {
        id: "providers",
        label: "Provedores",
        description: "Configuração dos provedores, sem credenciais, incluída no pacote.",
        path: "providers.json",
        is_dir: false,
    },
    CategoryDef {
        id: "routingChains",
        label: "Cadeias de roteamento",
        description: "Cadeias de modelos e alternativas (ainda não persistidas nesta versão).",
        path: "routing.json",
        is_dir: false,
    },
    CategoryDef {
        id: "connectedApps",
        label: "Aplicativos conectados",
        description: "Manifestos externos de clientes em ...\\manifests.",
        path: "manifests",
        is_dir: true,
    },
    CategoryDef {
        id: "visualProfiles",
        label: "Perfis visuais",
        description: "Tema e cor de destaque do ZENTRA.",
        path: "appearance.json",
        is_dir: false,
    },
    CategoryDef {
        id: "sessionHistory",
        label: "Histórico de sessões",
        description: "Sessões locais do ZENTRA (ainda não produzidas nesta versão).",
        path: "sessions",
        is_dir: true,
    },
    CategoryDef {
        id: "logs",
        label: "Logs e diagnósticos",
        description: "Registro estruturado de eventos de diagnóstico.",
        path: "logs/diagnostics.log",
        is_dir: false,
    },
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCategorySummary {
    pub id: String,
    pub label: String,
    pub description: String,
    pub item_count: u32,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupIntegrity {
    pub algorithm: String,
    pub digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPackage {
    pub format: String,
    pub format_version: u32,
    pub created_at: String,
    pub created_at_ms: u64,
    pub app_version: String,
    pub encrypted: bool,
    pub contains_credentials: bool,
    pub categories: Vec<BackupCategorySummary>,
    pub payload: BTreeMap<String, BTreeMap<String, String>>,
    pub integrity: BackupIntegrity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_hash: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupEncryption {
    pub method: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifestFile {
    pub path: String,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifestV2 {
    pub files: Vec<BackupManifestFile>,
    pub count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupPackageV2 {
    pub format: String,
    pub version: u32,
    pub encryption: BackupEncryption,
    pub created_at: String,
    pub created_at_ms: u64,
    pub app_version: String,
    pub contains_credentials: bool,
    pub manifest: BackupManifestV2,
    #[serde(rename = "payload_b64")]
    pub payload_b64: String,
    pub header_hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EncryptedPayload {
    pub categories: Vec<BackupCategorySummary>,
    pub payload: BTreeMap<String, BTreeMap<String, String>>,
}

enum LoadedPackage {
    V1(BackupPackage),
    V2 {
        pkg: BackupPackageV2,
        inner: EncryptedPayload,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub created_at: String,
    pub digest: String,
    pub categories: Vec<BackupCategorySummary>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupListItem {
    pub file_name: String,
    pub size_bytes: u64,
    pub modified_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionCategory {
    pub id: String,
    pub label: String,
    pub description: String,
    pub item_count: u32,
    pub bytes: u64,
    pub current_item_count: u32,
    pub current_exists: bool,
    pub conflict: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInspection {
    pub file_name: String,
    pub size_bytes: u64,
    pub valid: bool,
    pub integrity_ok: bool,
    pub error: Option<String>,
    pub format: String,
    pub format_version: u32,
    pub created_at: String,
    pub app_version: String,
    pub encrypted: bool,
    pub encryption_method: String,
    pub contains_credentials: bool,
    pub stored_digest: String,
    pub computed_digest: String,
    pub warnings: Vec<String>,
    pub categories: Vec<InspectionCategory>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredCategory {
    pub id: String,
    pub label: String,
    pub files_written: u32,
    pub items_in_backup: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub file_name: String,
    pub restored: Vec<RestoredCategory>,
    pub files_written: u32,
    pub safety_backup: String,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Base64 proprio (sem dependencia adicional)
// ---------------------------------------------------------------------------

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(input: &[u8]) -> String {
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

fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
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
// Integridade
// ---------------------------------------------------------------------------

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn compute_digest(pkg: &BackupPackage) -> String {
    let mut material = String::new();
    material.push_str(&pkg.format);
    material.push('\n');
    material.push_str(&pkg.format_version.to_string());
    material.push('\n');
    material.push_str(&pkg.created_at);
    material.push('\n');
    material.push_str(&pkg.app_version);
    material.push('\n');
    material.push_str(&serde_json::to_string(&pkg.categories).unwrap_or_default());
    material.push('\n');
    material.push_str(&serde_json::to_string(&pkg.payload).unwrap_or_default());
    sha256_hex(material.as_bytes())
}

/// Hash canonico dos metadados da v1: cobre encrypted, containsCredentials,
/// createdAtMs e o SHA-256 do payload Base64.
fn header_hash_v1(pkg: &BackupPackage) -> String {
    let payload_sha = sha256_hex(
        serde_json::to_string(&pkg.payload)
            .unwrap_or_default()
            .as_bytes(),
    );
    let material = serde_json::json!({
        "version": pkg.format_version,
        "encrypted": pkg.encrypted,
        "containsCredentials": pkg.contains_credentials,
        "createdAtMs": pkg.created_at_ms,
        "payloadSha256": payload_sha,
    });
    sha256_hex(material.to_string().as_bytes())
}

/// Hash canonico dos metadados da v2: cobre version, encryption,
/// containsCredentials, createdAtMs e o SHA-256 do payload cifrado em Base64.
fn header_hash_v2(pkg: &BackupPackageV2) -> String {
    let payload_sha = sha256_hex(pkg.payload_b64.as_bytes());
    let material = serde_json::json!({
        "version": pkg.version,
        "encryption": pkg.encryption,
        "containsCredentials": pkg.contains_credentials,
        "createdAtMs": pkg.created_at_ms,
        "payloadSha256": payload_sha,
    });
    sha256_hex(material.to_string().as_bytes())
}

// ---------------------------------------------------------------------------
// DPAPI (protege/decifra com a conta Windows atual)
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(crate) fn dpapi_protect_bytes(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    if data.len() > u32::MAX as usize {
        return Err("Dados grandes demais para DPAPI.".to_string());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("Falha ao proteger os dados com DPAPI: {e}"))?;
    }
    let result = if output.pbData.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() }
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
    }
    Ok(result)
}

#[cfg(windows)]
pub(crate) fn dpapi_unprotect_bytes(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    if data.len() > u32::MAX as usize {
        return Err("Dados grandes demais para DPAPI.".to_string());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("Falha ao decifrar os dados com DPAPI: {e}"))?;
    }
    let result = if output.pbData.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() }
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
    }
    Ok(result)
}

#[cfg(not(windows))]
pub(crate) fn dpapi_protect_bytes(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("DPAPI disponível apenas no Windows.".to_string())
}

#[cfg(not(windows))]
pub(crate) fn dpapi_unprotect_bytes(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("DPAPI disponível apenas no Windows.".to_string())
}

fn json_has_secret_field(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(key, item)| {
            let lower = key.to_lowercase();
            let is_secret_name = matches!(
                lower.as_str(),
                "apikey" | "api_key" | "api-key" | "token" | "secret" | "password" | "senha"
            );
            let non_empty = match item {
                Value::String(s) => !s.trim().is_empty(),
                Value::Null => false,
                Value::Bool(b) => *b,
                Value::Number(_) => true,
                Value::Array(a) => !a.is_empty(),
                Value::Object(o) => !o.is_empty(),
            };
            (is_secret_name && non_empty) || json_has_secret_field(item)
        }),
        Value::Array(items) => items.iter().any(json_has_secret_field),
        _ => false,
    }
}

/// Detecta campos de credencial nao vazios (apiKey/token/secret/password/senha)
/// em um JSON. Usado para marcar `containsCredentials` e para proteger a copia
/// legada de `providers.json` na migracao.
pub(crate) fn bytes_contain_secret_fields(data: &[u8]) -> bool {
    serde_json::from_slice::<Value>(data)
        .map(|value| json_has_secret_field(&value))
        .unwrap_or(false)
}

fn payload_contains_credentials(payload: &BTreeMap<String, BTreeMap<String, String>>) -> bool {
    let Some(files) = payload.get("providers") else {
        return false;
    };
    for (key, encoded) in files {
        if key == "providers.json" {
            if let Ok(bytes) = b64_decode(encoded) {
                if bytes_contain_secret_fields(&bytes) {
                    return true;
                }
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Caminhos e validacao
// ---------------------------------------------------------------------------

fn sanitize_label(label: Option<&str>) -> String {
    let raw = label.unwrap_or("").trim();
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == ' ' || ch == '-' || ch == '_') && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "backup".to_string()
    } else {
        trimmed
    }
}

fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.contains("..")
}

fn is_safe_relative(path: &str) -> bool {
    if path.is_empty()
        || path.len() > 260
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
    {
        return false;
    }
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.starts_with('.')
            && part.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '-' | '_' | '.' | ' ' | '@' | '+' | '(' | ')')
            })
    })
}

fn backup_path(root: &Path, file_name: &str) -> Result<PathBuf, String> {
    if !is_plain_file_name(file_name) || !file_name.to_lowercase().ends_with(".zentra-backup") {
        return Err(
            "Nome de backup inválido. Use apenas o nome do arquivo gerado pelo ZENTRA.".to_string(),
        );
    }
    let path = settings::backups_dir(root).join(file_name);
    if !path.is_file() {
        return Err(format!("Backup não encontrado: {file_name}"));
    }
    Ok(path)
}

fn unique_backup_path(root: &Path, label: Option<&str>, created_ms: u64) -> PathBuf {
    let dir = settings::backups_dir(root);
    let base = format!("{}-{}", sanitize_label(label), format_stamp(created_ms));
    let mut candidate = dir.join(format!("{base}.zentra-backup"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{base}-{n}.zentra-backup"));
        n += 1;
    }
    candidate
}

/// Classifica o arquivo em um pool de retencao. Retorna `None` para o que e
/// permanente (`migration-*`) ou nao e backup.
fn backup_pool(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_lowercase();
    if !lower.ends_with(BACKUP_EXT) {
        return None;
    }
    if lower.starts_with("migration-") {
        return None;
    }
    if lower.starts_with("pre-restore-") {
        Some("pre-restore")
    } else {
        Some("backup")
    }
}

/// Sufixo numerico de colisao do nome (`...-2.zentra-backup` -> 2). O carimbo de
/// hora tem sempre 6 digitos; o sufixo tem ate 4.
fn name_collision_suffix(file_name: &str) -> u64 {
    let stem = file_name.strip_suffix(BACKUP_EXT).unwrap_or(file_name);
    let Some(last) = stem.rsplit('-').next() else {
        return 0;
    };
    if last.len() <= 4 && last.chars().all(|c| c.is_ascii_digit()) {
        last.parse::<u64>().unwrap_or(0)
    } else {
        0
    }
}

type BackupPoolEntry = (std::time::SystemTime, u64, String, PathBuf, bool);

/// Remove os backups mais antigos que excedem o limite de cada pool. Nunca apaga
/// `migration-*` nem nomes em `protected_names`. Ordena por mtime, depois pelo
/// sufixo de colisao e pelo nome (mais recente primeiro).
fn prune_old_backups(root: &Path, protected_names: &[&str]) -> Vec<String> {
    let dir = settings::backups_dir(root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let protected: Vec<String> = protected_names.iter().map(|n| n.to_lowercase()).collect();
    let mut pools: BTreeMap<&'static str, Vec<BackupPoolEntry>> = BTreeMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let Some(pool) = backup_pool(&file_name) else {
            continue;
        };
        let is_protected = protected.iter().any(|p| *p == file_name.to_lowercase());
        let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        pools.entry(pool).or_default().push((
            modified,
            name_collision_suffix(&file_name),
            file_name.to_lowercase(),
            path,
            is_protected,
        ));
    }
    let mut removed = Vec::new();
    for mut items in pools.into_values() {
        items.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
        });
        // O limite conta todos os arquivos do pool; arquivos protegidos (em uso) ficam,
        // mas ainda ocupam vaga. Os mais antigos alem do limite sao removidos.
        for (idx, (_, _, _, path, is_protected)) in items.into_iter().enumerate() {
            if idx < BACKUP_RETENTION_PER_POOL || is_protected {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                if let Some(name) = path.file_name() {
                    removed.push(name.to_string_lossy().to_string());
                }
            }
        }
    }
    removed
}

fn display_errors_for(id: &str) -> &'static str {
    CATEGORIES
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.label)
        .unwrap_or("Categoria")
}

// ---------------------------------------------------------------------------
// Coleta e restauracao por categoria
// ---------------------------------------------------------------------------

fn walk_dir(base: &Path, current: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_CATEGORY_FILES {
            return;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            walk_dir(base, &path, out);
        } else if kind.is_file() {
            if is_forbidden_backup_file(&entry.file_name().to_string_lossy()) {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(base) {
                let rel_str = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                if is_safe_relative(&rel_str) {
                    out.push((rel_str, path));
                }
            }
        }
    }
}

/// D10: `core.token` nunca entra no backup (nem no manifest).
const FORBIDDEN_BACKUP_FILE: &str = "core.token";
const PROVIDERS_FOR_BACKUP_FILE: &str = "providers.json";

fn is_forbidden_backup_file(name: &str) -> bool {
    name.eq_ignore_ascii_case(FORBIDDEN_BACKUP_FILE)
}

/// D10: versao do `providers.json` para o backup, sem credenciais. Remove
/// campos de credencial de cada provedor (`credential_dpapi` e aliases legados)
/// e marca `credential_included: false` no topo. Devolve `None` quando o
/// conteudo nao e um store reconhecivel (o arquivo fica fora do backup em vez
/// de arriscar vazar credencial).
fn strip_providers_credentials(raw: &[u8]) -> Option<Vec<u8>> {
    let mut value: Value = serde_json::from_slice(raw).ok()?;
    let obj = value.as_object_mut()?;
    let list = obj.get_mut("providers")?.as_array_mut()?;
    for item in list {
        if let Some(provider) = item.as_object_mut() {
            for key in [
                "credential_dpapi",
                "credential",
                "api_key",
                "apiKey",
                "token",
                "password",
                "secret",
            ] {
                provider.remove(key);
            }
        }
    }
    obj.insert("credential_included".to_string(), Value::Bool(false));
    serde_json::to_vec(&value).ok()
}

/// D10: ao restaurar `providers.json`, mantem a credencial atual da maquina
/// para cada provedor de mesmo `id`. O backup nao traz credencial; o marcador
/// `credential_included` e removido antes de gravar e provedor sem credencial
/// atual fica sem credencial.
fn merge_providers_preserving_current_credential(incoming_raw: &[u8], target: &Path) -> Vec<u8> {
    let Ok(mut incoming) = serde_json::from_slice::<Value>(incoming_raw) else {
        return incoming_raw.to_vec();
    };
    let current: Option<Value> = fs::read(target)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok());
    let mut current_creds: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(list) = current
        .as_ref()
        .and_then(|value| value.get("providers"))
        .and_then(|value| value.as_array())
    {
        for provider in list {
            if let Some(id) = provider.get("id").and_then(|value| value.as_str()) {
                if let Some(cred) = provider
                    .get("credential_dpapi")
                    .and_then(|value| value.as_str())
                {
                    if !cred.is_empty() {
                        current_creds.insert(id.to_string(), Value::String(cred.to_string()));
                    }
                }
            }
        }
    }
    let Some(obj) = incoming.as_object_mut() else {
        return incoming_raw.to_vec();
    };
    obj.remove("credential_included");
    if let Some(list) = obj
        .get_mut("providers")
        .and_then(|value| value.as_array_mut())
    {
        for provider in list {
            if let Some(provider) = provider.as_object_mut() {
                let id = provider
                    .get("id")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string();
                match current_creds.get(&id) {
                    Some(cred) => {
                        provider.insert("credential_dpapi".to_string(), cred.clone());
                    }
                    None => {
                        provider.remove("credential_dpapi");
                    }
                }
            }
        }
    }
    serde_json::to_vec(&incoming).unwrap_or_else(|_| incoming_raw.to_vec())
}

fn collect_category(
    root: &Path,
    def: &CategoryDef,
) -> Result<(BTreeMap<String, String>, u64), String> {
    let mut map = BTreeMap::new();
    let mut bytes = 0u64;
    let target = root.join(def.path);
    if !def.is_dir {
        if target.is_file() && !is_forbidden_backup_file(def.path) {
            let raw =
                fs::read(&target).map_err(|e| format!("Falha ao ler {}: {e}", target.display()))?;
            let data = if def.id == "providers" {
                match strip_providers_credentials(&raw) {
                    Some(stripped) => stripped,
                    None => return Ok((map, bytes)),
                }
            } else {
                raw
            };
            bytes = data.len() as u64;
            map.insert(
                def.path.rsplit('/').next().unwrap_or(def.path).to_string(),
                b64_encode(&data),
            );
        }
        return Ok((map, bytes));
    }
    if !target.is_dir() {
        return Ok((map, bytes));
    }
    let mut files = Vec::new();
    walk_dir(&target, &target, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (rel, path) in files {
        let raw = fs::read(&path).map_err(|e| format!("Falha ao ler {}: {e}", path.display()))?;
        bytes = bytes.saturating_add(raw.len() as u64);
        if bytes > MAX_BACKUP_BYTES {
            return Err(format!(
                "A categoria “{}” excede o limite de 64 MB por backup.",
                def.label
            ));
        }
        map.insert(rel, b64_encode(&raw));
    }
    Ok((map, bytes))
}

// ---------------------------------------------------------------------------
// API publica
// ---------------------------------------------------------------------------

pub fn create_backup_at(
    root: &Path,
    label: Option<&str>,
    selected: &[String],
) -> Result<BackupResult, String> {
    create_backup_at_protecting(root, label, selected, &[])
}

/// Cria o backup v2 e, apos gravar com sucesso, aplica a retencao. `protected_names`
/// lista arquivos que a limpeza nunca pode apagar (ex.: o backup restaurado agora).
fn create_backup_at_protecting(
    root: &Path,
    label: Option<&str>,
    selected: &[String],
    protected_names: &[&str],
) -> Result<BackupResult, String> {
    let mut chosen: Vec<&CategoryDef> = Vec::new();
    for def in CATEGORIES {
        if selected.iter().any(|id| id == def.id) {
            chosen.push(def);
        }
    }
    if chosen.is_empty() {
        return Err("Selecione ao menos uma categoria para o backup.".to_string());
    }
    if let Some(unknown) = selected
        .iter()
        .find(|id| !CATEGORIES.iter().any(|d| d.id == id.as_str()))
    {
        return Err(format!("Categoria de backup desconhecida: {unknown}"));
    }

    let created_ms = now_ms();
    let mut payload: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut summaries = Vec::new();
    let mut manifest_files: Vec<BackupManifestFile> = Vec::new();
    for def in &chosen {
        let (files, bytes) = collect_category(root, def)?;
        for (rel, encoded) in &files {
            let path = if def.is_dir {
                format!("{}/{}", def.path, rel)
            } else {
                def.path.to_string()
            };
            let size = b64_decode(encoded).map(|raw| raw.len() as u64).unwrap_or(0);
            manifest_files.push(BackupManifestFile { path, size });
        }
        summaries.push(BackupCategorySummary {
            id: def.id.to_string(),
            label: def.label.to_string(),
            description: def.description.to_string(),
            item_count: files.len() as u32,
            bytes,
        });
        payload.insert(def.id.to_string(), files);
    }

    let contains_credentials = payload_contains_credentials(&payload);
    let inner = EncryptedPayload {
        categories: summaries.clone(),
        payload,
    };
    let inner_json = serde_json::to_vec(&inner)
        .map_err(|e| format!("Falha ao serializar o conteúdo do backup: {e}"))?;
    let protected = dpapi_protect_bytes(&inner_json)?;
    let payload_b64 = b64_encode(&protected);
    let manifest_count = manifest_files.len() as u32;
    let mut pkg = BackupPackageV2 {
        format: BACKUP_FORMAT.to_string(),
        version: BACKUP_FORMAT_VERSION_V2,
        encryption: BackupEncryption {
            method: "dpapi".to_string(),
        },
        created_at: format_iso_utc(created_ms),
        created_at_ms: created_ms,
        app_version: APP_VERSION.to_string(),
        contains_credentials,
        manifest: BackupManifestV2 {
            files: manifest_files,
            count: manifest_count,
        },
        payload_b64,
        header_hash: String::new(),
    };
    let digest = header_hash_v2(&pkg);
    pkg.header_hash = digest.clone();

    fs::create_dir_all(settings::backups_dir(root))
        .map_err(|e| format!("Falha ao criar a pasta de backups: {e}"))?;
    let path = unique_backup_path(root, label, created_ms);
    let json = serde_json::to_string_pretty(&pkg)
        .map_err(|e| format!("Falha ao serializar o backup: {e}"))?;
    if json.len() as u64 > MAX_BACKUP_BYTES * 2 {
        return Err("O backup gerado excede o limite de tamanho permitido.".to_string());
    }
    atomic_write(&path, json.as_bytes())?;
    let size_bytes = fs::metadata(&path)
        .map(|m| m.len())
        .unwrap_or(json.len() as u64);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let total_items: u32 = summaries.iter().map(|c| c.item_count).sum();
    crate::diagnostics::record(
        root,
        "info",
        "backup",
        "backup",
        "create-backup",
        "success",
        &format!(
            "Backup v2 criado com DPAPI: {file_name} ({total_items} item(ns), {size_bytes} bytes, {} categoria(s)). Credenciais no payload: {}.",
            summaries.len(),
            if contains_credentials { "sim (protegidas por DPAPI)" } else { "não" }
        ),
    );

    // Retencao: o backup recem-criado e os arquivos em uso ficam protegidos.
    let mut protected: Vec<&str> = protected_names.to_vec();
    protected.push(file_name.as_str());
    let removed = prune_old_backups(root, &protected);
    if !removed.is_empty() {
        crate::diagnostics::record(
            root,
            "info",
            "backup",
            "backup",
            "prune-backups",
            "success",
            &format!(
                "Retenção de backups: {} arquivo(s) antigo(s) removido(s) (limite de {} por tipo; migration-* preservado; {} arquivo(s) protegido(s) na operação). Removidos: {}.",
                removed.len(),
                BACKUP_RETENTION_PER_POOL,
                protected_names.len(),
                removed.join(", ")
            ),
        );
    }

    Ok(BackupResult {
        file_name,
        path: path.display().to_string(),
        size_bytes,
        created_at: pkg.created_at.clone(),
        digest,
        categories: summaries,
    })
}

pub fn list_backups_at(root: &Path) -> Vec<BackupListItem> {
    let dir = settings::backups_dir(root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_backup = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("zentra-backup"))
            .unwrap_or(false);
        if !is_backup {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified_at_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        out.push(BackupListItem {
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            size_bytes: meta.len(),
            modified_at_ms,
        });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.modified_at_ms));
    out
}

fn parse_package(raw: &str) -> Result<BackupPackage, String> {
    let pkg: BackupPackage = serde_json::from_str(raw)
        .map_err(|e| format!("Arquivo não é um backup válido do ZENTRA: {e}"))?;
    if pkg.format != BACKUP_FORMAT {
        return Err(format!(
            "Formato não reconhecido: “{}”. Esperado “zentra-backup”.",
            pkg.format
        ));
    }
    if pkg.format_version != BACKUP_FORMAT_VERSION {
        return Err(format!(
            "Versão de backup {} não suportada por esta versão do ZENTRA (suportada: {}).",
            pkg.format_version, BACKUP_FORMAT_VERSION
        ));
    }
    if pkg.encrypted || pkg.contains_credentials {
        return Err(
            "Backups v1 criptografados ou com credenciais não são suportados. Use um backup v2 com DPAPI."
                .to_string(),
        );
    }
    if pkg.categories.len() > 32 || pkg.payload.len() > 32 {
        return Err("Estrutura de backup inválida.".to_string());
    }
    if let Some(stored) = &pkg.header_hash {
        let expected = header_hash_v1(&pkg);
        if &expected != stored {
            return Err(
                "O headerHash do backup v1 não confere com os metadados. A restauração foi bloqueada."
                    .to_string(),
            );
        }
    }
    Ok(pkg)
}

fn parse_package_v2(raw: &str) -> Result<(BackupPackageV2, EncryptedPayload), String> {
    let pkg: BackupPackageV2 = serde_json::from_str(raw)
        .map_err(|e| format!("Arquivo não é um backup v2 válido do ZENTRA: {e}"))?;
    if pkg.format != BACKUP_FORMAT {
        return Err(format!(
            "Formato não reconhecido: “{}”. Esperado “zentra-backup”.",
            pkg.format
        ));
    }
    if pkg.version != BACKUP_FORMAT_VERSION_V2 {
        return Err(format!(
            "Versão de backup {} não suportada por esta versão do ZENTRA (suportadas: 1 e 2).",
            pkg.version
        ));
    }
    if pkg.encryption.method != "dpapi" {
        return Err(format!(
            "Método de criptografia “{}” não suportado. Esperado “dpapi”.",
            pkg.encryption.method
        ));
    }
    let computed = header_hash_v2(&pkg);
    if computed != pkg.header_hash {
        return Err(
            "O headerHash do backup v2 não confere com os metadados. A restauração foi bloqueada."
                .to_string(),
        );
    }
    if pkg.manifest.files.len() > 4000 || pkg.manifest.count as usize != pkg.manifest.files.len() {
        return Err("Manifesto de backup v2 inválido.".to_string());
    }
    let protected = b64_decode(&pkg.payload_b64)
        .map_err(|e| format!("Payload Base64 do backup v2 é inválido: {e}"))?;
    let plain = dpapi_unprotect_bytes(&protected).map_err(|e| {
        format!(
            "Não foi possível decifrar o backup v2 com DPAPI nesta conta Windows: {e}. Backups v2 só podem ser restaurados pela mesma conta Windows que os criou."
        )
    })?;
    let inner: EncryptedPayload = serde_json::from_slice(&plain)
        .map_err(|e| format!("Conteúdo interno do backup v2 é inválido: {e}"))?;
    if inner.categories.len() > 32 || inner.payload.len() > 32 {
        return Err("Estrutura de backup inválida.".to_string());
    }
    Ok((pkg, inner))
}

fn read_package(root: &Path, file_name: &str) -> Result<(LoadedPackage, u64), String> {
    let path = backup_path(root, file_name)?;
    let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size > MAX_BACKUP_BYTES * 2 {
        return Err("Arquivo de backup excede o limite de 128 MB.".to_string());
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("Falha ao ler o backup: {e}"))?;
    let value: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Arquivo não é um backup válido do ZENTRA: {e}"))?;
    let is_v2 = value.get("version").and_then(|v| v.as_u64()) == Some(2)
        || value.get("payload_b64").is_some();
    if is_v2 {
        let (pkg, inner) = parse_package_v2(&raw)?;
        Ok((LoadedPackage::V2 { pkg, inner }, size))
    } else {
        let pkg = parse_package(&raw)?;
        Ok((LoadedPackage::V1(pkg), size))
    }
}

fn build_inspection_categories(
    root: &Path,
    payload: &BTreeMap<String, BTreeMap<String, String>>,
    summaries: &[BackupCategorySummary],
    warnings: &mut Vec<String>,
) -> Vec<InspectionCategory> {
    let mut categories = Vec::new();
    for (id, files) in payload {
        let Some(def) = CATEGORIES.iter().find(|c| c.id == id) else {
            warnings.push(format!(
                "Categoria desconhecida no backup: {id} (será ignorada)."
            ));
            continue;
        };
        let (current, _) = collect_category(root, def).unwrap_or_default();
        let conflict = !files.is_empty() && &current != files;
        if let Some(summary) = summaries.iter().find(|c| &c.id == id) {
            if summary.item_count as usize != files.len() {
                warnings.push(format!(
                    "A contagem declarada de “{}” ({}) difere do conteúdo ({}) e será recalculada.",
                    def.label,
                    summary.item_count,
                    files.len()
                ));
            }
        }
        categories.push(InspectionCategory {
            id: def.id.to_string(),
            label: def.label.to_string(),
            description: def.description.to_string(),
            item_count: files.len() as u32,
            bytes: files.values().map(|v| (v.len() as u64) * 3 / 4).sum(),
            current_item_count: current.len() as u32,
            current_exists: !current.is_empty(),
            conflict,
        });
    }
    categories
}

pub fn inspect_backup_at(root: &Path, file_name: &str) -> Result<BackupInspection, String> {
    let (loaded, size) = read_package(root, file_name)?;
    match loaded {
        LoadedPackage::V1(pkg) => {
            let computed = compute_digest(&pkg);
            let integrity_ok = computed == pkg.integrity.digest;
            let mut warnings = Vec::new();
            warnings.push("Backup antigo (v1) — sem criptografia.".to_string());
            if pkg.header_hash.is_none() {
                warnings
                    .push("Metadata sem integridade verificada (headerHash ausente).".to_string());
            }
            let categories =
                build_inspection_categories(root, &pkg.payload, &pkg.categories, &mut warnings);
            Ok(BackupInspection {
                file_name: file_name.to_string(),
                size_bytes: size,
                valid: integrity_ok,
                integrity_ok,
                error: if integrity_ok {
                    None
                } else {
                    Some("A integridade do backup não confere com o resumo SHA-256 registrado. A restauração foi bloqueada.".to_string())
                },
                format: pkg.format.clone(),
                format_version: pkg.format_version,
                created_at: pkg.created_at.clone(),
                app_version: pkg.app_version.clone(),
                encrypted: pkg.encrypted,
                encryption_method: "none".to_string(),
                contains_credentials: pkg.contains_credentials,
                stored_digest: pkg.integrity.digest.clone(),
                computed_digest: computed,
                warnings,
                categories,
            })
        }
        LoadedPackage::V2 { pkg, inner } => {
            let computed = header_hash_v2(&pkg);
            let integrity_ok = computed == pkg.header_hash;
            let mut warnings = Vec::new();
            let categories =
                build_inspection_categories(root, &inner.payload, &inner.categories, &mut warnings);
            Ok(BackupInspection {
                file_name: file_name.to_string(),
                size_bytes: size,
                valid: integrity_ok,
                integrity_ok,
                error: if integrity_ok {
                    None
                } else {
                    Some("O headerHash do backup não confere com os metadados. A restauração foi bloqueada.".to_string())
                },
                format: pkg.format.clone(),
                format_version: pkg.version,
                created_at: pkg.created_at.clone(),
                app_version: pkg.app_version.clone(),
                encrypted: true,
                encryption_method: pkg.encryption.method.clone(),
                contains_credentials: pkg.contains_credentials,
                stored_digest: pkg.header_hash.clone(),
                computed_digest: computed,
                warnings,
                categories,
            })
        }
    }
}

fn rollback_written(written: &[(PathBuf, Option<Vec<u8>>)]) -> Vec<String> {
    let mut errors = Vec::new();
    for (target, original) in written.iter().rev() {
        let outcome = match original {
            Some(bytes) => {
                atomic_write(target, bytes).map_err(|e| format!("{}: {e}", target.display()))
            }
            None => fs::remove_file(target).map_err(|e| format!("{}: {e}", target.display())),
        };
        if let Err(error) = outcome {
            errors.push(error);
        }
    }
    errors
}

pub fn restore_backup_at(
    root: &Path,
    file_name: &str,
    selected: &[String],
) -> Result<RestoreResult, String> {
    let (loaded, _) = read_package(root, file_name)?;
    let (summaries_list, payload_map, mut warnings, v1) = match loaded {
        LoadedPackage::V1(pkg) => {
            let computed = compute_digest(&pkg);
            if computed != pkg.integrity.digest {
                return Err(
                    "A integridade do backup não confere com o resumo SHA-256 registrado. A restauração foi bloqueada."
                        .to_string(),
                );
            }
            let mut warn = vec!["Backup antigo (v1) — sem criptografia.".to_string()];
            if pkg.header_hash.is_none() {
                warn.push("Metadata sem integridade verificada (headerHash ausente).".to_string());
            }
            (pkg.categories.clone(), pkg.payload.clone(), warn, true)
        }
        LoadedPackage::V2 { pkg: _, inner } => (inner.categories, inner.payload, Vec::new(), false),
    };

    let selected_ids: Vec<String> = CATEGORIES
        .iter()
        .filter(|def| selected.iter().any(|id| id == def.id))
        .map(|def| def.id.to_string())
        .collect();
    if selected_ids.is_empty() {
        return Err("Selecione ao menos uma categoria para restaurar.".to_string());
    }
    if let Some(unknown) = selected
        .iter()
        .find(|id| !CATEGORIES.iter().any(|d| d.id == id.as_str()))
    {
        return Err(format!("Categoria desconhecida: {unknown}"));
    }
    for id in &selected_ids {
        if !summaries_list.iter().any(|c| &c.id == id) {
            return Err(format!(
                "A categoria “{}” não está presente neste backup.",
                display_errors_for(id)
            ));
        }
    }

    // Valida e decodifica tudo antes de escrever qualquer arquivo.
    let mut pending: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut restored = Vec::new();
    for id in &selected_ids {
        let def = CATEGORIES
            .iter()
            .find(|c| c.id == id)
            .expect("categoria validada");
        let files = payload_map.get(id).cloned().unwrap_or_default();
        let mut count = 0u32;
        for (key, encoded) in &files {
            let bytes = b64_decode(encoded)
                .map_err(|e| format!("Conteúdo inválido em “{}”: {e}", def.label))?;
            let target = if def.is_dir {
                if !is_safe_relative(key) {
                    return Err(format!("Caminho inválido no backup: {key}"));
                }
                root.join(def.path).join(key)
            } else {
                let expected = def.path.rsplit('/').next().unwrap_or(def.path);
                if key != expected {
                    return Err(format!("Arquivo inesperado em “{}”: {key}", def.label));
                }
                root.join(def.path)
            };
            // D10: providers.json restaurado sem credencial preserva a credencial
            // atual da maquina para cada provedor de mesmo id.
            let bytes = if def.id == "providers" && key.as_str() == PROVIDERS_FOR_BACKUP_FILE {
                merge_providers_preserving_current_credential(&bytes, &target)
            } else {
                bytes
            };
            pending.push((target, bytes));
            count += 1;
        }
        if files.is_empty() {
            warnings.push(format!(
                "“{}” não tinha itens no backup; nada foi alterado nessa categoria.",
                def.label
            ));
        }
        restored.push(RestoredCategory {
            id: def.id.to_string(),
            label: def.label.to_string(),
            files_written: count,
            items_in_backup: files.len() as u32,
        });
    }

    // Backup de seguranca do estado atual ANTES de extrair/gravar qualquer dado.
    let all_ids: Vec<String> = CATEGORIES.iter().map(|c| c.id.to_string()).collect();
    let safety = create_backup_at_protecting(root, Some("pre-restore"), &all_ids, &[file_name])?;

    let mut files_written = 0u32;
    let mut written: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    for (target, bytes) in &pending {
        let original = fs::read(target).ok();
        match atomic_write(target, bytes) {
            Ok(()) => {
                written.push((target.clone(), original));
                files_written += 1;
            }
            Err(error) => {
                let rollback_errors = rollback_written(&written);
                let rollback_note = if rollback_errors.is_empty() {
                    "O estado anterior foi revertido automaticamente.".to_string()
                } else {
                    format!(
                        "A reversão automática também falhou ({}). Restaure manualmente pelo backup de segurança {}. ",
                        rollback_errors.join("; "),
                        safety.file_name
                    )
                };
                crate::diagnostics::record(
                    root,
                    "error",
                    "backup",
                    "backup",
                    "restore-backup",
                    "failure",
                    &format!(
                        "Falha ao restaurar {file_name}; backup de segurança: {}. {rollback_note}",
                        safety.file_name
                    ),
                );
                return Err(format!(
                    "Falha ao restaurar o backup: {error}. {rollback_note}Backup de segurança: {}.",
                    safety.file_name
                ));
            }
        }
    }

    crate::diagnostics::record(
        root,
        "info",
        "backup",
        "backup",
        "restore-backup",
        "success",
        &format!(
            "Backup {} {} restaurado: {} categoria(s), {files_written} arquivo(s). Backup de segurança criado: {}.",
            if v1 { "v1" } else { "v2" },
            file_name,
            restored.len(),
            safety.file_name
        ),
    );

    Ok(RestoreResult {
        file_name: file_name.to_string(),
        restored,
        files_written,
        safety_backup: safety.file_name,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// Comandos Tauri
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn backups_list() -> Vec<BackupListItem> {
    list_backups_at(&settings::data_dir())
}

#[tauri::command]
pub async fn backup_create(
    label: Option<String>,
    categories: Vec<String>,
) -> Result<BackupResult, String> {
    let root = settings::data_dir();
    tauri::async_runtime::spawn_blocking(move || {
        create_backup_at(&root, label.as_deref(), &categories)
    })
    .await
    .map_err(|e| format!("Falha interna ao criar o backup: {e}"))?
}

#[tauri::command]
pub async fn backup_inspect(file_name: String) -> Result<BackupInspection, String> {
    let root = settings::data_dir();
    tauri::async_runtime::spawn_blocking(move || inspect_backup_at(&root, &file_name))
        .await
        .map_err(|e| format!("Falha interna ao inspecionar o backup: {e}"))?
}

#[tauri::command]
pub async fn backup_restore(
    file_name: String,
    categories: Vec<String>,
) -> Result<RestoreResult, String> {
    let root = settings::data_dir();
    tauri::async_runtime::spawn_blocking(move || restore_backup_at(&root, &file_name, &categories))
        .await
        .map_err(|e| format!("Falha interna ao restaurar o backup: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn test_root(name: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "zentra-backup-test-{}-{}-{}-{}",
            name,
            std::process::id(),
            now_ms(),
            n
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn base64_roundtrip_handles_padding() {
        for sample in [&b""[..], b"a", b"ab", b"abc", b"ZENTRA 2.0"] {
            let enc = b64_encode(sample);
            assert_eq!(b64_decode(&enc).unwrap(), sample);
        }
        assert!(b64_decode("!!!").is_err());
    }

    #[test]
    fn create_inspect_and_restore_roundtrip_with_safety_backup() {
        let root = test_root("roundtrip");
        fs::write(root.join("settings.json"), br#"{"language":"pt-BR"}"#).unwrap();
        fs::write(root.join("appearance.json"), br#"{"theme":"dark"}"#).unwrap();
        fs::create_dir_all(root.join("manifests")).unwrap();
        fs::write(
            root.join("manifests").join("custom.client.json"),
            br#"{"id":"custom"}"#,
        )
        .unwrap();

        let selected = vec![
            "preferences".to_string(),
            "visualProfiles".to_string(),
            "connectedApps".to_string(),
            "providers".to_string(),
        ];
        let created = create_backup_at(&root, Some("Antes de atualizar"), &selected).unwrap();
        assert!(created.file_name.starts_with("antes-de-atualizar-"));
        assert_eq!(
            created
                .categories
                .iter()
                .find(|c| c.id == "preferences")
                .unwrap()
                .item_count,
            1
        );
        assert_eq!(
            created
                .categories
                .iter()
                .find(|c| c.id == "providers")
                .unwrap()
                .item_count,
            0
        );
        assert_eq!(created.digest.len(), 64);

        // Altera os dados atuais e verifica conflito.
        fs::write(root.join("settings.json"), br#"{"language":"en"}"#).unwrap();
        let inspection = inspect_backup_at(&root, &created.file_name).unwrap();
        assert!(inspection.valid);
        assert!(inspection.integrity_ok);
        let pref = inspection
            .categories
            .iter()
            .find(|c| c.id == "preferences")
            .unwrap();
        assert!(pref.conflict);
        assert_eq!(pref.current_item_count, 1);
        let visual = inspection
            .categories
            .iter()
            .find(|c| c.id == "visualProfiles")
            .unwrap();
        assert!(!visual.conflict);

        let result =
            restore_backup_at(&root, &created.file_name, &["preferences".to_string()]).unwrap();
        assert_eq!(result.files_written, 1);
        assert!(result.safety_backup.starts_with("pre-restore-"));
        assert_eq!(
            fs::read_to_string(root.join("settings.json")).unwrap(),
            r#"{"language":"pt-BR"}"#
        );
        // A categoria nao selecionada nao foi alterada.
        assert_eq!(
            fs::read_to_string(root.join("appearance.json")).unwrap(),
            r#"{"theme":"dark"}"#
        );
        // O backup de seguranca guarda o estado anterior (en).
        let safety_path = settings::backups_dir(&root).join(&result.safety_backup);
        assert!(safety_path.is_file());
        let safety_inspection = inspect_backup_at(&root, &result.safety_backup).unwrap();
        assert!(safety_inspection.valid);

        // v2 protegido por DPAPI: JSON nao contem o conteudo em claro.
        let raw =
            fs::read_to_string(settings::backups_dir(&root).join(&created.file_name)).unwrap();
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["version"], 2);
        assert_eq!(value["encryption"]["method"], "dpapi");
        assert_eq!(value["containsCredentials"], false);
        assert!(value["payload_b64"].as_str().unwrap().len() > 20);
        assert!(value["manifest"]["files"].is_array());
        assert!(!raw.contains("language"));
        assert!(!raw.contains("pt-BR"));
        assert_eq!(inspection.format_version, 2);
        assert!(inspection.encrypted);
        assert_eq!(inspection.encryption_method, "dpapi");
        assert!(inspection.warnings.is_empty());
        assert!(result.warnings.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tampered_v2_metadata_or_payload_is_rejected() {
        let root = test_root("tamper");
        fs::write(root.join("settings.json"), br#"{"language":"pt-BR"}"#).unwrap();
        let created = create_backup_at(&root, None, &["preferences".to_string()]).unwrap();
        let path = settings::backups_dir(&root).join(&created.file_name);
        let raw = fs::read_to_string(&path).unwrap();

        // Altera payload_b64 sem atualizar headerHash.
        let mut value: Value = serde_json::from_str(&raw).unwrap();
        let mut payload = value["payload_b64"].as_str().unwrap().to_string();
        payload.push('A');
        value["payload_b64"] = Value::String(payload);
        fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
        assert!(inspect_backup_at(&root, &created.file_name).is_err());
        assert!(
            restore_backup_at(&root, &created.file_name, &["preferences".to_string()]).is_err()
        );

        // Altera containsCredentials sem atualizar headerHash.
        let mut value: Value = serde_json::from_str(&raw).unwrap();
        value["containsCredentials"] = Value::Bool(true);
        fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
        assert!(inspect_backup_at(&root, &created.file_name).is_err());
        assert!(
            restore_backup_at(&root, &created.file_name, &["preferences".to_string()]).is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn v2_strips_legacy_provider_api_key_and_does_not_mark_credentials() {
        // D10: o backup leva providers.json sem credencial. Mesmo um providers.json
        // legado (com apiKey em claro) e sanitizado e nao marca containsCredentials.
        let root = test_root("creds");
        fs::write(
            root.join("providers.json"),
            br#"{"providers":[{"name":"exemplo","apiKey":"valor-ficticio-nao-real"}]}"#,
        )
        .unwrap();
        let created = create_backup_at(&root, None, &["providers".to_string()]).unwrap();
        let raw =
            fs::read_to_string(settings::backups_dir(&root).join(&created.file_name)).unwrap();
        assert!(!raw.contains("valor-ficticio-nao-real"));
        let inspection = inspect_backup_at(&root, &created.file_name).unwrap();
        assert!(inspection.valid);
        assert!(inspection.encrypted);
        assert!(
            !inspection.contains_credentials,
            "backup nao carrega credencial (D10)"
        );
        let (loaded, _) = read_package(&root, &created.file_name).unwrap();
        let LoadedPackage::V2 { pkg: _, inner } = loaded else {
            panic!("esperado backup v2")
        };
        let stored: Value = serde_json::from_slice(
            &b64_decode(&inner.payload["providers"]["providers.json"]).unwrap(),
        )
        .unwrap();
        assert!(
            stored["providers"][0].get("apiKey").is_none(),
            "apiKey removido do backup"
        );
        assert_eq!(stored["providers"][0]["name"], "exemplo");
        assert_eq!(stored["credential_included"], Value::Bool(false));
        let _ = fs::remove_dir_all(&root);
    }

    fn write_v1_backup(root: &Path, label: &str, content: &[u8], with_header: bool) -> String {
        fs::write(root.join("settings.json"), content).unwrap();
        let def = CATEGORIES.iter().find(|c| c.id == "preferences").unwrap();
        let (files, bytes) = collect_category(root, def).unwrap();
        let mut pkg = BackupPackage {
            format: BACKUP_FORMAT.to_string(),
            format_version: BACKUP_FORMAT_VERSION,
            created_at: format_iso_utc(now_ms()),
            created_at_ms: now_ms(),
            app_version: APP_VERSION.to_string(),
            encrypted: false,
            contains_credentials: false,
            categories: vec![BackupCategorySummary {
                id: def.id.to_string(),
                label: def.label.to_string(),
                description: def.description.to_string(),
                item_count: files.len() as u32,
                bytes,
            }],
            payload: BTreeMap::from([(def.id.to_string(), files)]),
            integrity: BackupIntegrity {
                algorithm: "sha256".to_string(),
                digest: String::new(),
            },
            header_hash: None,
        };
        pkg.integrity.digest = compute_digest(&pkg);
        if with_header {
            pkg.header_hash = Some(header_hash_v1(&pkg));
        }
        fs::create_dir_all(settings::backups_dir(root)).unwrap();
        let name = format!("{label}.zentra-backup");
        let raw = serde_json::to_string_pretty(&pkg).unwrap();
        fs::write(settings::backups_dir(root).join(&name), raw).unwrap();
        name
    }

    #[test]
    fn v1_with_headerhash_restores_and_old_v1_warns_about_metadata() {
        let root = test_root("v1-compat");
        let with_header = write_v1_backup(
            &root,
            "v1-header",
            br#"{"language":"pt-BR","origem":"v1"}"#,
            true,
        );
        let inspection = inspect_backup_at(&root, &with_header).unwrap();
        assert!(inspection.valid);
        assert!(inspection.integrity_ok);
        assert!(!inspection.encrypted);
        assert_eq!(inspection.format_version, 1);
        assert!(inspection
            .warnings
            .iter()
            .any(|w| w.contains("Backup antigo (v1) — sem criptografia")));
        assert!(!inspection
            .warnings
            .iter()
            .any(|w| w.contains("Metadata sem integridade")));
        fs::write(root.join("settings.json"), br#"{"language":"en"}"#).unwrap();
        let restored =
            restore_backup_at(&root, &with_header, &["preferences".to_string()]).unwrap();
        assert!(restored
            .warnings
            .iter()
            .any(|w| w.contains("Backup antigo (v1) — sem criptografia")));
        assert_eq!(
            fs::read_to_string(root.join("settings.json")).unwrap(),
            r#"{"language":"pt-BR","origem":"v1"}"#
        );

        let old = write_v1_backup(
            &root,
            "v1-antigo",
            br#"{"language":"pt-BR","origem":"antigo"}"#,
            false,
        );
        let old_inspection = inspect_backup_at(&root, &old).unwrap();
        assert!(old_inspection.valid);
        assert!(old_inspection
            .warnings
            .iter()
            .any(|w| w.contains("Metadata sem integridade verificada")));
        fs::write(root.join("settings.json"), br#"{"language":"en"}"#).unwrap();
        let old_restored = restore_backup_at(&root, &old, &["preferences".to_string()]).unwrap();
        assert!(old_restored
            .warnings
            .iter()
            .any(|w| w.contains("Metadata sem integridade verificada")));
        assert_eq!(
            fs::read_to_string(root.join("settings.json")).unwrap(),
            r#"{"language":"pt-BR","origem":"antigo"}"#
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn v1_tampered_headerhash_is_rejected() {
        let root = test_root("v1-tamper");
        let name = write_v1_backup(&root, "v1-tamper", br#"{"language":"pt-BR"}"#, true);
        let path = settings::backups_dir(&root).join(&name);
        let raw = fs::read_to_string(&path).unwrap();
        let mut value: Value = serde_json::from_str(&raw).unwrap();
        value["createdAtMs"] = Value::Number(serde_json::Number::from(1u64));
        fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
        assert!(inspect_backup_at(&root, &name).is_err());
        assert!(restore_backup_at(&root, &name, &["preferences".to_string()]).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_failure_rolls_back_partial_changes() {
        let source = test_root("rollback-source");
        fs::write(
            source.join("settings.json"),
            br#"{"language":"en","origem":"backup"}"#,
        )
        .unwrap();
        fs::create_dir_all(source.join("manifests")).unwrap();
        fs::write(source.join("manifests").join("a.json"), br#"{"id":"a"}"#).unwrap();
        fs::write(source.join("manifests").join("z.json"), br#"{"id":"z"}"#).unwrap();
        let selected = vec!["preferences".to_string(), "connectedApps".to_string()];
        let created = create_backup_at(&source, Some("rollback"), &selected).unwrap();

        let target = test_root("rollback-target");
        fs::write(
            target.join("settings.json"),
            br#"{"language":"pt-BR","origem":"atual"}"#,
        )
        .unwrap();
        fs::create_dir_all(target.join("manifests").join("z.json")).unwrap();
        fs::create_dir_all(settings::backups_dir(&target)).unwrap();
        fs::copy(
            settings::backups_dir(&source).join(&created.file_name),
            settings::backups_dir(&target).join(&created.file_name),
        )
        .unwrap();

        let error = restore_backup_at(&target, &created.file_name, &selected).unwrap_err();
        assert!(error.contains("revertido automaticamente"), "{error}");
        assert!(error.contains("pre-restore-"), "{error}");
        assert_eq!(
            fs::read_to_string(target.join("settings.json")).unwrap(),
            r#"{"language":"pt-BR","origem":"atual"}"#
        );
        assert!(!target.join("manifests").join("a.json").exists());
        let safety_exists = fs::read_dir(settings::backups_dir(&target))
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("pre-restore-"));
        assert!(safety_exists);
        let _ = fs::remove_dir_all(&source);
        let _ = fs::remove_dir_all(&target);
    }

    #[test]
    fn backup_from_one_root_restores_into_another_temporary_root() {
        let source = test_root("restore-source");
        let target = test_root("restore-target");
        fs::write(
            source.join("settings.json"),
            br#"{"language":"en","note":"origem"}"#,
        )
        .unwrap();
        fs::create_dir_all(source.join("manifests")).unwrap();
        fs::write(
            source.join("manifests").join("teste-zentra.json"),
            br#"{"id":"teste","valor":42}"#,
        )
        .unwrap();

        let selected = vec!["preferences".to_string(), "connectedApps".to_string()];
        let created = create_backup_at(&source, Some("teste restauracao"), &selected).unwrap();

        // O pacote e copiado para a pasta de backups do outro diretorio temporario.
        let target_backups = settings::backups_dir(&target);
        fs::create_dir_all(&target_backups).unwrap();
        fs::copy(
            settings::backups_dir(&source).join(&created.file_name),
            target_backups.join(&created.file_name),
        )
        .unwrap();

        // Estado diferente no destino para provar que a restauracao sobrescreve.
        fs::write(
            target.join("settings.json"),
            br#"{"language":"pt-BR","note":"destino"}"#,
        )
        .unwrap();

        let inspection = inspect_backup_at(&target, &created.file_name).unwrap();
        assert!(inspection.valid);
        assert!(inspection.integrity_ok);
        assert_eq!(inspection.categories.len(), 2);
        let pref = inspection
            .categories
            .iter()
            .find(|c| c.id == "preferences")
            .unwrap();
        assert!(pref.conflict);

        let result = restore_backup_at(&target, &created.file_name, &selected).unwrap();
        assert_eq!(result.files_written, 2);
        assert!(settings::backups_dir(&target)
            .join(&result.safety_backup)
            .is_file());
        assert_eq!(
            fs::read_to_string(target.join("settings.json")).unwrap(),
            r#"{"language":"en","note":"origem"}"#
        );
        assert_eq!(
            fs::read_to_string(target.join("manifests").join("teste-zentra.json")).unwrap(),
            r#"{"id":"teste","valor":42}"#
        );
        // A origem permanece intacta.
        assert_eq!(
            fs::read_to_string(source.join("settings.json")).unwrap(),
            r#"{"language":"en","note":"origem"}"#
        );

        let _ = fs::remove_dir_all(&source);
        let _ = fs::remove_dir_all(&target);
    }

    #[test]
    fn pre_restore_safety_backup_is_v2_dpapi() {
        let root = test_root("pre-restore-v2");
        fs::write(root.join("settings.json"), br#"{"language":"pt-BR"}"#).unwrap();
        let created =
            create_backup_at(&root, Some("origem"), &["preferences".to_string()]).unwrap();
        let restored =
            restore_backup_at(&root, &created.file_name, &["preferences".to_string()]).unwrap();
        assert!(restored.safety_backup.starts_with("pre-restore-"));
        let path = settings::backups_dir(&root).join(&restored.safety_backup);
        let raw = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["version"], 2);
        assert_eq!(value["encryption"]["method"], "dpapi");
        assert_eq!(value["headerHash"].as_str().unwrap().len(), 64);
        assert!(value["payload_b64"].as_str().unwrap().len() > 20);
        assert!(value["manifest"]["files"].is_array());
        assert!(value.get("payload").is_none());
        assert!(value.get("integrity").is_none());
        assert!(value.get("formatVersion").is_none());
        assert!(!raw.contains("pt-BR"));
        let inspection = inspect_backup_at(&root, &restored.safety_backup).unwrap();
        assert!(inspection.valid);
        assert!(inspection.integrity_ok);
        assert!(inspection.encrypted);
        assert_eq!(inspection.encryption_method, "dpapi");
        assert_eq!(inspection.format_version, 2);
        assert!(inspection.warnings.is_empty());
        // O backup restaurado continua na pasta (protegido na operacao atual).
        assert!(settings::backups_dir(&root)
            .join(&created.file_name)
            .is_file());
        let _ = fs::remove_dir_all(&root);
    }

    /// Nomes de arquivo (ordenados) de um pool de backups no diretorio.
    fn pool_files(backups: &Path, pool: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(backups)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        (e.path().is_file() && backup_pool(&name) == Some(pool)).then_some(name)
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn retention_keeps_ten_newest_per_pool_and_preserves_migration() {
        let root = test_root("retention");
        fs::write(root.join("settings.json"), br#"{"language":"pt-BR"}"#).unwrap();
        let backups = settings::backups_dir(&root);
        fs::create_dir_all(&backups).unwrap();
        fs::create_dir_all(backups.join("migration-20260101-000000")).unwrap();
        fs::write(
            backups
                .join("migration-20260101-000000")
                .join("manifest.json"),
            br#"{"legado":true}"#,
        )
        .unwrap();
        fs::write(backups.join("migration-legado.zentra-backup"), b"{}").unwrap();

        // FLAKY-1: rotulos com indice fixo tornam os nomes unicos sem depender
        // do relogio real (o carimbo so muda o sufixo de data/hora, nunca a
        // unicidade). A retencao fica deterministica: a ordem e por mtime
        // crescente e, em empate, pelo nome com indice zero-padded.
        let mut created = Vec::new();
        for i in 0..12 {
            let label = format!("rotina-{i:02}");
            let item = create_backup_at(&root, Some(&label), &["preferences".to_string()]).unwrap();
            created.push(item.file_name);
        }
        let mut expected_normal: Vec<String> = created[2..].to_vec();
        expected_normal.sort();
        let normals = pool_files(&backups, "backup");
        assert_eq!(
            normals, expected_normal,
            "retencao deve manter os 10 backups normais mais recentes"
        );
        assert!(
            !backups.join(&created[0]).exists(),
            "o backup mais antigo deve ser removido"
        );
        assert!(
            !backups.join(&created[1]).exists(),
            "o segundo backup mais antigo deve ser removido"
        );
        for name in &created[2..] {
            assert!(
                backups.join(name).is_file(),
                "backup recente ausente: {name}"
            );
        }
        assert!(backups.join("migration-legado.zentra-backup").is_file());
        assert!(backups
            .join("migration-20260101-000000")
            .join("manifest.json")
            .is_file());

        // Pool pre-restore e separado dos backups normais.
        let mut pre = Vec::new();
        for i in 0..11 {
            let label = format!("pre-restore-{i:02}");
            let item = create_backup_at(&root, Some(&label), &["preferences".to_string()]).unwrap();
            pre.push(item.file_name);
        }
        let mut expected_pre: Vec<String> = pre[1..].to_vec();
        expected_pre.sort();
        let pre_files = pool_files(&backups, "pre-restore");
        assert_eq!(
            pre_files, expected_pre,
            "retencao deve manter os 10 backups pre-restore mais recentes"
        );
        assert!(
            !backups.join(&pre[0]).exists(),
            "o backup pre-restore mais antigo deve ser removido"
        );
        for name in &pre[1..] {
            assert!(
                backups.join(name).is_file(),
                "backup pre-restore recente ausente: {name}"
            );
        }
        let normals_after = pool_files(&backups, "backup");
        assert_eq!(
            normals_after, expected_normal,
            "pool normal nao e afetado pelo pre-restore"
        );
        assert!(backups.join("migration-legado.zentra-backup").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_never_deletes_protected_backup_in_use() {
        let root = test_root("prune-protected");
        let backups = settings::backups_dir(&root);
        fs::create_dir_all(&backups).unwrap();
        let mut names = Vec::new();
        for i in 0..12 {
            let name = format!("rotina-20261222-1800{i:02}.zentra-backup");
            fs::write(backups.join(&name), b"{}").unwrap();
            names.push(name);
        }
        fs::write(backups.join("migration-legado.zentra-backup"), b"{}").unwrap();
        let protected = names[0].clone();
        let removed = prune_old_backups(&root, &[protected.as_str()]);
        assert_eq!(removed, vec![names[1].clone()]);
        assert!(backups.join(&names[0]).is_file());
        assert!(!backups.join(&names[1]).is_file());
        for name in &names[2..] {
            assert!(backups.join(name).is_file(), "{name}");
        }
        assert!(backups.join("migration-legado.zentra-backup").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_unsafe_names_unknown_categories_and_empty_selection() {
        let root = test_root("safety");
        assert!(create_backup_at(&root, None, &[]).is_err());
        assert!(create_backup_at(&root, None, &["credentials".to_string()]).is_err());
        assert!(create_backup_at(&root, None, &["preferences".to_string()]).is_ok());
        assert!(inspect_backup_at(&root, "../settings.json").is_err());
        assert!(inspect_backup_at(&root, "nao-existe.zentra-backup").is_err());
        assert!(!is_safe_relative("../fora.json"));
        assert!(is_safe_relative("pasta/arquivo.json"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_strips_provider_credentials_and_never_includes_core_token() {
        let root = test_root("d10-strip");
        let secret_blob = "QmxvYkNyaXB0b2dyYWZpYURQQUxJLWRlLXRlc3Rl";
        fs::write(
            root.join("providers.json"),
            format!(
                r#"{{"schemaVersion":1,"next_order":3,"providers":[{{"id":"p1","name":"P1","base_url":"https://a.exemplo.invalid","enabled":true,"order":1,"credential_dpapi":"{secret_blob}","created_at_ms":1,"created_at":"2026-01-01T00:00:00Z","updated_at_ms":1,"updated_at":"2026-01-01T00:00:00Z"}}]}}"#
            ),
        )
        .unwrap();
        fs::write(
            root.join("core.token"),
            b"{\"blob\":\"TOKEN-NAO-PODE-VAZAR\"}",
        )
        .unwrap();
        fs::write(root.join("settings.json"), br#"{"language":"pt-BR"}"#).unwrap();

        let item = create_backup_at(
            &root,
            Some("d10"),
            &[
                "preferences".to_string(),
                "providers".to_string(),
                "logs".to_string(),
            ],
        )
        .unwrap();
        let (loaded, _) = read_package(&root, &item.file_name).unwrap();
        let LoadedPackage::V2 { pkg, inner } = loaded else {
            panic!("esperado backup v2")
        };
        assert!(
            !pkg.contains_credentials,
            "backup sem credencial nao marca containsCredentials"
        );
        for (category, files) in &inner.payload {
            for (key, encoded) in files {
                assert!(
                    !key.to_lowercase().contains("core.token"),
                    "core.token nunca entra no backup: {category}/{key}"
                );
                let raw = b64_decode(encoded).unwrap();
                assert!(
                    !raw.windows(secret_blob.len())
                        .any(|w| w == secret_blob.as_bytes()),
                    "blob DPAPI vazou em {category}/{key}"
                );
                assert!(
                    !String::from_utf8_lossy(&raw).contains("TOKEN-NAO-PODE-VAZAR"),
                    "token do Core vazou em {category}/{key}"
                );
            }
        }
        let providers_raw = b64_decode(&inner.payload["providers"]["providers.json"]).unwrap();
        let providers: Value = serde_json::from_slice(&providers_raw).unwrap();
        assert_eq!(providers["credential_included"], Value::Bool(false));
        let p1 = &providers["providers"][0];
        assert_eq!(p1["id"], "p1");
        assert_eq!(p1["order"], 1);
        assert!(
            p1.get("credential_dpapi").is_none(),
            "credential_dpapi removido do backup"
        );
        let raw_backup = fs::read(settings::backups_dir(&root).join(&item.file_name)).unwrap();
        let raw_backup_text = String::from_utf8_lossy(&raw_backup);
        assert!(
            !raw_backup_text.contains(secret_blob),
            "arquivo de backup nao contem o blob"
        );
        assert!(
            !raw_backup_text.contains("TOKEN-NAO-PODE-VAZAR"),
            "arquivo de backup nao contem o token"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_providers_keeps_current_credential_and_core_token() {
        let root = test_root("d10-restore");
        let provider_json = |id: &str, name: &str, cred: Option<&str>| -> String {
            let cred_field = match cred {
                Some(c) => format!(r#","credential_dpapi":"{c}""#),
                None => String::new(),
            };
            format!(
                r#"{{"id":"{id}","name":"{name}","base_url":"https://{id}.exemplo.invalid","enabled":true,"order":1{cred_field},"created_at_ms":1,"created_at":"2026-01-01T00:00:00Z","updated_at_ms":1,"updated_at":"2026-01-01T00:00:00Z"}}"#
            )
        };
        let store_json = |providers: Vec<String>| -> String {
            format!(
                r#"{{"schemaVersion":1,"next_order":9,"providers":[{}]}}"#,
                providers.join(",")
            )
        };
        fs::write(
            root.join("providers.json"),
            store_json(vec![
                provider_json("p1", "P1 Antigo", Some("Q1RBTkRJREFUQS1NVU5ETw==")),
                provider_json("p2", "P2", None),
            ]),
        )
        .unwrap();
        fs::write(root.join("core.token"), b"TOKEN-ATUAL-DO-CORE").unwrap();
        let item = create_backup_at(&root, Some("d10"), &["providers".to_string()]).unwrap();

        // Depois do backup: p1 passa a ter outra credencial e p1/p3 mudam o estado.
        fs::write(
            root.join("providers.json"),
            store_json(vec![
                provider_json("p1", "P1 Novo", Some("Q1RBTkRJREFUQS1BVFRVQUw=")),
                provider_json("p3", "P3", Some("Q1RBTkRJREFUQS1QMy0=")),
            ]),
        )
        .unwrap();

        let result =
            restore_backup_at(&root, &item.file_name, &["providers".to_string()]).expect("restore");
        assert_eq!(result.files_written, 1);
        let restored: Value =
            serde_json::from_slice(&fs::read(root.join("providers.json")).unwrap()).unwrap();
        assert!(
            restored.get("credential_included").is_none(),
            "marcador removido ao restaurar"
        );
        let list = restored["providers"].as_array().unwrap();
        let find = |id: &str| list.iter().find(|p| p["id"] == id).cloned();
        let p1 = find("p1").expect("p1 restaurado");
        assert_eq!(p1["name"], "P1 Antigo", "estrutura vem do backup");
        assert_eq!(
            p1["credential_dpapi"], "Q1RBTkRJREFUQS1BVFRVQUw=",
            "credencial atual da maquina mantida"
        );
        assert!(find("p2").is_some());
        assert!(
            find("p2").unwrap().get("credential_dpapi").is_none(),
            "sem credencial atual, fica sem credencial"
        );
        assert!(
            find("p3").is_none(),
            "provedor fora do backup nao sobrevive"
        );
        assert_eq!(
            fs::read(root.join("core.token")).unwrap(),
            b"TOKEN-ATUAL-DO-CORE",
            "core.token nunca e tocado pela restauracao"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
