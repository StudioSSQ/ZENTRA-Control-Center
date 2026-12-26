//! Universal Client Connectivity — arquitetura extensivel baseada em manifestos.
//!
//! O codigo nao conhece nomes de aplicativos: toda deteccao vem de manifestos
//! versionados (`manifests/*.client.json`). Um adaptador de verificacao e
//! escolhido pelo campo `adapter.probe` do manifesto.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EMBEDDED_MANIFESTS: &[&str] = &[
    include_str!("../manifests/opencode.client.json"),
    include_str!("../manifests/goose.client.json"),
];

const MAX_RUNTIME_MANIFESTS: usize = 32;

const SCAN_METHODS: &[&str] = &[
    "Caminhos de instalação, configuração e dados (variáveis de ambiente expandidas)",
    "Processos em execução (tasklist)",
    "Portas TCP locais (netstat)",
    "Registro de instalação do Windows (reg query)",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClientManifest {
    pub manifest_version: u32,
    pub id: String,
    #[serde(alias = "name")]
    pub display_name: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub supported_os: Vec<String>,
    pub detection: DetectionSpec,
    #[serde(default)]
    pub auth_methods: Vec<String>,
    #[serde(default)]
    pub connection_methods: Vec<ConnectionMethod>,
    #[serde(default)]
    pub config_formats: Vec<String>,
    #[serde(default)]
    pub capabilities: Capabilities,
    #[serde(default)]
    pub limitations: Vec<String>,
    #[serde(default)]
    pub docs: Vec<String>,
    #[serde(default)]
    pub adapter: AdapterSpec,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DetectionSpec {
    #[serde(default)]
    pub install_globs: Vec<String>,
    #[serde(default)]
    pub process_names: Vec<String>,
    #[serde(default)]
    pub config_globs: Vec<String>,
    #[serde(default)]
    pub data_globs: Vec<String>,
    #[serde(default)]
    pub ports: Vec<u16>,
    #[serde(default)]
    pub registry_names: Vec<String>,
    #[serde(default)]
    pub version_command: Option<Vec<String>>,
    #[serde(default)]
    pub version_from_path: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionMethod {
    pub method: String,
    pub transport: String,
    pub priority: u32,
    pub status: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    #[serde(default)]
    pub read_sessions: bool,
    #[serde(default)]
    pub stream_events: bool,
    #[serde(default)]
    pub send_messages: bool,
    #[serde(default)]
    pub switch_model: bool,
    #[serde(default)]
    pub export_history: bool,
    #[serde(default)]
    pub restore_sessions: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AdapterSpec {
    #[serde(default)]
    pub probe: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInventoryItem {
    pub manifest: ClientManifest,
    pub manifest_origin: String,
    pub manifest_source_path: Option<String>,
    pub detected: bool,
    pub install_path: Option<String>,
    pub version: Option<String>,
    pub version_source: Option<String>,
    pub process_running: bool,
    pub process_ids: Vec<u32>,
    pub listening_ports: Vec<u16>,
    pub config_paths: Vec<String>,
    pub data_paths: Vec<String>,
    pub status_steps: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInventory {
    pub clients: Vec<ClientInventoryItem>,
    pub scanned_at_ms: u64,
    pub scan_methods: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionVerification {
    pub client_id: String,
    pub supported: bool,
    pub verified: bool,
    pub detail: String,
    pub method: String,
    pub sessions_visible: Option<u32>,
    pub checked_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeSessionMeta {
    pub id: String,
    pub title: String,
    pub created_at_ms: Option<u64>,
    pub updated_at_ms: Option<u64>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeSessionList {
    pub sessions: Vec<OpenCodeSessionMeta>,
    pub returned: usize,
    pub checked_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientImportResult {
    pub id: String,
    pub display_name: String,
    pub file_name: String,
    pub relative_path: String,
    pub manifest_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateClientManifestInput {
    pub name: String,
    #[serde(default)]
    pub config_path: Option<String>,
    #[serde(default)]
    pub server_url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ManifestOrigin {
    Embedded,
    Runtime,
}

impl ManifestOrigin {
    fn as_str(self) -> &'static str {
        match self {
            ManifestOrigin::Embedded => "embedded",
            ManifestOrigin::Runtime => "runtime",
        }
    }
}

#[derive(Clone, Debug)]
struct LoadedManifest {
    manifest: ClientManifest,
    origin: ManifestOrigin,
    source_path: Option<String>,
}

fn opencode_session_limit(limit: Option<u32>) -> u32 {
    match limit {
        None | Some(0) => 20,
        Some(n) if n > 50 => 50,
        Some(n) => n,
    }
}

/// Extrai somente metadados de sessao da resposta da API local do OpenCode.
/// Campos de mensagens/conteudo eventualmente presentes sao ignorados.
fn parse_session_list_body(status: u16, body: &str) -> Result<Vec<OpenCodeSessionMeta>, String> {
    match status {
        200 => {}
        401 | 403 => {
            return Err(format!(
                "Serviço local recusou a autenticação (HTTP {status})."
            ))
        }
        _ => {
            return Err(format!(
                "Serviço local respondeu HTTP {status}; sessões não puderam ser lidas."
            ))
        }
    }
    let root: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "A resposta do serviço local não está em um formato válido.".to_string())?;
    let data = root
        .get("data")
        .and_then(|d| d.as_array())
        .ok_or_else(|| "Resposta do serviço local sem lista de sessões reconhecida.".to_string())?;
    let mut out = Vec::new();
    for item in data {
        let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let time = item.get("time");
        let created_at_ms = time.and_then(|t| t.get("created")).and_then(|v| v.as_u64());
        let updated_at_ms = time.and_then(|t| t.get("updated")).and_then(|v| v.as_u64());
        let model = item.get("model");
        let provider_id = model
            .and_then(|m| m.get("providerID"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let model_id = model
            .and_then(|m| m.get("id"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        out.push(OpenCodeSessionMeta {
            id: id.to_string(),
            title,
            created_at_ms,
            updated_at_ms,
            provider_id,
            model_id,
        });
    }
    Ok(out)
}

#[derive(Clone, Debug)]
struct ProcessInfo {
    name: String,
    pid: u32,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Pasta de manifestos de tempo de execucao. `ZENTRA_MANIFESTS_DIR` tem prioridade
/// (usado em testes e sondas); caso contrario, fica em `<pasta de dados>/manifests`.
pub fn runtime_manifests_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ZENTRA_MANIFESTS_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    crate::settings::manifests_dir(&crate::settings::data_dir())
}

/// Carrega manifestos embutidos e permite sobrescrever/adicionar manifestos
/// em tempo de execucao, sem recompilar o ZENTRA.
pub fn load_manifests() -> (Vec<ClientManifest>, Vec<String>) {
    let dir = runtime_manifests_dir();
    let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
    (
        loaded.into_iter().map(|item| item.manifest).collect(),
        warnings,
    )
}

fn load_manifests_from_dir(runtime_dir: Option<&Path>) -> (Vec<LoadedManifest>, Vec<String>) {
    let mut loaded: Vec<LoadedManifest> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for raw in EMBEDDED_MANIFESTS {
        match parse_manifest(raw) {
            Ok(manifest) => loaded.push(LoadedManifest {
                manifest,
                origin: ManifestOrigin::Embedded,
                source_path: None,
            }),
            Err(e) => warnings.push(format!("Aplicativo interno inválido: {e}")),
        }
    }
    if let Some(dir) = runtime_dir {
        for (file_name, raw) in runtime_manifest_files(dir, &mut warnings) {
            match parse_manifest(&raw) {
                Ok(manifest) => {
                    let source_path = Some(format!("manifests/{file_name}"));
                    if let Some(existing) = loaded
                        .iter_mut()
                        .find(|item| item.manifest.id == manifest.id)
                    {
                        if existing.origin == ManifestOrigin::Runtime {
                            warnings.push(format!(
                                "O arquivo {file_name} substitui outro aplicativo adicionado por você com o mesmo identificador '{}'.",
                                manifest.id
                            ));
                        }
                        existing.manifest = manifest;
                        existing.origin = ManifestOrigin::Runtime;
                        existing.source_path = source_path;
                    } else {
                        loaded.push(LoadedManifest {
                            manifest,
                            origin: ManifestOrigin::Runtime,
                            source_path,
                        });
                    }
                }
                Err(e) => warnings.push(format!("Arquivo {file_name} ignorado: {e}")),
            }
        }
    }
    loaded.sort_by(|a, b| {
        a.manifest
            .display_name
            .to_lowercase()
            .cmp(&b.manifest.display_name.to_lowercase())
    });
    (loaded, warnings)
}

fn is_client_manifest_name(name: &str) -> bool {
    name.to_lowercase().ends_with(".client.json")
}

fn runtime_manifest_files(dir: &Path, warnings: &mut Vec<String>) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(is_client_manifest_name)
                    .unwrap_or(false)
        })
        .collect();
    paths.sort();
    let total = paths.len();
    if total > MAX_RUNTIME_MANIFESTS {
        warnings.push(format!(
            "Limite de {MAX_RUNTIME_MANIFESTS} aplicativos adicionados por você excedido: {} arquivo(s) ignorado(s).",
            total - MAX_RUNTIME_MANIFESTS
        ));
        paths.truncate(MAX_RUNTIME_MANIFESTS);
    }
    let mut out = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match fs::read_to_string(&path) {
            Ok(raw) => out.push((name, raw)),
            Err(e) => warnings.push(format!("Arquivo {name} não pôde ser lido: {e}")),
        }
    }
    out
}

fn has_minimal_detection(detection: &DetectionSpec) -> bool {
    !detection.install_globs.is_empty()
        || !detection.process_names.is_empty()
        || !detection.config_globs.is_empty()
        || !detection.data_globs.is_empty()
        || !detection.ports.is_empty()
        || !detection.registry_names.is_empty()
}

/// Valida o id usado tambem como nome de arquivo: impede separadores de caminho,
/// `..`, espacos e caracteres fora de `[a-z0-9._-]`.
fn valid_manifest_id(id: &str) -> bool {
    const MAX_ID_LEN: usize = 64;
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .chars()
            .next()
            .map(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            .unwrap_or(false)
        && id.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.'
        })
}

pub fn parse_manifest(raw: &str) -> Result<ClientManifest, String> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let mut m: ClientManifest = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
    m.id = m.id.trim().to_string();
    m.display_name = m.display_name.trim().to_string();
    if m.manifest_version != 1 {
        return Err(format!(
            "Versão do arquivo não suportada: {}",
            m.manifest_version
        ));
    }
    if m.id.is_empty() || m.display_name.is_empty() {
        return Err("O arquivo precisa informar um identificador e um nome.".to_string());
    }
    if !valid_manifest_id(&m.id) {
        return Err(
            "Identificador inválido: use apenas letras minúsculas, números, '-', '_' e '.' (até 64 caracteres, começando por letra ou número)"
                .to_string(),
        );
    }
    if !has_minimal_detection(&m.detection) {
        return Err(
            "detecção ausente: informe ao menos uma pasta, arquivo, processo, porta ou registro do Windows"
                .to_string(),
        );
    }
    Ok(m)
}

fn import_manifest_into_dir(
    runtime_dir: &Path,
    source: &Path,
) -> Result<ClientImportResult, String> {
    const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
    let meta =
        fs::metadata(source).map_err(|e| format!("Arquivo não encontrado ou inacessível: {e}"))?;
    if !meta.is_file() {
        return Err("O caminho selecionado não é um arquivo.".to_string());
    }
    if meta.len() == 0 {
        return Err("O arquivo selecionado está vazio.".to_string());
    }
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "Arquivo grande demais: limite de {} KB por arquivo.",
            MAX_MANIFEST_BYTES / 1024
        ));
    }
    let raw = fs::read_to_string(source)
        .map_err(|e| format!("Falha ao ler o arquivo selecionado: {e}"))?;
    let manifest = parse_manifest(&raw).map_err(|e| format!("Arquivo inválido: {e}"))?;

    // O id ja foi validado como [a-z0-9._-]; o nome de destino e sempre relativo a pasta.
    let file_name = format!("{}.client.json", manifest.id);
    fs::create_dir_all(runtime_dir)
        .map_err(|e| format!("Falha ao preparar a pasta de aplicativos: {e}"))?;

    let mut warnings: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(runtime_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_string())
            else {
                continue;
            };
            if name.eq_ignore_ascii_case(&file_name)
                || !is_client_manifest_name(&name)
                || !path.is_file()
            {
                continue;
            }
            if let Ok(existing_raw) = fs::read_to_string(&path) {
                if let Ok(existing) = parse_manifest(&existing_raw) {
                    if existing.id == manifest.id {
                        return Err(format!(
                            "Já existe outro aplicativo adicionado por você com o identificador '{}' no arquivo {name}. Remova-o antes de importar.",
                            manifest.id
                        ));
                    }
                }
            }
        }
    }

    let target = runtime_dir.join(&file_name);
    if target.exists() {
        let backup = runtime_dir.join(format!("{file_name}.bak"));
        fs::copy(&target, &backup)
            .map_err(|e| format!("Falha ao preservar o arquivo existente em .bak: {e}"))?;
        warnings.push(format!(
            "O arquivo existente {file_name} foi preservado como {file_name}.bak antes da substituição."
        ));
    }
    let overrides_embedded = EMBEDDED_MANIFESTS
        .iter()
        .filter_map(|raw| parse_manifest(raw).ok())
        .any(|embedded| embedded.id == manifest.id);
    if overrides_embedded {
        warnings.push(format!(
            "O identificador '{}' coincide com um aplicativo interno e passa a substituí-lo.",
            manifest.id
        ));
    }

    let canonical = format!(
        "{}\n",
        serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("Falha ao salvar o arquivo: {e}"))?
    );
    crate::settings::atomic_write(&target, canonical.as_bytes())?;

    let (loaded, load_warnings) = load_manifests_from_dir(Some(runtime_dir));
    warnings.extend(load_warnings);
    Ok(ClientImportResult {
        id: manifest.id.clone(),
        display_name: manifest.display_name.clone(),
        file_name: file_name.clone(),
        relative_path: format!("manifests/{file_name}"),
        manifest_count: loaded.len(),
        warnings,
    })
}

fn import_manifest_from_source(source_path: &str) -> Result<ClientImportResult, String> {
    let runtime_dir = runtime_manifests_dir();
    let result = import_manifest_into_dir(&runtime_dir, Path::new(source_path))?;
    let root = crate::settings::data_dir();
    crate::diagnostics::record(
        &root,
        "info",
        "connectivity",
        "manifest",
        "import-client",
        "success",
        &format!(
            "Aplicativo '{}' importado como {} ({} aplicativo(s) carregado(s)).",
            result.id, result.file_name, result.manifest_count
        ),
    );
    Ok(result)
}

#[tauri::command]
pub async fn import_client_manifest(source_path: String) -> Result<ClientImportResult, String> {
    match tauri::async_runtime::spawn_blocking(move || import_manifest_from_source(&source_path))
        .await
    {
        Ok(result) => result,
        Err(_) => Err("Falha interna ao importar o aplicativo.".to_string()),
    }
}

fn slug_manifest_id(name: &str) -> String {
    fn fold(c: char) -> Option<char> {
        let lower = c.to_lowercase().next().unwrap_or(c);
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            return Some(lower);
        }
        match lower {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            'ñ' => Some('n'),
            _ => None,
        }
    }
    let mut out = String::new();
    let mut last_dash = false;
    for c in name.chars() {
        if let Some(ch) = fold(c) {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('-') {
            out.pop();
        }
    }
    out
}

fn normalize_glob_separators(input: &str) -> String {
    let replaced = input.trim().replace('\\', "/");
    let mut out = String::with_capacity(replaced.len());
    let mut prev_slash = false;
    for ch in replaced.chars() {
        if ch == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    while out.ends_with('/') {
        out.pop();
    }
    out
}

fn replace_percent_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '(' || c == ')')
            {
                out.push('{');
                out.push_str(&name.to_uppercase());
                out.push('}');
            } else {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn config_glob_from_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Informe uma pasta ou arquivo de configuração.".to_string());
    }
    let normalized = normalize_glob_separators(trimmed);
    let mut glob = replace_percent_env_vars(&normalized);
    if let Some(rest) = glob.strip_prefix("~/") {
        glob = format!("{{USERPROFILE}}/{rest}");
    }
    let starts_with_placeholder = glob.starts_with('{');
    let bytes = glob.as_bytes();
    let has_drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if !starts_with_placeholder && !has_drive {
        return Err(
            "Informe um caminho absoluto (ex.: %APPDATA%\\MeuApp\\config.json) ou use {APPDATA}/{USERPROFILE}."
                .to_string(),
        );
    }
    if has_drive && !starts_with_placeholder {
        let lower = glob.to_lowercase();
        let mut roots: Vec<(&'static str, String)> = [
            "LOCALAPPDATA",
            "USERPROFILE",
            "APPDATA",
            "PROGRAMDATA",
            "PROGRAMFILES(X86)",
            "PROGRAMFILES",
            "SYSTEMROOT",
        ]
        .iter()
        .filter_map(|name| {
            std::env::var(name)
                .ok()
                .map(|value| (*name, normalize_glob_separators(&value)))
        })
        .filter(|(_, value)| !value.is_empty())
        .collect();
        roots.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
        for (name, root) in roots {
            let root_lower = root.to_lowercase();
            if lower == root_lower {
                glob = format!("{{{name}}}");
                break;
            }
            let prefix = format!("{root_lower}/");
            if lower.starts_with(&prefix) {
                if let Some(rest) = glob.get(prefix.len()..) {
                    glob = format!("{{{name}}}{rest}");
                }
                break;
            }
        }
    }
    let last = glob.rsplit('/').next().unwrap_or(&glob);
    let has_wildcard = last.contains('*') || last.contains('?');
    let looks_like_file = last.contains('.');
    if !has_wildcard && !looks_like_file {
        glob.push_str("/*.json");
    }
    Ok(glob)
}

fn extract_local_port(url: &str) -> Option<u16> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("http://") {
        &trimmed[7..]
    } else if lower.starts_with("https://") {
        &trimmed[8..]
    } else if trimmed.contains("://") {
        return None;
    } else {
        trimmed
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port_text) = host_port.rsplit_once(':')?;
    let host = host.trim_matches(['[', ']']);
    if !(host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost")) {
        return None;
    }
    if port_text.is_empty() || !port_text.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    port_text.parse::<u16>().ok().filter(|port| *port > 0)
}

