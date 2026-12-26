//! Diagnostico estruturado, verificacao de saude e exportacao manual de relatorio.
//!
//! O registro fica desativado por padrao. Quando ativado pelo usuario, grava
//! linhas JSON com campos tecnicos. Credenciais, tokens, cabecalhos de
//! autorizacao e conteudo de conversas nunca sao gravados.

use crate::connectivity;
use crate::settings::{
    self, data_dir, exports_dir, format_iso_utc, format_stamp, logs_dir, now_ms, APP_VERSION,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

const LOG_FILE_NAME: &str = "diagnostics.log";
const MAX_LOG_BYTES: u64 = 2_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: String,
    pub timestamp_ms: u64,
    pub level: String,
    pub component: String,
    pub category: String,
    pub operation: String,
    pub trace_id: String,
    pub request_id: Option<String>,
    pub result: String,
    pub duration_ms: Option<u64>,
    pub http_status: Option<u16>,
    pub error_code: Option<String>,
    pub cause: Option<String>,
    pub cause_kind: String,
    pub attempts: Option<u32>,
    pub fallback: Option<String>,
    pub corrective_action: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsView {
    pub enabled: bool,
    pub level: String,
    pub file_path: String,
    pub exists: bool,
    pub file_bytes: u64,
    pub total_entries: u32,
    pub malformed_lines: u32,
    pub entries: Vec<LogEntry>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheck {
    pub id: String,
    pub group: String,
    pub label: String,
    pub status: String,
    pub fact: String,
    pub hypothesis: Option<String>,
    pub cause_kind: String,
    pub repair_id: Option<String>,
    pub repair_label: Option<String>,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthSummary {
    pub total: u32,
    pub ok: u32,
    pub warn: u32,
    pub error: u32,
    pub info: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub checked_at: String,
    pub checked_at_ms: u64,
    pub duration_ms: u64,
    pub checks: Vec<HealthCheck>,
    pub summary: HealthSummary,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairResult {
    pub issue_id: String,
    pub applied: bool,
    pub message: String,
    pub safety_file: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub generated_at: String,
}

// ---------------------------------------------------------------------------
// Registro estruturado
// ---------------------------------------------------------------------------

fn level_rank(level: &str) -> u8 {
    match level {
        "debug" => 0,
        "info" => 1,
        "warn" => 2,
        "error" => 3,
        _ => 1,
    }
}

fn level_allowed(configured: &str, entry: &str) -> bool {
    level_rank(entry) >= level_rank(configured)
}

fn log_path(root: &Path) -> PathBuf {
    logs_dir(root).join(LOG_FILE_NAME)
}

fn append_log(root: &Path, entry: &LogEntry) -> Result<(), String> {
    let dir = logs_dir(root);
    fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar a pasta de logs: {e}"))?;
    let path = dir.join(LOG_FILE_NAME);
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::rename(&path, dir.join("diagnostics.1.log"));
        }
    }
    let line = serde_json::to_string(entry).map_err(|e| e.to_string())? + "\n";
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Falha ao abrir o arquivo de log: {e}"))?;
    file.write_all(line.as_bytes())
        .map_err(|e| format!("Falha ao gravar o log: {e}"))?;
    Ok(())
}

/// Ponto de entrada simples para registrar um evento tecnico.
pub fn record(
    root: &Path,
    level: &str,
    component: &str,
    category: &str,
    operation: &str,
    result: &str,
    detail: &str,
) {
    record_entry(
        root,
        LogEntry {
            level: level.to_string(),
            component: component.to_string(),
            category: category.to_string(),
            operation: operation.to_string(),
            result: result.to_string(),
            detail: detail.to_string(),
            ..LogEntry::default()
        },
    );
}

/// Registra uma entrada completa. Campos ausentes recebem valores factuais padrao.
pub fn record_entry(root: &Path, mut entry: LogEntry) {
    let (general, _) = settings::load_general_at(root);
    if !general.diagnostics_enabled {
        return;
    }
    if !level_allowed(&general.diagnostics_level, &entry.level) {
        return;
    }
    let ms = now_ms();
    if entry.timestamp.is_empty() {
        entry.timestamp = format_iso_utc(ms);
    }
    if entry.timestamp_ms == 0 {
        entry.timestamp_ms = ms;
    }
    if entry.trace_id.is_empty() {
        entry.trace_id = format!("tr-{:x}-{}", ms, std::process::id());
    }
    if entry.cause_kind.is_empty() {
        entry.cause_kind = if entry.cause.is_some() {
            "hipotese".to_string()
        } else {
            "fato".to_string()
        };
    }
    if entry.detail.chars().count() > 600 {
        entry.detail = entry.detail.chars().take(600).collect();
    }
    let _ = append_log(root, &entry);
}

pub fn read_logs_at(root: &Path, limit: u32) -> LogsView {
    let (general, _) = settings::load_general_at(root);
    let path = log_path(root);
    let exists = path.is_file();
    let file_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let mut entries = Vec::new();
    let mut malformed = 0u32;
    if let Ok(raw) = fs::read_to_string(&path) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<LogEntry>(trimmed) {
                Ok(entry) => entries.push(entry),
                Err(_) => malformed += 1,
            }
        }
    }
    let total = entries.len() as u32;
    entries.reverse();
    let take = limit.clamp(1, 1000) as usize;
    entries.truncate(take);
    LogsView {
        enabled: general.diagnostics_enabled,
        level: general.diagnostics_level.clone(),
        file_path: path.display().to_string(),
        exists,
        file_bytes,
        total_entries: total,
        malformed_lines: malformed,
        entries,
    }
}