fn create_manifest_in_dir(
    runtime_dir: &Path,
    input: &CreateClientManifestInput,
) -> Result<ClientImportResult, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Informe o nome do aplicativo.".to_string());
    }
    let id = slug_manifest_id(name);
    if id.is_empty() || !valid_manifest_id(&id) {
        return Err(
            "Não foi possível gerar um identificador válido a partir do nome: use ao menos uma letra ou número."
                .to_string(),
        );
    }
    let config_path = input
        .config_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let server_url = input
        .server_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if config_path.is_none() && server_url.is_none() {
        return Err(
            "Informe ao menos uma pasta/arquivo de configuração ou uma URL local do servidor."
                .to_string(),
        );
    }

    for raw in EMBEDDED_MANIFESTS {
        if let Ok(embedded) = parse_manifest(raw) {
            if embedded.id == id {
                return Err(format!(
                    "Já existe um aplicativo interno com o identificador '{id}'. Escolha outro nome para o aplicativo."
                ));
            }
        }
    }

    let file_name = format!("{id}.client.json");
    if let Ok(entries) = fs::read_dir(runtime_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(existing_name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_string())
            else {
                continue;
            };
            if !is_client_manifest_name(&existing_name) || !path.is_file() {
                continue;
            }
            if existing_name.eq_ignore_ascii_case(&file_name) {
                return Err(format!(
                    "Já existe um aplicativo adicionado por você com o identificador '{id}' no arquivo {existing_name}. Remova-o antes de criar outro."
                ));
            }
            if let Ok(existing_raw) = fs::read_to_string(&path) {
                if let Ok(existing) = parse_manifest(&existing_raw) {
                    if existing.id == id {
                        return Err(format!(
                            "Já existe um aplicativo adicionado por você com o identificador '{id}' no arquivo {existing_name}. Escolha outro nome para o aplicativo."
                        ));
                    }
                }
            }
        }
    }

    let mut config_globs: Vec<String> = Vec::new();
    if let Some(path) = config_path {
        config_globs.push(config_glob_from_path(path)?);
    }
    let ports: Vec<u16> = server_url
        .and_then(extract_local_port)
        .into_iter()
        .collect();
    if config_globs.is_empty() && ports.is_empty() {
        return Err(
            "URL do servidor deve ser local (127.0.0.1 ou localhost) com porta explícita, ex.: http://127.0.0.1:8765; ou informe uma pasta/arquivo de configuração."
                .to_string(),
        );
    }

    let config_formats = if config_globs
        .iter()
        .any(|g| g.to_lowercase().ends_with(".yaml") || g.to_lowercase().ends_with(".yml"))
    {
        vec!["yaml".to_string()]
    } else if config_globs
        .iter()
        .any(|g| g.to_lowercase().ends_with(".toml"))
    {
        vec!["toml".to_string()]
    } else {
        vec!["json".to_string()]
    };

    let manifest = ClientManifest {
        manifest_version: 1,
        id: id.clone(),
        display_name: name.to_string(),
        publisher: String::new(),
        supported_os: vec!["windows".to_string()],
        detection: DetectionSpec {
            install_globs: Vec::new(),
            process_names: Vec::new(),
            config_globs: config_globs.clone(),
            data_globs: Vec::new(),
            ports: ports.clone(),
            registry_names: Vec::new(),
            version_command: None,
            version_from_path: false,
        },
        auth_methods: Vec::new(),
        connection_methods: Vec::new(),
        config_formats,
        capabilities: Capabilities::default(),
        limitations: vec![
            "Adicionado pelo formulário: o ZENTRA identifica o aplicativo no computador, mas ainda não verifica a conexão."
                .to_string(),
        ],
        docs: Vec::new(),
        adapter: AdapterSpec {
            probe: "none".to_string(),
        },
    };
    let raw =
        serde_json::to_string(&manifest).map_err(|e| format!("Falha ao salvar o arquivo: {e}"))?;
    let parsed = parse_manifest(&raw).map_err(|e| format!("Arquivo gerado inválido: {e}"))?;

    fs::create_dir_all(runtime_dir)
        .map_err(|e| format!("Falha ao preparar a pasta de aplicativos: {e}"))?;
    let canonical = format!(
        "{}\n",
        serde_json::to_string_pretty(&parsed)
            .map_err(|e| format!("Falha ao salvar o arquivo: {e}"))?
    );
    let target = runtime_dir.join(&file_name);
    crate::settings::atomic_write(&target, canonical.as_bytes())?;

    let (loaded, warnings) = load_manifests_from_dir(Some(runtime_dir));
    Ok(ClientImportResult {
        id: parsed.id.clone(),
        display_name: parsed.display_name.clone(),
        file_name: file_name.clone(),
        relative_path: format!("manifests/{file_name}"),
        manifest_count: loaded.len(),
        warnings,
    })
}

fn create_manifest_from_input(
    input: &CreateClientManifestInput,
) -> Result<ClientImportResult, String> {
    let runtime_dir = runtime_manifests_dir();
    let result = create_manifest_in_dir(&runtime_dir, input)?;
    let root = crate::settings::data_dir();
    crate::diagnostics::record(
        &root,
        "info",
        "connectivity",
        "manifest",
        "create-client",
        "success",
        &format!(
            "Aplicativo '{}' criado pelo formulário como {} ({} aplicativo(s) carregado(s)).",
            result.id, result.file_name, result.manifest_count
        ),
    );
    Ok(result)
}

#[tauri::command]
pub async fn create_client_manifest(
    input: CreateClientManifestInput,
) -> Result<ClientImportResult, String> {
    match tauri::async_runtime::spawn_blocking(move || create_manifest_from_input(&input)).await {
        Ok(result) => result,
        Err(_) => Err("Falha interna ao criar o aplicativo.".to_string()),
    }
}

fn expand_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('}') {
            let name = &after[..end];
            let value = std::env::var(name).unwrap_or_default();
            out.push_str(&value);
            rest = &after[end + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn wildcard_matches(name: &str, pattern: &str) -> bool {
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    fn go(n: &[char], p: &[char]) -> bool {
        if p.is_empty() {
            return n.is_empty();
        }
        if p[0] == '*' {
            return go(n, &p[1..]) || (!n.is_empty() && go(&n[1..], p));
        }
        !n.is_empty() && n[0] == p[0] && go(&n[1..], &p[1..])
    }
    go(&n, &p)
}

fn expand_components(prefix: &Path, comps: &[String], out: &mut Vec<PathBuf>) {
    let Some(first) = comps.first() else {
        out.push(prefix.to_path_buf());
        return;
    };
    if first.contains('*') {
        if let Ok(entries) = fs::read_dir(prefix) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if wildcard_matches(&name, first) {
                    expand_components(&entry.path(), &comps[1..], out);
                }
            }
        }
    } else {
        expand_components(&prefix.join(first), &comps[1..], out);
    }
}