pub fn clear_logs_at(root: &Path) -> Result<LogsView, String> {
    let path = log_path(root);
    if path.exists() {
        fs::write(&path, b"").map_err(|e| format!("Falha ao limpar o arquivo de log: {e}"))?;
    }
    record(
        root,
        "info",
        "diagnostics",
        "diagnostics",
        "clear-events",
        "success",
        "Eventos da sessão de diagnóstico foram limpos pelo usuário.",
    );
    Ok(read_logs_at(root, 200))
}

// ---------------------------------------------------------------------------
// Comandos do sistema (tasklist / netstat)
// ---------------------------------------------------------------------------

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

fn run_capture(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hidden(&mut cmd);
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn list_processes() -> Vec<(String, u32)> {
    #[cfg(not(windows))]
    {
        Vec::new()
    }
    #[cfg(windows)]
    {
        let Some(raw) = run_capture("tasklist", &["/FO", "CSV", "/NH"]) else {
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
            if let Ok(pid) = fields[1].parse::<u32>() {
                out.push((fields[0].to_string(), pid));
            }
        }
        out
    }
}

fn process_name_for_pid(pid: u32) -> Option<String> {
    list_processes()
        .into_iter()
        .find(|(_, p)| *p == pid)
        .map(|(name, _)| name)
}

fn port_8765_listener() -> Option<u32> {
    #[cfg(not(windows))]
    {
        None
    }
    #[cfg(windows)]
    {
        let raw = run_capture("netstat", &["-ano", "-p", "TCP"])?;
        for line in raw.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 5 || !cols[0].eq_ignore_ascii_case("TCP") {
                continue;
            }
            if !cols[3].eq_ignore_ascii_case("LISTENING") {
                continue;
            }
            if cols[1].rsplit(':').next() == Some("8765") {
                if let Ok(pid) = cols[4].parse::<u32>() {
                    return Some(pid);
                }
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Verificacao de saude
// ---------------------------------------------------------------------------

fn base_check(id: &str, group: &str, label: &str, status: &str, fact: String) -> HealthCheck {
    HealthCheck {
        id: id.to_string(),
        group: group.to_string(),
        label: label.to_string(),
        status: status.to_string(),
        fact,
        hypothesis: None,
        cause_kind: "fato".to_string(),
        repair_id: None,
        repair_label: None,
        duration_ms: 0,
    }
}

fn timed<F: FnOnce() -> HealthCheck>(build: F) -> HealthCheck {
    let start = Instant::now();
    let mut check = build();
    check.duration_ms = start.elapsed().as_millis() as u64;
    check
}

fn human_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn check_storage(root: &Path, general: &settings::GeneralSettings) -> HealthCheck {
    let info = settings::storage_info_at(root, general);
    match info.access_state.as_str() {
        "writable" => base_check(
            "storage-dir",
            "environment",
            "Pasta de dados",
            "ok",
            format!(
                "Pasta existente e gravável (teste real de escrita). Tamanho atual: {}.",
                human_bytes(info.total_bytes)
            ),
        ),
        "missing" => {
            let mut c = base_check(
                "storage-dir",
                "environment",
                "Pasta de dados",
                "error",
                "A pasta de dados ainda não existe. As configurações usam valores padrão e nada foi gravado.".to_string(),
            );
            c.repair_id = Some("create-data-dir".to_string());
            c.repair_label = Some("Criar pasta de dados".to_string());
            c
        }
        _ => base_check(
            "storage-dir",
            "environment",
            "Pasta de dados",
            "error",
            format!(
                "A pasta de dados existe, mas não aceita escrita: {}",
                info.access_detail
            ),
        ),
    }
}

fn check_settings_file(root: &Path) -> HealthCheck {
    let path = settings::settings_file(root);
    if !path.is_file() {
        return base_check(
            "settings-file",
            "configuration",
            "Arquivo de preferências",
            "info",
            "settings.json ainda não existe; os valores padrão estão em uso.".to_string(),
        );
    }
    let (_, warnings) = settings::load_general_at(root);
    if warnings.is_empty() {
        base_check(
            "settings-file",
            "configuration",
            "Arquivo de preferências",
            "ok",
            "settings.json lido e validado com sucesso.".to_string(),
        )
    } else {
        let mut c = base_check(
            "settings-file",
            "configuration",
            "Arquivo de preferências",
            "error",
            format!(
                "{} Valores padrão aplicados em memória.",
                warnings.join(" ")
            ),
        );
        c.repair_id = Some("reset-settings".to_string());
        c.repair_label = Some("Salvar cópia do arquivo inválido e restaurar padrões".to_string());
        c
    }
}

fn check_appearance_file(root: &Path) -> HealthCheck {
    let path = settings::appearance_file(root);
    if !path.is_file() {
        return base_check(
            "appearance-file",
            "configuration",
            "Perfil visual",
            "info",
            "appearance.json ainda não existe; o perfil padrão (escuro) está em uso.".to_string(),
        );
    }
    let (_, warnings) = settings::load_appearance_at(root);
    if warnings.is_empty() {
        base_check(
            "appearance-file",
            "configuration",
            "Perfil visual",
            "ok",
            "appearance.json lido e validado com sucesso.".to_string(),
        )
    } else {
        let mut c = base_check(
            "appearance-file",
            "configuration",
            "Perfil visual",
            "error",
            format!("{} Perfil padrão aplicado em memória.", warnings.join(" ")),
        );
        c.repair_id = Some("reset-appearance".to_string());
        c.repair_label =
            Some("Salvar cópia do arquivo inválido e restaurar perfil padrão".to_string());
        c
    }
}

fn check_manifests() -> HealthCheck {
    let (manifests, warnings) = connectivity::load_manifests();
    if warnings.is_empty() {
        base_check(
            "manifests",
            "connectivity",
            "Aplicativos adicionados",
            "ok",
            format!("{} aplicativo(s) carregado(s) sem avisos.", manifests.len()),
        )
    } else {
        base_check(
            "manifests",
            "connectivity",
            "Aplicativos adicionados",
            "warn",
            format!(
                "{} aplicativo(s) carregado(s), {} com problema: {}",
                manifests.len(),
                warnings.len(),
                warnings.join(" ")
            ),
        )
    }
}

fn check_logs(root: &Path, general: &settings::GeneralSettings) -> HealthCheck {
    if !general.diagnostics_enabled {
        return base_check(
            "diagnostics-log",
            "diagnostics",
            "Registro de diagnóstico",
            "info",
            "Desativado por padrão. Nenhum evento está sendo gravado em disco.".to_string(),
        );
    }
    let dir = logs_dir(root);
    if !dir.is_dir() {
        let mut c = base_check(
            "diagnostics-log",
            "diagnostics",
            "Registro de diagnóstico",
            "warn",
            "O registro está ativado, mas a pasta de logs ainda não existe.".to_string(),
        );
        c.repair_id = Some("create-logs-dir".to_string());
        c.repair_label = Some("Criar pasta de logs".to_string());
        return c;
    }
    let bytes = fs::metadata(log_path(root)).map(|m| m.len()).unwrap_or(0);
    base_check(
        "diagnostics-log",
        "diagnostics",
        "Registro de diagnóstico",
        "ok",
        format!(
            "Ativado no nível “{}”. Arquivo atual: {}.",
            general.diagnostics_level,
            human_bytes(bytes)
        ),
    )
}

fn check_port() -> HealthCheck {
    match port_8765_listener() {
        None => base_check(
            "port-8765",
            "environment",
            "Porta local 8765",
            "ok",
            "Nenhum processo escutando na porta TCP 8765 neste momento.".to_string(),
        ),
        Some(pid) => {
            let name = process_name_for_pid(pid)
                .unwrap_or_else(|| "processo não identificado".to_string());
            let mut c = base_check(
                "port-8765",
                "environment",
                "Porta local 8765",
                "info",
                format!("Porta TCP 8765 em escuta pelo PID {pid} ({name})."),
            );
            c.hypothesis = Some(
                "Pode ser o roteador da versão anterior ou outro serviço local. O ZENTRA 2.0 não usa esta porta nesta versão; confirme o processo antes de qualquer ação."
                    .to_string(),
            );
            c.cause_kind = "fato + hipotese".to_string();
            c
        }
    }
}

fn check_processes() -> HealthCheck {
    let procs: Vec<(String, u32)> = list_processes()
        .into_iter()
        .filter(|(name, _)| name.to_lowercase().contains("zentra"))
        .collect();
    let current_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .unwrap_or_else(|| "zentra-control-center.exe".to_string());
    let own_count = procs
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(&current_name))
        .count();
    let list = procs
        .iter()
        .map(|(name, pid)| format!("{name} (PID {pid})"))
        .collect::<Vec<_>>()
        .join(", ");

    if own_count > 1 {
        let mut c = base_check(
            "zentra-processes",
            "environment",
            "Processos ZENTRA",
            "warn",
            format!("{own_count} instâncias do ZENTRA Control Center em execução: {list}."),
        );
        c.hypothesis = Some(
            "Pode haver uma janela antiga aberta ou uma instância duplicada. Feche as instâncias extras manualmente antes de atualizar o aplicativo."
                .to_string(),
        );
        c.cause_kind = "fato + hipotese".to_string();
        c
    } else if procs
        .iter()
        .any(|(name, _)| !name.eq_ignore_ascii_case(&current_name))
    {
        let mut c = base_check(
            "zentra-processes",
            "environment",
            "Processos ZENTRA",
            "info",
            format!("Processos ZENTRA em execução: {list}."),
        );
        c.hypothesis = Some(
            "Outros processos ZENTRA podem pertencer à versão anterior ou a outro componente. Eles não foram alterados.".to_string(),
        );
        c.cause_kind = "fato + hipotese".to_string();
        c
    } else if procs.is_empty() {
        base_check(
            "zentra-processes",
            "environment",
            "Processos ZENTRA",
            "info",
            "A lista de processos não pôde ser lida neste ambiente.".to_string(),
        )
    } else {
        base_check(
            "zentra-processes",
            "environment",
            "Processos ZENTRA",
            "ok",
            format!("Apenas esta instância do ZENTRA Control Center em execução: {list}."),
        )
    }
}

fn check_clients(inventory: &connectivity::ClientInventory) -> HealthCheck {
    let detected: Vec<String> = inventory
        .clients
        .iter()
        .filter(|c| c.detected)
        .map(|c| match &c.version {
            Some(v) => format!("{} {v}", c.manifest.display_name),
            None => c.manifest.display_name.clone(),
        })
        .collect();
    let fact = if detected.is_empty() {
        format!(
            "{} aplicativo(s) carregado(s); nenhum aplicativo compatível detectado.",
            inventory.clients.len()
        )
    } else {
        format!(
            "{} aplicativo(s) carregado(s); {} aplicativo(s) detectado(s): {}.",
            inventory.clients.len(),
            detected.len(),
            detected.join(", ")
        )
    };
    if inventory.warnings.is_empty() {
        base_check(
            "connected-clients",
            "connectivity",
            "Aplicativos conectados",
            "ok",
            fact,
        )
    } else {
        base_check(
            "connected-clients",
            "connectivity",
            "Aplicativos conectados",
            "warn",
            format!("{fact} Avisos: {}", inventory.warnings.join(" ")),
        )
    }
}

fn check_opencode(inventory: &connectivity::ClientInventory) -> HealthCheck {
    let Some(client) = inventory
        .clients
        .iter()
        .find(|c| c.manifest.id == "opencode")
    else {
        return base_check(
            "opencode-auth",
            "connectivity",
            "Autenticação do aplicativo",
            "info",
            "Nenhum aplicativo compatível carregado.".to_string(),
        );
    };
    if !client.detected {
        return base_check(
            "opencode-auth",
            "connectivity",
            "Autenticação do aplicativo",
            "info",
            "O aplicativo não foi detectado neste computador; nada a verificar.".to_string(),
        );
    }
    let verification = connectivity::verify_connection("opencode");
    if verification.verified {
        base_check(
            "opencode-auth",
            "connectivity",
            "Autenticação do aplicativo",
            "ok",
            format!("{} Método: {}.", verification.detail, verification.method),
        )
    } else if !verification.supported {
        base_check(
            "opencode-auth",
            "connectivity",
            "Autenticação do aplicativo",
            "info",
            verification.detail,
        )
    } else {
        let mut c = base_check(
            "opencode-auth",
            "connectivity",
            "Autenticação do aplicativo",
            "warn",
            verification.detail,
        );
        c.hypothesis = Some(
            "O aplicativo pode estar fechado, sem serviço local ativo ou com a senha de service.json diferente da esperada."
                .to_string(),
        );
        c.cause_kind = "fato + hipotese".to_string();
        c
    }
}

pub fn run_health_check_at(root: &Path) -> HealthReport {
    let start = Instant::now();
    let (general, _) = settings::load_general_at(root);
    let mut checks = Vec::new();
    checks.push(timed(|| check_storage(root, &general)));
    checks.push(timed(|| check_settings_file(root)));
    checks.push(timed(|| check_appearance_file(root)));
    checks.push(timed(check_manifests));
    checks.push(timed(|| check_logs(root, &general)));
    checks.push(timed(check_port));
    checks.push(timed(check_processes));
    let inventory = connectivity::scan_inventory();
    checks.push(timed(|| check_clients(&inventory)));
    checks.push(timed(|| check_opencode(&inventory)));

    let mut summary = HealthSummary {
        total: checks.len() as u32,
        ok: 0,
        warn: 0,
        error: 0,
        info: 0,
    };
    for c in &checks {
        match c.status.as_str() {
            "ok" => summary.ok += 1,
            "warn" => summary.warn += 1,
            "error" => summary.error += 1,
            _ => summary.info += 1,
        }
    }
    let ms = now_ms();
    HealthReport {
        checked_at: format_iso_utc(ms),
        checked_at_ms: ms,
        duration_ms: start.elapsed().as_millis() as u64,
        checks,
        summary,
    }
}

// ---------------------------------------------------------------------------
// Reparacao de causas identificadas
// ---------------------------------------------------------------------------

fn preserve_invalid_file(path: &Path, prefix: &str, stamp: &str) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let name = format!("{prefix}.invalid-{stamp}.json");
    let dest = path.parent().unwrap_or_else(|| Path::new(".")).join(&name);
    fs::rename(path, &dest).ok().map(|_| name)
}

pub fn repair_issue_at(root: &Path, issue_id: &str) -> Result<RepairResult, String> {
    match issue_id {
        "create-data-dir" => {
            fs::create_dir_all(root)
                .map_err(|e| format!("Falha ao criar a pasta de dados: {e}"))?;
            record(
                root,
                "info",
                "diagnostics",
                "repair",
                "create-data-dir",
                "success",
                "Pasta de dados criada pelo usuário.",
            );
            Ok(RepairResult {
                issue_id: issue_id.to_string(),
                applied: true,
                message: format!("Pasta de dados criada em {}.", root.display()),
                safety_file: None,
            })
        }
        "reset-settings" => {
            let stamp = format_stamp(now_ms());
            let safety = preserve_invalid_file(&settings::settings_file(root), "settings", &stamp);
            settings::save_general_at(root, &settings::GeneralSettings::default())?;
            record(
                root,
                "warn",
                "diagnostics",
                "repair",
                "reset-settings",
                "success",
                "Arquivo de preferências inválido preservado e padrões restaurados.",
            );
            Ok(RepairResult {
                issue_id: issue_id.to_string(),
                applied: true,
                message: match &safety {
                    Some(name) => format!("Preferências restauradas ao padrão. O arquivo inválido foi preservado como {name}."),
                    None => "Preferências restauradas ao padrão.".to_string(),
                },
                safety_file: safety,
            })
        }
        "reset-appearance" => {
            let stamp = format_stamp(now_ms());
            let safety =
                preserve_invalid_file(&settings::appearance_file(root), "appearance", &stamp);
            settings::save_appearance_at(root, &settings::AppearanceSettings::default())?;
            record(
                root,
                "warn",
                "diagnostics",
                "repair",
                "reset-appearance",
                "success",
                "Perfil visual inválido preservado e padrão restaurado.",
            );
            Ok(RepairResult {
                issue_id: issue_id.to_string(),
                applied: true,
                message: match &safety {
                    Some(name) => format!("Perfil visual restaurado ao padrão. O arquivo inválido foi preservado como {name}."),
                    None => "Perfil visual restaurado ao padrão.".to_string(),
                },
                safety_file: safety,
            })
        }
        "create-logs-dir" => {
            fs::create_dir_all(logs_dir(root))
                .map_err(|e| format!("Falha ao criar a pasta de logs: {e}"))?;
            record(
                root,
                "info",
                "diagnostics",
                "repair",
                "create-logs-dir",
                "success",
                "Pasta de logs criada pelo usuário.",
            );
            Ok(RepairResult {
                issue_id: issue_id.to_string(),
                applied: true,
                message: "Pasta de logs criada.".to_string(),
                safety_file: None,
            })
        }
        other => Err(format!(
            "Nenhum reparo automático foi identificado para “{other}”. Nenhum dado foi alterado."
        )),
    }
}

// ---------------------------------------------------------------------------
// Exportacao manual de relatorio
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportSettings {
    language: String,
    show_tooltips: bool,
    close_behavior: String,
    diagnostics_enabled: bool,
    diagnostics_level: String,
    theme: String,
    accent_color: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportReport {
    format: &'static str,
    format_version: u32,
    generated_at: String,
    app_version: &'static str,
    platform: &'static str,
    transmission: &'static str,
    note: &'static str,
    data_root: String,
    settings: ExportSettings,
    health: HealthReport,
    logs: LogsView,
}

pub fn export_diagnostics_at(root: &Path) -> Result<ExportResult, String> {
    let general = settings::load_general_at(root).0;
    let appearance = settings::load_appearance_at(root).0;
    let health = run_health_check_at(root);
    let logs = read_logs_at(root, 200);
    let ms = now_ms();
    let generated_at = format_iso_utc(ms);
    let report = ExportReport {
        format: "zentra-diagnostics-report",
        format_version: 1,
        generated_at: generated_at.clone(),
        app_version: APP_VERSION,
        platform: if cfg!(windows) { "windows" } else { "other" },
        transmission: "manual",
        note: "Relatório gerado localmente. Nenhum dado foi transmitido. O envio é decisão do usuário. Credenciais não são incluídas.",
        data_root: root.display().to_string(),
        settings: ExportSettings {
            language: general.language,
            show_tooltips: general.show_tooltips,
            close_behavior: general.close_behavior,
            diagnostics_enabled: general.diagnostics_enabled,
            diagnostics_level: general.diagnostics_level,
            theme: appearance.theme,
            accent_color: appearance.accent_color,
        },
        health,
        logs,
    };
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("Falha ao serializar o relatório: {e}"))?;
    fs::create_dir_all(exports_dir(root))
        .map_err(|e| format!("Falha ao criar a pasta de exportação: {e}"))?;
    let dir = exports_dir(root);
    let stamp = format_stamp(ms);
    let mut path = dir.join(format!("zentra-diagnostics-{stamp}.json"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("zentra-diagnostics-{stamp}-{n}.json"));
        n += 1;
    }
    settings::atomic_write(&path, json.as_bytes())?;
    let size_bytes = fs::metadata(&path)
        .map(|m| m.len())
        .unwrap_or(json.len() as u64);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    record(
        root,
        "info",
        "diagnostics",
        "diagnostics",
        "export-report",
        "success",
        &format!("Relatório de diagnóstico exportado localmente: {file_name} ({size_bytes} bytes). Nenhum envio automático."),
    );
    Ok(ExportResult {
        file_name,
        path: path.display().to_string(),
        size_bytes,
        generated_at,
    })
}

// ---------------------------------------------------------------------------
// Comandos Tauri
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn diagnostics_read(limit: Option<u32>) -> LogsView {
    read_logs_at(&data_dir(), limit.unwrap_or(200))
}

#[tauri::command]
pub fn diagnostics_clear() -> Result<LogsView, String> {
    clear_logs_at(&data_dir())
}

#[tauri::command]
pub async fn diagnostics_health() -> HealthReport {
    let root = data_dir();
    match tauri::async_runtime::spawn_blocking(move || run_health_check_at(&root)).await {
        Ok(report) => report,
        Err(_) => HealthReport {
            checked_at: format_iso_utc(now_ms()),
            checked_at_ms: now_ms(),
            duration_ms: 0,
            checks: vec![base_check(
                "internal",
                "environment",
                "Verificação de saúde",
                "error",
                "Falha interna ao executar a verificação de saúde.".to_string(),
            )],
            summary: HealthSummary {
                total: 1,
                ok: 0,
                warn: 0,
                error: 1,
                info: 0,
            },
        },
    }
}

#[tauri::command]
pub async fn diagnostics_repair(issue_id: String) -> Result<RepairResult, String> {
    let root = data_dir();
    tauri::async_runtime::spawn_blocking(move || repair_issue_at(&root, &issue_id))
        .await
        .map_err(|e| format!("Falha interna ao reparar o problema: {e}"))?
}

#[tauri::command]
pub async fn diagnostics_export() -> Result<ExportResult, String> {
    let root = data_dir();
    tauri::async_runtime::spawn_blocking(move || export_diagnostics_at(&root))
        .await
        .map_err(|e| format!("Falha interna ao exportar o relatório: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn test_root(name: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "zentra-diag-test-{}-{}-{}-{}",
            name,
            std::process::id(),
            now_ms(),
            n
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn enable_logging(root: &Path, level: &str) {
        let mut general = settings::GeneralSettings::default();
        general.diagnostics_enabled = true;
        general.diagnostics_level = level.to_string();
        settings::save_general_at(root, &general).unwrap();
    }

    #[test]
    fn logging_is_off_by_default() {
        let root = test_root("off");
        record(
            &root,
            "info",
            "test",
            "test",
            "op",
            "success",
            "nao deve gravar",
        );
        assert!(!log_path(&root).exists());
        let view = read_logs_at(&root, 50);
        assert!(!view.enabled);
        assert!(view.entries.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn logging_records_structured_entries_and_respects_level() {
        let root = test_root("on");
        enable_logging(&root, "warn");
        record(
            &root,
            "info",
            "backup",
            "backup",
            "create-backup",
            "success",
            "info filtrada",
        );
        record(
            &root,
            "warn",
            "backup",
            "backup",
            "restore-backup",
            "failure",
            "falha simulada",
        );
        record_entry(
            &root,
            LogEntry {
                level: "error".to_string(),
                component: "backup".to_string(),
                category: "backup".to_string(),
                operation: "restore-backup".to_string(),
                result: "failure".to_string(),
                error_code: Some("Z-BKP-01".to_string()),
                http_status: None,
                cause: Some("Integridade divergente".to_string()),
                attempts: Some(1),
                corrective_action: Some("Revalidar o arquivo".to_string()),
                detail: "teste estruturado".to_string(),
                ..LogEntry::default()
            },
        );
        let view = read_logs_at(&root, 50);
        assert!(view.enabled);
        assert_eq!(view.entries.len(), 2);
        let newest = &view.entries[0];
        assert_eq!(newest.error_code.as_deref(), Some("Z-BKP-01"));
        assert_eq!(newest.cause.as_deref(), Some("Integridade divergente"));
        assert!(!newest.trace_id.is_empty());
        assert_eq!(newest.cause_kind, "hipotese");

        // No nivel “warn”, o evento informativo da limpeza nao e gravado.
        let cleared_at_warn = clear_logs_at(&root).unwrap();
        assert!(cleared_at_warn.entries.is_empty());
        enable_logging(&root, "info");
        let cleared = clear_logs_at(&root).unwrap();
        // Com o nivel “info”, a limpeza registra um unico evento novo.
        assert_eq!(cleared.entries.len(), 1);
        assert_eq!(cleared.entries[0].operation, "clear-events");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn repair_resets_invalid_settings_and_preserves_the_file() {
        let root = test_root("repair");
        fs::write(settings::settings_file(&root), b"{ invalido").unwrap();
        let check = check_settings_file(&root);
        assert_eq!(check.status, "error");
        assert_eq!(check.repair_id.as_deref(), Some("reset-settings"));
        let result = repair_issue_at(&root, "reset-settings").unwrap();
        assert!(result.applied);
        assert!(result.safety_file.is_some());
        let (general, warnings) = settings::load_general_at(&root);
        assert_eq!(general, settings::GeneralSettings::default());
        assert!(warnings.is_empty());
        assert!(repair_issue_at(&root, "desconhecido").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn repair_creates_missing_data_dir() {
        let base = test_root("repair-data-dir");
        let root = base.join("dados-novos");
        assert!(!root.is_dir());
        let check = check_storage(&root, &settings::GeneralSettings::default());
        assert_eq!(check.status, "error");
        assert_eq!(check.repair_id.as_deref(), Some("create-data-dir"));
        let result = repair_issue_at(&root, "create-data-dir").unwrap();
        assert!(result.applied);
        assert!(result.safety_file.is_none());
        assert!(root.is_dir());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn repair_recreates_missing_appearance_with_defaults() {
        let root = test_root("repair-appearance");
        fs::write(settings::appearance_file(&root), br#"{ invalido"#).unwrap();
        let check = check_appearance_file(&root);
        assert_eq!(check.status, "error");
        assert_eq!(check.repair_id.as_deref(), Some("reset-appearance"));
        let result = repair_issue_at(&root, "reset-appearance").unwrap();
        assert!(result.applied);
        assert!(result.safety_file.is_some());
        let (appearance, warnings) = settings::load_appearance_at(&root);
        assert_eq!(appearance, settings::AppearanceSettings::default());
        assert!(warnings.is_empty());

        // Arquivo apagado tambem e recriado com os padroes.
        fs::remove_file(settings::appearance_file(&root)).unwrap();
        assert!(!settings::appearance_file(&root).is_file());
        let recreated = repair_issue_at(&root, "reset-appearance").unwrap();
        assert!(recreated.applied);
        assert!(settings::appearance_file(&root).is_file());
        let (defaults, no_warnings) = settings::load_appearance_at(&root);
        assert_eq!(defaults, settings::AppearanceSettings::default());
        assert!(no_warnings.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn repair_creates_missing_logs_dir() {
        let root = test_root("repair-logs-dir");
        let logs = logs_dir(&root);
        let mut general = settings::GeneralSettings::default();
        general.diagnostics_enabled = true;
        settings::save_general_at(&root, &general).unwrap();
        let _ = fs::remove_dir_all(&logs);
        assert!(!logs.is_dir());
        let check = check_logs(&root, &general);
        assert_eq!(check.status, "warn");
        assert_eq!(check.repair_id.as_deref(), Some("create-logs-dir"));
        let result = repair_issue_at(&root, "create-logs-dir").unwrap();
        assert!(result.applied);
        assert!(logs.is_dir());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn export_writes_local_report_without_network() {
        let root = test_root("export");
        enable_logging(&root, "info");
        record(
            &root,
            "info",
            "test",
            "test",
            "op",
            "success",
            "evento de teste",
        );
        let exported = export_diagnostics_at(&root).unwrap();
        assert!(exported.file_name.starts_with("zentra-diagnostics-"));
        let path = PathBuf::from(&exported.path);
        assert!(path.is_file());
        assert_eq!(path.parent().unwrap(), exports_dir(&root));
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"transmission\": \"manual\""));
        assert!(raw.contains("zentra-diagnostics-report"));
        assert!(!raw.contains("password"));
        let _ = fs::remove_dir_all(&root);
    }
}