pub fn expand_glob(pattern: &str) -> Vec<PathBuf> {
    let expanded = expand_vars(pattern);
    let comps: Vec<String> = expanded
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if comps.is_empty() {
        return Vec::new();
    }
    let (root, rest): (PathBuf, &[String]) = if comps[0].ends_with(':') {
        (PathBuf::from(format!("{}\\", comps[0])), &comps[1..])
    } else {
        return Vec::new();
    };
    let mut found = Vec::new();
    expand_components(&root, rest, &mut found);
    found.retain(|p| p.exists());
    found.sort();
    found
}

fn version_from_path(path: &Path) -> Option<String> {
    for comp in path.iter() {
        let s = comp.to_string_lossy();
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() >= 3 {
            let nums: Vec<String> = parts
                .iter()
                .map(|p| {
                    p.chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect::<String>()
                })
                .collect();
            if nums.iter().all(|n| !n.is_empty()) && nums[0].len() <= 3 {
                return Some(format!("{}.{}.{}", nums[0], nums[1], nums[2]));
            }
        }
    }
    None
}

#[cfg(windows)]
fn hidden(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
fn hidden(cmd: &mut Command) -> &mut Command {
    cmd
}

fn run_capture(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hidden(&mut cmd);
    let mut child = cmd.spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => return None,
        }
    }
    let output = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn scan_processes() -> Vec<ProcessInfo> {
    #[cfg(not(windows))]
    return Vec::new();
    #[cfg(windows)]
    {
        let Some(raw) = run_capture("tasklist", &["/FO", "CSV", "/NH"], Duration::from_secs(5))
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for line in raw.lines() {
            let line = line.trim();
            if !line.starts_with('"') {
                continue;
            }
            let fields: Vec<&str> = line.trim_matches('"').split("\",\"").collect();
            if fields.len() < 2 {
                continue;
            }
            let name = fields[0].trim_end_matches(".exe").to_string();
            if let Ok(pid) = fields[1].parse::<u32>() {
                out.push(ProcessInfo { name, pid });
            }
        }
        out
    }
}

fn scan_ports(pids: &[u32]) -> Vec<u16> {
    #[cfg(not(windows))]
    return Vec::new();
    #[cfg(windows)]
    {
        if pids.is_empty() {
            return Vec::new();
        }
        let Some(raw) = run_capture("netstat", &["-ano", "-p", "TCP"], Duration::from_secs(5))
        else {
            return Vec::new();
        };
        let mut ports = Vec::new();
        for line in raw.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 5
                || !cols[0].eq_ignore_ascii_case("TCP")
                || !cols[3].eq_ignore_ascii_case("LISTENING")
            {
                continue;
            }
            let Ok(pid) = cols[4].parse::<u32>() else {
                continue;
            };
            if !pids.contains(&pid) {
                continue;
            }
            if let Some(port) = cols[1]
                .rsplit(':')
                .next()
                .and_then(|p| p.parse::<u16>().ok())
            {
                if !ports.contains(&port) {
                    ports.push(port);
                }
            }
        }
        ports.sort();
        ports
    }
}

fn scan_registry(names: &[String]) -> Option<(String, Option<String>)> {
    #[cfg(not(windows))]
    {
        let _ = names;
        return None;
    }
    #[cfg(windows)]
    {
        if names.is_empty() {
            return None;
        }
        let roots = [
            "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            "HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ];
        for root in roots {
            let Some(raw) = run_capture("reg", &["query", root, "/s"], Duration::from_secs(8))
            else {
                continue;
            };
            let mut name: Option<String> = None;
            let mut version: Option<String> = None;
            let mut install: Option<String> = None;
            let finish = |name: &Option<String>,
                          version: &Option<String>,
                          install: &Option<String>|
             -> Option<(String, Option<String>)> {
                let n = name.as_ref()?;
                let lname = n.to_lowercase();
                if names.iter().any(|wanted| lname == wanted.to_lowercase()) {
                    let path = install.clone().unwrap_or_default().trim().to_string();
                    Some((path, version.clone()))
                } else {
                    None
                }
            };
            for line in raw.lines() {
                let line = line.trim();
                if line.starts_with("HKEY_") {
                    if let Some(hit) = finish(&name, &version, &install) {
                        return Some(hit);
                    }
                    name = None;
                    version = None;
                    install = None;
                } else if let Some(rest) = line.strip_prefix("DisplayName") {
                    name = rest.split("REG_SZ").nth(1).map(|s| s.trim().to_string());
                } else if let Some(rest) = line.strip_prefix("DisplayVersion") {
                    version = rest.split("REG_SZ").nth(1).map(|s| s.trim().to_string());
                } else if let Some(rest) = line.strip_prefix("InstallLocation") {
                    install = rest.split("REG_SZ").nth(1).map(|s| s.trim().to_string());
                }
            }
            if let Some(hit) = finish(&name, &version, &install) {
                return Some(hit);
            }
        }
        None
    }
}

pub fn build_status_steps(
    detected: bool,
    identified: bool,
    compatible: bool,
    configured: bool,
) -> Vec<String> {
    let mut steps = Vec::new();
    if detected {
        steps.push("Detectado".to_string());
    }
    if detected && identified {
        steps.push("Identificado".to_string());
    }
    if detected && compatible {
        steps.push("Compatível".to_string());
    }
    if detected && configured {
        steps.push("Configurado".to_string());
    }
    steps
}

fn scan_outside(loaded: &LoadedManifest, processes: &[ProcessInfo]) -> ClientInventoryItem {
    let client = &loaded.manifest;
    let install_paths: Vec<PathBuf> = client
        .detection
        .install_globs
        .iter()
        .flat_map(|g| expand_glob(g))
        .filter(|p| p.is_file())
        .collect();
    let config_paths: Vec<String> = client
        .detection
        .config_globs
        .iter()
        .flat_map(|g| expand_glob(g))
        .map(|p| p.display().to_string())
        .collect();
    let data_paths: Vec<String> = client
        .detection
        .data_globs
        .iter()
        .flat_map(|g| expand_glob(g))
        .map(|p| p.display().to_string())
        .collect();
    let matched_procs: Vec<&ProcessInfo> = processes
        .iter()
        .filter(|p| {
            client
                .detection
                .process_names
                .iter()
                .any(|want| want.eq_ignore_ascii_case(p.name.trim_end_matches(".exe")))
        })
        .collect();
    let process_running = !matched_procs.is_empty();
    let process_ids: Vec<u32> = matched_procs.iter().map(|p| p.pid).collect();
    let listening_ports = scan_ports(&process_ids);

    let registry_hit = if install_paths.is_empty() {
        scan_registry(&client.detection.registry_names)
    } else {
        None
    };

    let detected = !install_paths.is_empty()
        || process_running
        || registry_hit.is_some()
        || !data_paths.is_empty();
    let install_path = install_paths
        .first()
        .map(|p| p.display().to_string())
        .or_else(|| {
            registry_hit
                .as_ref()
                .and_then(|h| (!h.0.is_empty()).then(|| h.0.clone()))
        });

    let (version, version_source) = if let Some(v) =
        install_paths.first().and_then(|p| version_from_path(p))
    {
        (Some(v), Some("caminho de instalação".to_string()))
    } else if let (Some(cmd), Some(install)) =
        (&client.detection.version_command, install_paths.first())
    {
        let install_dir = install
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let program = cmd[0]
            .replace("{installDir}", &install_dir)
            .replace("{installPath}", &install.display().to_string());
        let args: Vec<String> = cmd[1..]
            .iter()
            .map(|a| a.replace("{installDir}", &install_dir))
            .collect();
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let parsed = run_capture(&program, &arg_refs, Duration::from_secs(3))
            .and_then(|out| out.lines().next().map(|l| l.trim().to_string()))
            .filter(|v| !v.is_empty() && v.len() <= 32 && v.chars().any(|c| c.is_ascii_digit()));
        (parsed, Some("comando --version do cliente".to_string()))
    } else if let Some(h) = &registry_hit {
        (
            h.1.clone().filter(|v| !v.is_empty()),
            Some("registro de instalação do Windows".to_string()),
        )
    } else {
        (None, None)
    };

    let compatible = !client.connection_methods.is_empty();
    let configured = !config_paths.is_empty();
    let status_steps = build_status_steps(detected, version.is_some(), compatible, configured);

    ClientInventoryItem {
        manifest: client.clone(),
        manifest_origin: loaded.origin.as_str().to_string(),
        manifest_source_path: loaded.source_path.clone(),
        detected,
        install_path,
        version,
        version_source,
        process_running,
        process_ids,
        listening_ports,
        config_paths,
        data_paths,
        status_steps,
    }
}

pub fn scan_inventory() -> ClientInventory {
    let dir = runtime_manifests_dir();
    let (manifests, warnings) = load_manifests_from_dir(Some(&dir));
    let processes = if cfg!(windows) {
        scan_processes()
    } else {
        Vec::new()
    };
    let clients = manifests
        .iter()
        .map(|item| scan_outside(item, &processes))
        .collect();
    ClientInventory {
        clients,
        scanned_at_ms: now_ms(),
        scan_methods: SCAN_METHODS.iter().map(|s| s.to_string()).collect(),
        warnings,
    }
}

fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn http_get_local(port: u16, path: &str, auth: &str) -> Result<(u16, String), String> {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("falha ao conectar em 127.0.0.1:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {auth}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, body.to_string()))
}

struct OpenCodeLocalEndpoint {
    port: u16,
    auth: String,
}

/// Resolve porta local e cabecalho Basic auth reaproveitando a descoberta do
/// inventario. A senha do service.json permanece apenas em memoria.
fn opencode_local_endpoint(item: &ClientInventoryItem) -> Result<OpenCodeLocalEndpoint, String> {
    if !item.process_running {
        return Err("OpenCode não está em execução; serviço local não encontrado.".into());
    }
    let Some(port) = item.listening_ports.first().copied() else {
        return Err(
            "Processo do OpenCode em execução, mas nenhuma porta TCP local foi encontrada.".into(),
        );
    };
    let Some(service_file) = item
        .config_paths
        .iter()
        .find(|p| p.to_lowercase().ends_with("service.json"))
        .cloned()
    else {
        return Err("service.json não encontrado; autenticação local indisponível.".into());
    };
    let password = fs::read_to_string(&service_file)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("password").and_then(|p| p.as_str()).map(String::from));
    let Some(password) = password else {
        return Err("service.json sem senha local legível.".into());
    };
    let auth = format!(
        "Basic {}",
        base64(format!("opencode:{password}").as_bytes())
    );
    Ok(OpenCodeLocalEndpoint { port, auth })
}

fn probe_opencode(item: &ClientInventoryItem) -> ConnectionVerification {
    let base = ConnectionVerification {
        client_id: item.manifest.id.clone(),
        supported: true,
        verified: false,
        detail: String::new(),
        method: "API oficial do OpenCode (HTTP local, Basic auth)".to_string(),
        sessions_visible: None,
        checked_at_ms: now_ms(),
    };
    let endpoint = match opencode_local_endpoint(item) {
        Ok(e) => e,
        Err(detail) => return ConnectionVerification { detail, ..base },
    };
    let port = endpoint.port;
    let auth = endpoint.auth;
    match http_get_local(port, "/api/session?limit=1&order=desc", &auth) {
        Ok((200, body)) => {
            let count = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| {
                    v.get("data")
                        .and_then(|d| d.as_array())
                        .map(|a| a.len() as u32)
                });
            let detail = match count {
                Some(n) => format!("API local autenticada (HTTP 200). A consulta de teste listou {n} sessão(ões) recente(s). Nenhum conteúdo foi lido."),
                None => "API local autenticada (HTTP 200). Resposta sem lista de sessões reconhecida.".to_string(),
            };
            ConnectionVerification {
                verified: true,
                detail,
                sessions_visible: count,
                ..base
            }
        }
        Ok((401, _)) | Ok((403, _)) => ConnectionVerification {
            detail: "Serviço local respondeu, mas recusou a autenticação (HTTP 401/403).".into(),
            ..base
        },
        Ok((status, _)) => ConnectionVerification {
            detail: format!("Serviço local respondeu HTTP {status}; conexão não confirmada."),
            ..base
        },
        Err(e) => ConnectionVerification {
            detail: format!("Falha ao consultar a API local: {e}"),
            ..base
        },
    }
}

pub fn verify_connection(client_id: &str) -> ConnectionVerification {
    let inventory = scan_inventory();
    let Some(item) = inventory
        .clients
        .iter()
        .find(|c| c.manifest.id == client_id)
    else {
        return ConnectionVerification {
            client_id: client_id.to_string(),
            supported: false,
            verified: false,
            detail: "Cliente não encontrado no registro de manifestos.".into(),
            method: String::new(),
            sessions_visible: None,
            checked_at_ms: now_ms(),
        };
    };
    match item.manifest.adapter.probe.as_str() {
        "opencode-http-basic" => probe_opencode(item),
        _ => ConnectionVerification {
            client_id: item.manifest.id.clone(),
            supported: false,
            verified: false,
            detail: "Verificação de conexão ainda não implementada para este cliente. Apenas detecção local está ativa.".into(),
            method: "não implementado".into(),
            sessions_visible: None,
            checked_at_ms: now_ms(),
        },
    }
}

fn list_opencode_sessions_for_item(
    item: &ClientInventoryItem,
    limit: u32,
) -> Result<OpenCodeSessionList, String> {
    let endpoint = opencode_local_endpoint(item)?;
    let path = format!("/api/session?limit={limit}&order=desc");
    let (status, body) = http_get_local(endpoint.port, &path, &endpoint.auth)
        .map_err(|e| format!("Falha ao consultar a API local do OpenCode: {e}"))?;
    let sessions = parse_session_list_body(status, &body)?;
    Ok(OpenCodeSessionList {
        returned: sessions.len(),
        sessions,
        checked_at_ms: now_ms(),
    })
}

/// Lista somente metadados das sessoes do OpenCode usando a API HTTP local
/// autenticada. Nenhum conteudo de mensagem e lido ou retornado.
pub fn list_opencode_sessions(limit: Option<u32>) -> Result<OpenCodeSessionList, String> {
    let inventory = scan_inventory();
    let Some(item) = inventory
        .clients
        .iter()
        .find(|c| c.manifest.id == "opencode")
    else {
        return Err("Manifesto do OpenCode não encontrado no inventário.".to_string());
    };
    if item.manifest.adapter.probe != "opencode-http-basic" {
        return Err(
            "Leitura de sessões não implementada para o adaptador deste cliente.".to_string(),
        );
    }
    list_opencode_sessions_for_item(item, opencode_session_limit(limit))
}

#[tauri::command]
pub async fn opencode_list_sessions(limit: Option<u32>) -> Result<OpenCodeSessionList, String> {
    match tauri::async_runtime::spawn_blocking(move || list_opencode_sessions(limit)).await {
        Ok(result) => result,
        Err(_) => Err("Falha interna ao listar sessões do OpenCode.".to_string()),
    }
}

#[tauri::command]
pub fn client_manifests() -> Vec<ClientManifest> {
    load_manifests().0
}

#[tauri::command]
pub async fn client_inventory() -> ClientInventory {
    match tauri::async_runtime::spawn_blocking(scan_inventory).await {
        Ok(inv) => inv,
        Err(_) => ClientInventory {
            clients: Vec::new(),
            scanned_at_ms: now_ms(),
            scan_methods: Vec::new(),
            warnings: vec!["Falha interna ao executar a detecção.".to_string()],
        },
    }
}

#[tauri::command]
pub async fn verify_client_connection(client_id: String) -> ConnectionVerification {
    match tauri::async_runtime::spawn_blocking(move || verify_connection(&client_id)).await {
        Ok(v) => v,
        Err(_) => ConnectionVerification {
            client_id: String::new(),
            supported: false,
            verified: false,
            detail: "Falha interna ao verificar a conexão.".to_string(),
            method: String::new(),
            sessions_visible: None,
            checked_at_ms: now_ms(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "zentra-conn-{label}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("cria pasta de teste");
        dir
    }

    fn minimal_manifest(id: &str, display_name: &str) -> String {
        format!(
            r#"{{"manifestVersion":1,"id":"{id}","displayName":"{display_name}","detection":{{"processNames":["{id}"]}}}}"#
        )
    }

    #[test]
    fn embedded_manifests_are_valid_and_have_unique_ids() {
        let (loaded, warnings) = load_manifests_from_dir(None);
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert!(loaded.len() >= 2);
        assert!(loaded
            .iter()
            .all(|item| item.origin == ManifestOrigin::Embedded));
        assert!(loaded.iter().all(|item| item.source_path.is_none()));
        for pair in loaded.windows(2) {
            assert_ne!(pair[0].manifest.id, pair[1].manifest.id);
        }
    }

    #[test]
    fn runtime_manifest_loader_reads_only_client_json_with_origin() {
        let dir = test_temp_dir("origin");
        fs::write(
            dir.join("custom.client.json"),
            minimal_manifest("custom-app", "Custom App"),
        )
        .unwrap();
        fs::write(
            dir.join("legacy.json"),
            minimal_manifest("legacy-app", "Legacy App"),
        )
        .unwrap();
        fs::write(dir.join("notes.txt"), "nao e manifesto").unwrap();
        let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(loaded.len(), EMBEDDED_MANIFESTS.len() + 1);
        let custom = loaded
            .iter()
            .find(|item| item.manifest.id == "custom-app")
            .expect("manifesto de tempo de execucao carregado");
        assert_eq!(custom.origin, ManifestOrigin::Runtime);
        assert_eq!(custom.origin.as_str(), "runtime");
        assert_eq!(
            custom.source_path.as_deref(),
            Some("manifests/custom.client.json")
        );
        assert!(loaded.iter().all(|item| item.manifest.id != "legacy-app"));
        let opencode = loaded
            .iter()
            .find(|item| item.manifest.id == "opencode")
            .expect("manifesto embutido");
        assert_eq!(opencode.origin, ManifestOrigin::Embedded);
        assert_eq!(opencode.origin.as_str(), "embedded");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_manifest_overrides_embedded_by_id() {
        let dir = test_temp_dir("override");
        let raw = r#"{"manifestVersion":1,"id":"goose","displayName":"Goose Runtime","detection":{"processNames":["Goose"]}}"#;
        fs::write(dir.join("goose.client.json"), raw).unwrap();
        let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(loaded.len(), EMBEDDED_MANIFESTS.len());
        let goose = loaded
            .iter()
            .find(|item| item.manifest.id == "goose")
            .expect("goose presente");
        assert_eq!(goose.manifest.display_name, "Goose Runtime");
        assert_eq!(goose.origin, ManifestOrigin::Runtime);
        assert_eq!(
            goose.source_path.as_deref(),
            Some("manifests/goose.client.json")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_runtime_manifests_are_skipped_with_warning() {
        let dir = test_temp_dir("invalid");
        fs::write(dir.join("broken.client.json"), "{ isto nao e json").unwrap();
        fs::write(
            dir.join("traversal.client.json"),
            minimal_manifest("../evil", "Evil"),
        )
        .unwrap();
        fs::write(
            dir.join("nodetect.client.json"),
            r#"{"manifestVersion":1,"id":"nodetect","displayName":"Sem Deteccao","detection":{}}"#,
        )
        .unwrap();
        let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
        assert_eq!(loaded.len(), EMBEDDED_MANIFESTS.len());
        assert_eq!(warnings.len(), 3, "warnings: {warnings:?}");
        for name in [
            "broken.client.json",
            "traversal.client.json",
            "nodetect.client.json",
        ] {
            assert!(
                warnings.iter().any(|w| w.contains(name)),
                "faltou aviso de {name}: {warnings:?}"
            );
        }
        assert!(loaded
            .iter()
            .all(|item| item.origin == ManifestOrigin::Embedded));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_manifest_limit_is_enforced() {
        let dir = test_temp_dir("limit");
        for i in 0..(MAX_RUNTIME_MANIFESTS + 1) {
            let id = format!("m{i:02}");
            fs::write(
                dir.join(format!("{id}.client.json")),
                minimal_manifest(&id, &format!("App {i:02}")),
            )
            .unwrap();
        }
        let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
        assert_eq!(
            loaded.len(),
            EMBEDDED_MANIFESTS.len() + MAX_RUNTIME_MANIFESTS
        );
        assert!(
            warnings.iter().any(|w| w.contains("Limite de 32")),
            "warnings: {warnings:?}"
        );
        assert!(loaded.iter().all(|item| item.manifest.id != "m32"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_validation_checks_id_and_minimal_detection() {
        let ok = parse_manifest(&minimal_manifest("my-app_1.0", "My App")).expect("id valido");
        assert_eq!(ok.id, "my-app_1.0");
        let with_bom = format!("\u{feff}{}", minimal_manifest("bom-app", "BOM App"));
        assert_eq!(
            parse_manifest(&with_bom).expect("BOM tolerado").id,
            "bom-app"
        );
        let long_id = "a".repeat(65);
        for bad_id in [
            "../evil",
            "a/b",
            "a\\b",
            "MyApp",
            "com espaco",
            ".oculto",
            "",
            long_id.as_str(),
        ] {
            let raw = minimal_manifest(bad_id, "Invalido");
            let err = parse_manifest(&raw).expect_err("id invalido deve falhar");
            assert!(
                err.to_lowercase().contains("identificador"),
                "id={bad_id:?} erro={err}"
            );
        }
        let sem_deteccao = r#"{"manifestVersion":1,"id":"sem-deteccao","displayName":"Sem Deteccao","detection":{}}"#;
        let err = parse_manifest(sem_deteccao).expect_err("deteccao minima obrigatoria");
        assert!(err.contains("detecção"), "erro inesperado: {err}");
    }

    #[test]
    fn import_manifest_writes_canonical_file_and_returns_result() {
        let dir = test_temp_dir("import");
        let source_dir = test_temp_dir("import-src");
        let source = source_dir.join("origem.json");
        fs::write(
            &source,
            format!("\u{feff}{}", minimal_manifest("custom-app", "Custom App")),
        )
        .unwrap();
        let result = import_manifest_into_dir(&dir, &source).expect("importa manifesto valido");
        assert_eq!(result.id, "custom-app");
        assert_eq!(result.display_name, "Custom App");
        assert_eq!(result.file_name, "custom-app.client.json");
        assert_eq!(result.relative_path, "manifests/custom-app.client.json");
        assert_eq!(result.manifest_count, EMBEDDED_MANIFESTS.len() + 1);
        let target = dir.join("custom-app.client.json");
        assert!(target.is_file());
        let content = fs::read_to_string(&target).unwrap();
        assert!(!content.starts_with('\u{feff}'));
        assert!(
            content.contains("\"displayName\": \"Custom App\""),
            "conteudo: {content}"
        );
        let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        let imported = loaded
            .iter()
            .find(|item| item.manifest.id == "custom-app")
            .expect("manifesto importado carregado");
        assert_eq!(imported.origin, ManifestOrigin::Runtime);
        assert_eq!(
            imported.source_path.as_deref(),
            Some("manifests/custom-app.client.json")
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&source_dir);
    }

    #[test]
    fn import_manifest_rejects_invalid_sources() {
        let dir = test_temp_dir("import-bad");
        let source_dir = test_temp_dir("import-bad-src");
        let missing = source_dir.join("nao-existe.json");
        let err = import_manifest_into_dir(&dir, &missing).expect_err("arquivo ausente");
        assert!(err.contains("não encontrado"), "erro: {err}");
        let err = import_manifest_into_dir(&dir, &source_dir).expect_err("caminho e pasta");
        assert!(err.contains("não é um arquivo"), "erro: {err}");
        let empty = source_dir.join("vazio.json");
        fs::write(&empty, "").unwrap();
        let err = import_manifest_into_dir(&dir, &empty).expect_err("arquivo vazio");
        assert!(err.contains("vazio"), "erro: {err}");
        let invalid_json = source_dir.join("invalido.json");
        fs::write(&invalid_json, "{ quebrado").unwrap();
        let err = import_manifest_into_dir(&dir, &invalid_json).expect_err("json invalido");
        assert!(err.contains("Arquivo inválido"), "erro: {err}");
        let no_detection = source_dir.join("sem-deteccao.json");
        fs::write(
            &no_detection,
            r#"{"manifestVersion":1,"id":"sem-deteccao","displayName":"Sem Deteccao","detection":{}}"#,
        )
        .unwrap();
        let err = import_manifest_into_dir(&dir, &no_detection).expect_err("sem deteccao");
        assert!(err.contains("detecção"), "erro: {err}");
        let bad_id = source_dir.join("id-invalido.json");
        fs::write(&bad_id, minimal_manifest("../fora", "Fora")).unwrap();
        let err = import_manifest_into_dir(&dir, &bad_id).expect_err("id invalido");
        assert!(err.contains("Identificador inválido"), "erro: {err}");
        assert!(
            fs::read_dir(&dir).unwrap().next().is_none(),
            "nada deve ser gravado em falha"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&source_dir);
    }

    #[test]
    fn import_manifest_backs_up_existing_and_detects_id_collision() {
        let dir = test_temp_dir("import-collision");
        let source_dir = test_temp_dir("import-collision-src");
        let v1 = source_dir.join("v1.json");
        fs::write(&v1, minimal_manifest("custom-app", "Custom One")).unwrap();
        let first = import_manifest_into_dir(&dir, &v1).expect("primeira importacao");
        assert!(!first.warnings.iter().any(|w| w.contains(".bak")));

        let v2 = source_dir.join("v2.json");
        fs::write(&v2, minimal_manifest("custom-app", "Custom Two")).unwrap();
        let second = import_manifest_into_dir(&dir, &v2).expect("substituicao com backup");
        assert!(
            second.warnings.iter().any(|w| w.contains(".bak")),
            "warnings: {:?}",
            second.warnings
        );
        let backup = dir.join("custom-app.client.json.bak");
        assert!(backup.is_file());
        assert!(fs::read_to_string(&backup).unwrap().contains("Custom One"));
        assert!(fs::read_to_string(dir.join("custom-app.client.json"))
            .unwrap()
            .contains("Custom Two"));

        fs::write(
            dir.join("outro-nome.client.json"),
            minimal_manifest("custom-app", "Outro"),
        )
        .unwrap();
        let v3 = source_dir.join("v3.json");
        fs::write(&v3, minimal_manifest("custom-app", "Custom Three")).unwrap();
        let err = import_manifest_into_dir(&dir, &v3).expect_err("colisao de id em outro arquivo");
        assert!(err.contains("Já existe outro aplicativo"), "erro: {err}");
        assert!(err.contains("outro-nome.client.json"), "erro: {err}");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&source_dir);
    }

    #[test]
    fn import_manifest_warns_when_overriding_embedded_id() {
        let dir = test_temp_dir("import-embedded");
        let source_dir = test_temp_dir("import-embedded-src");
        let source = source_dir.join("goose.json");
        fs::write(&source, minimal_manifest("goose", "Goose Importado")).unwrap();
        let result = import_manifest_into_dir(&dir, &source).expect("importa override de embutido");
        assert!(
            result.warnings.iter().any(|w| w.contains("interno")),
            "warnings: {:?}",
            result.warnings
        );
        assert_eq!(result.manifest_count, EMBEDDED_MANIFESTS.len());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&source_dir);
    }

    #[test]
    fn manifest_requires_id_and_display_name() {
        let bad = r#"{"manifestVersion":1,"id":"","displayName":"X","detection":{}}"#;
        assert!(parse_manifest(bad).is_err());
        let bad_version = r#"{"manifestVersion":2,"id":"x","displayName":"X","detection":{}}"#;
        assert!(parse_manifest(bad_version).is_err());
    }

    #[test]
    fn wildcard_matches_case_insensitively() {
        assert!(wildcard_matches("opencode-cli.exe", "opencode-*"));
        assert!(wildcard_matches("Goose.exe", "goose.exe"));
        assert!(!wildcard_matches("Goose.exe", "opencode*"));
    }

    #[test]
    fn version_is_read_from_install_path_component() {
        let p = Path::new(r"%APPDATA%\ai.opencode.desktop\cli\2.5.1-x64\opencode-cli.exe");
        assert_eq!(version_from_path(p).as_deref(), Some("2.5.1"));
        assert_eq!(
            version_from_path(Path::new(r"C:\Program Files\App\app.exe")),
            None
        );
    }

    #[test]
    fn basic_auth_base64_matches_known_value() {
        assert_eq!(base64(b"user:pass"), "dXNlcjpwYXNz");
        assert_eq!(base64(b"opencode:"), "b3BlbmNvZGU6");
    }

    #[test]
    fn expand_vars_replaces_placeholders() {
        std::env::set_var("ZENTRA_TEST_VAR", "abc");
        assert_eq!(expand_vars("{ZENTRA_TEST_VAR}/x"), "abc/x");
        assert_eq!(expand_vars("{ZENTRA_MISSING_VAR}/x"), "/x");
        std::env::remove_var("ZENTRA_TEST_VAR");
    }

    #[test]
    fn status_steps_follow_required_order() {
        let steps = build_status_steps(true, true, true, true);
        assert_eq!(
            steps,
            vec!["Detectado", "Identificado", "Compatível", "Configurado"]
        );
        assert!(build_status_steps(false, true, true, true).is_empty());
    }

    #[test]
    fn opencode_session_list_parses_metadata_from_fixture() {
        let fixture = r#"{
          "data": [
            {
              "id": "ses_abc123",
              "title": "Sessão de exemplo",
              "model": { "id": "nemotron-3.5-super", "providerID": "nvidia", "variant": "free" },
              "time": { "created": 1797567160916, "updated": 1797813327247, "busy": 0, "idle": 1 },
              "content": "texto de mensagem que nao pode ser lido",
              "messages": [{ "role": "user", "text": "conteudo secreto" }],
              "cost": 0.0,
              "tokens": { "input": 1, "output": 1 },
              "permissions": ["read"],
              "location": { "directory": "C:/exemplo" }
            },
            {
              "id": "ses_minimal",
              "time": { "created": 1797000000000 }
            },
            {
              "title": "sem id deve ser ignorada",
              "time": { "created": 1 }
            }
          ],
          "cursor": "abc"
        }"#;
        let parsed = parse_session_list_body(200, fixture).expect("fixture valida");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "ses_abc123");
        assert_eq!(parsed[0].title, "Sessão de exemplo");
        assert_eq!(parsed[0].created_at_ms, Some(1797567160916));
        assert_eq!(parsed[0].updated_at_ms, Some(1797813327247));
        assert_eq!(parsed[0].provider_id.as_deref(), Some("nvidia"));
        assert_eq!(parsed[0].model_id.as_deref(), Some("nemotron-3.5-super"));
        assert_eq!(parsed[1].id, "ses_minimal");
        assert_eq!(parsed[1].title, "");
        assert_eq!(parsed[1].created_at_ms, Some(1797000000000));
        assert_eq!(parsed[1].updated_at_ms, None);
        assert_eq!(parsed[1].provider_id, None);
        assert_eq!(parsed[1].model_id, None);
        let serialized = serde_json::to_string(&parsed).expect("serializa");
        assert!(!serialized.contains("texto de mensagem"));
        assert!(!serialized.contains("conteudo secreto"));
    }

    #[test]
    fn opencode_session_list_handles_http_and_json_errors() {
        let denied = parse_session_list_body(401, "").unwrap_err();
        assert!(denied.contains("401"), "erro inesperado: {denied}");
        assert!(!denied.contains("Basic "));
        let forbidden = parse_session_list_body(403, "").unwrap_err();
        assert!(forbidden.contains("403"));
        let server = parse_session_list_body(500, r#"{"data":[]}"#).unwrap_err();
        assert!(server.contains("500"));
        assert!(parse_session_list_body(200, "nao e json").is_err());
        assert!(parse_session_list_body(200, r#"{"data":null}"#).is_err());
        assert!(parse_session_list_body(200, "{}").is_err());
        assert!(parse_session_list_body(200, r#"{"data":[]}"#)
            .unwrap()
            .is_empty());
        assert_eq!(opencode_session_limit(None), 20);
        assert_eq!(opencode_session_limit(Some(0)), 20);
        assert_eq!(opencode_session_limit(Some(5)), 5);
        assert_eq!(opencode_session_limit(Some(500)), 50);
    }

    #[test]
    fn create_manifest_valid_writes_file_and_appears_in_loaded_inventory() {
        let dir = test_temp_dir("create");
        let input = CreateClientManifestInput {
            name: "Meu Aplicativo".to_string(),
            config_path: Some("%APPDATA%\\MeuApp\\config.json".to_string()),
            server_url: Some("http://127.0.0.1:8765".to_string()),
        };
        let result = create_manifest_in_dir(&dir, &input).expect("cria manifesto valido");
        assert_eq!(result.id, "meu-aplicativo");
        assert_eq!(result.display_name, "Meu Aplicativo");
        assert_eq!(result.file_name, "meu-aplicativo.client.json");
        assert_eq!(result.relative_path, "manifests/meu-aplicativo.client.json");
        assert_eq!(result.manifest_count, EMBEDDED_MANIFESTS.len() + 1);
        let target = dir.join("meu-aplicativo.client.json");
        assert!(target.is_file());
        assert!(!fs::read_to_string(&target).unwrap().starts_with('\u{feff}'));
        let (loaded, warnings) = load_manifests_from_dir(Some(&dir));
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        let created = loaded
            .iter()
            .find(|item| item.manifest.id == "meu-aplicativo")
            .expect("cliente criado aparece no inventario carregado");
        assert_eq!(created.origin, ManifestOrigin::Runtime);
        assert_eq!(
            created.source_path.as_deref(),
            Some("manifests/meu-aplicativo.client.json")
        );
        assert_eq!(created.manifest.display_name, "Meu Aplicativo");
        assert_eq!(
            created.manifest.detection.config_globs,
            vec!["{APPDATA}/MeuApp/config.json".to_string()]
        );
        assert_eq!(created.manifest.detection.ports, vec![8765]);
        assert_eq!(
            config_glob_from_path("%APPDATA%\\MeuApp").as_deref(),
            Ok("{APPDATA}/MeuApp/*.json")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_manifest_rejects_empty_name() {
        let dir = test_temp_dir("create-empty-name");
        for name in ["", "   ", "!!!"] {
            let input = CreateClientManifestInput {
                name: name.to_string(),
                config_path: Some("%APPDATA%\\X\\config.json".to_string()),
                server_url: None,
            };
            let err = create_manifest_in_dir(&dir, &input).expect_err("nome vazio deve falhar");
            assert!(err.contains("nome") || err.contains("id"), "erro: {err}");
        }
        assert!(fs::read_dir(&dir).unwrap().next().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_manifest_requires_config_path_or_server_url() {
        let dir = test_temp_dir("create-no-detection");
        for (config_path, server_url) in [
            (None, None),
            (None, Some("   ".to_string())),
            (Some("   ".to_string()), None),
        ] {
            let input = CreateClientManifestInput {
                name: "Sem Dados".to_string(),
                config_path,
                server_url,
            };
            let err = create_manifest_in_dir(&dir, &input).expect_err("sem deteccao deve falhar");
            assert!(
                err.contains("configuração") && err.contains("URL"),
                "erro: {err}"
            );
        }
        assert!(fs::read_dir(&dir).unwrap().next().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_manifest_rejects_id_colliding_with_embedded_or_runtime() {
        let dir = test_temp_dir("create-collision");
        let embedded = CreateClientManifestInput {
            name: "OpenCode".to_string(),
            config_path: Some("%APPDATA%\\OpenCode\\config.json".to_string()),
            server_url: None,
        };
        let err = create_manifest_in_dir(&dir, &embedded).expect_err("id embutido colide");
        assert!(
            err.contains("interno") && err.contains("opencode"),
            "erro: {err}"
        );
        assert!(fs::read_dir(&dir).unwrap().next().is_none());

        fs::write(
            dir.join("custom-app.client.json"),
            minimal_manifest("custom-app", "Custom App"),
        )
        .unwrap();
        let runtime = CreateClientManifestInput {
            name: "Custom App".to_string(),
            config_path: None,
            server_url: Some("http://localhost:3000".to_string()),
        };
        let err = create_manifest_in_dir(&dir, &runtime).expect_err("id runtime colide");
        assert!(
            err.contains("adicionado por você") && err.contains("custom-app"),
            "erro: {err}"
        );
        assert!(!dir.join("custom-app.client.json.bak").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_manifest_non_local_server_url_produces_no_ports() {
        let dir = test_temp_dir("create-nonlocal");
        let input = CreateClientManifestInput {
            name: "App Remoto".to_string(),
            config_path: Some("%APPDATA%\\AppRemoto\\config.json".to_string()),
            server_url: Some("https://example.com:8443/mcp".to_string()),
        };
        let result = create_manifest_in_dir(&dir, &input).expect("cria manifesto sem porta");
        assert_eq!(result.id, "app-remoto");
        let raw = fs::read_to_string(dir.join("app-remoto.client.json")).unwrap();
        let parsed = parse_manifest(&raw).expect("manifesto valido");
        assert!(
            parsed.detection.ports.is_empty(),
            "ports: {:?}",
            parsed.detection.ports
        );
        assert_eq!(parsed.detection.config_globs.len(), 1);

        let only_remote = CreateClientManifestInput {
            name: "So URL Remota".to_string(),
            config_path: None,
            server_url: Some("http://192.168.0.10:9000".to_string()),
        };
        let err = create_manifest_in_dir(&dir, &only_remote).expect_err("url remota isolada");
        assert!(
            err.contains("127.0.0.1") && err.contains("porta"),
            "erro: {err}"
        );
        assert!(!dir.join("so-url-remota.client.json").exists());
        assert_eq!(extract_local_port("http://example.com:8080"), None);
        assert_eq!(extract_local_port("http://127.0.0.1"), None);
        assert_eq!(extract_local_port("ftp://localhost:2121"), None);
        assert_eq!(extract_local_port("http://localhost:3000/api"), Some(3000));
        assert_eq!(extract_local_port("http://127.0.0.1:8765"), Some(8765));
        let _ = fs::remove_dir_all(&dir);
    }
}
