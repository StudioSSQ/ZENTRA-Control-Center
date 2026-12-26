//! Configuracoes gerais, perfil visual, localizacao dos dados e inicio com o Windows.
//!
//! Os dados de execucao ficam em `%APPDATA%\zentra-control-center`
//! (ou em `ZENTRA_DATA_DIR`, usado em testes e sondas). Nada e gravado sem acao
//! explicita do usuario, com excecao do arquivo de configuracao ao salvar.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_VERSION: &str = "2.1.0.0";
/// Versao interna dos termos de utilizacao. Mudar este valor forca novo aceite.
pub const TERMS_VERSION: &str = "2.1-2026-12-24";
pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

/// Extrai a base numerica da versao publica (4 componentes antes do primeiro "-").
/// Ex.: "2.1.0.0-teste.1" -> "2.1.0.0"; "2.1.0.0" -> "2.1.0.0".
pub fn app_version_base(version: &str) -> String {
    version
        .split('-')
        .next()
        .unwrap_or(version)
        .trim()
        .to_string()
}
const DATA_LOCATION_FILE: &str = "data-location.txt";
const STARTUP_VALUE_NAME: &str = "ZENTRA Control Center";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

// ---------------------------------------------------------------------------
// Tempo (UTC, sem dependencias externas)
// ---------------------------------------------------------------------------

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn utc_parts(ms: u64) -> (i64, u32, u32, u64, u64, u64) {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// Data e hora em ISO 8601 UTC, por exemplo `2026-12-19T18:05:00Z`.
pub fn format_iso_utc(ms: u64) -> String {
    let (y, m, d, hh, mm, ss) = utc_parts(ms);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Carimbo para nomes de arquivo, por exemplo `20261219-180500`.
pub fn format_stamp(ms: u64) -> String {
    let (y, m, d, hh, mm, ss) = utc_parts(ms);
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

// ---------------------------------------------------------------------------
// Modelos
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettings {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_true")]
    pub show_tooltips: bool,
    #[serde(default = "default_close_behavior")]
    pub close_behavior: String,
    #[serde(default)]
    pub diagnostics_enabled: bool,
    #[serde(default = "default_diag_level")]
    pub diagnostics_level: String,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub terms_accepted_version: String,
    #[serde(default)]
    pub last_seen_version: String,
    /// Marca persistente de que o backup da migracao 1.x -> 2.0 foi concluido e conferido.
    #[serde(default)]
    pub migration_backup_completed: bool,
    #[serde(default)]
    pub whats_new_disabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent_color: String,
}

fn default_schema() -> u32 {
    SETTINGS_SCHEMA_VERSION
}
fn default_language() -> String {
    "pt-BR".to_string()
}
fn default_true() -> bool {
    true
}
fn default_close_behavior() -> String {
    "exit".to_string()
}
fn default_diag_level() -> String {
    "info".to_string()
}
fn default_theme() -> String {
    "dark".to_string()
}
fn default_accent() -> String {
    "#8b5cf6".to_string()
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            language: default_language(),
            show_tooltips: true,
            close_behavior: default_close_behavior(),
            diagnostics_enabled: false,
            diagnostics_level: default_diag_level(),
            onboarding_completed: false,
            terms_accepted_version: String::new(),
            last_seen_version: String::new(),
            migration_backup_completed: false,
            whats_new_disabled: false,
        }
    }
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            theme: default_theme(),
            accent_color: default_accent(),
        }
    }
}

impl GeneralSettings {
    /// Valida e normaliza os campos. Retorna mensagem clara quando algum valor e invalido.
    pub fn validate(&self) -> Result<GeneralSettings, String> {
        let mut out = self.clone();
        out.schema_version = SETTINGS_SCHEMA_VERSION;
        if !matches!(out.language.as_str(), "pt-BR" | "en") {
            return Err(format!("Idioma não suportado: {}", out.language));
        }
        if out.close_behavior != "exit" {
            return Err(
                "Manter o Core em segundo plano ainda não está disponível: o Core não possui processo próprio nesta versão."
                    .to_string(),
            );
        }
        if !matches!(
            out.diagnostics_level.as_str(),
            "error" | "warn" | "info" | "debug"
        ) {
            return Err(format!(
                "Nível de diagnóstico inválido: {}",
                out.diagnostics_level
            ));
        }
        Ok(out)
    }
}

impl AppearanceSettings {
    pub fn validate(&self) -> Result<AppearanceSettings, String> {
        let mut out = self.clone();
        out.schema_version = SETTINGS_SCHEMA_VERSION;
        if !matches!(out.theme.as_str(), "dark" | "light" | "system" | "custom") {
            return Err(format!("Tema inválido: {}", out.theme));
        }
        let hex = out.accent_color.as_bytes();
        let valid_hex =
            hex.len() == 7 && hex[0] == b'#' && hex[1..].iter().all(|c| c.is_ascii_hexdigit());
        if !valid_hex {
            return Err("A cor de destaque deve estar no formato #RRGGBB.".to_string());
        }
        Ok(out)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupStatus {
    pub supported: bool,
    pub ui_registered: bool,
    pub entry_name: String,
    pub command: String,
    pub core_startup_supported: bool,
    pub desktop_shortcut_supported: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageEntry {
    pub key: String,
    pub relative_path: String,
    pub exists: bool,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub root: String,
    pub exists: bool,
    pub access_state: String,
    pub access_detail: String,
    pub total_bytes: u64,
    pub entries: Vec<StorageEntry>,
    pub log_file_bytes: u64,
    pub log_enabled: bool,
    pub backup_count: u32,
    pub backups_dir: String,
    pub logs_dir: String,
    pub exports_dir: String,
    pub manifests_dir: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsBundle {
    pub app_version: String,
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub startup: StartupStatus,
    pub storage: StorageInfo,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegalDocument {
    pub id: String,
    pub title: String,
    pub updated_at: String,
    pub content: String,
}

// ---------------------------------------------------------------------------
// Caminhos
// ---------------------------------------------------------------------------

/// Pasta-base onde fica o ponteiro de localizacao dos dados. Por padrao e a
/// propria pasta de dados (`%APPDATA%\zentra-control-center`), mas pode ser
/// redirecionada em testes por `ZENTRA_APP_CONFIG_DIR`.
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ZENTRA_APP_CONFIG_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join("zentra-control-center");
        }
    }
    PathBuf::from("zentra-control-center-data")
}

pub fn data_location_file(config_root: &Path) -> PathBuf {
    config_root.join(DATA_LOCATION_FILE)
}

fn normalize_dir(path: &Path) -> String {
    let text = path.display().to_string();
    let trimmed = text.trim().trim_end_matches(['\\', '/']);
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

pub fn read_data_location(config_root: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(data_location_file(config_root)).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed))
}

/// Grava (ou remove) o ponteiro da pasta de dados escolhida pelo usuario.
/// `None` ou a propria pasta de configuracao significa "usar a pasta padrao".
pub fn write_data_location(config_root: &Path, target: Option<&Path>) -> Result<(), String> {
    let pointer = data_location_file(config_root);
    let use_default = match target {
        None => true,
        Some(path) => normalize_dir(path) == normalize_dir(config_root),
    };
    if use_default {
        match fs::remove_file(&pointer) {
            Ok(_) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("Falha ao remover {}: {e}", pointer.display())),
        }
    }
    let target = target.expect("target existe quando nao e padrao");
    let content = format!("{}\r\n", target.display());
    atomic_write(&pointer, content.as_bytes())
}

/// Resolve a pasta de dados a partir de uma pasta de configuracao explicita.
/// Usado pelos testes para nao depender do ambiente real.
pub fn resolve_data_dir_at(config_root: &Path) -> PathBuf {
    if let Some(target) = read_data_location(config_root) {
        if !target.as_os_str().is_empty() {
            return target;
        }
    }
    config_root.to_path_buf()
}

pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ZENTRA_DATA_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(preview) = crate::onboarding::preview_data_dir() {
        return preview;
    }
    resolve_data_dir_at(&config_dir())
}

pub fn settings_file(root: &Path) -> PathBuf {
    root.join("settings.json")
}
pub fn appearance_file(root: &Path) -> PathBuf {
    root.join("appearance.json")
}
pub fn backups_dir(root: &Path) -> PathBuf {
    root.join("backups")
}
pub fn logs_dir(root: &Path) -> PathBuf {
    root.join("logs")
}
pub fn exports_dir(root: &Path) -> PathBuf {
    root.join("exports")
}
pub fn manifests_dir(root: &Path) -> PathBuf {
    root.join("manifests")
}

pub fn atomic_write(path: &Path, content: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    {
        let mut file =
            fs::File::create(&tmp).map_err(|e| format!("Falha ao criar {}: {e}", tmp.display()))?;
        file.write_all(content)
            .map_err(|e| format!("Falha ao gravar {}: {e}", tmp.display()))?;
        let _ = file.sync_all();
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Falha ao substituir {}: {e}", path.display()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Leitura e gravacao
// ---------------------------------------------------------------------------

pub fn load_general_at(root: &Path) -> (GeneralSettings, Vec<String>) {
    let mut warnings = Vec::new();
    let path = settings_file(root);
    let Ok(raw) = fs::read_to_string(&path) else {
        return (GeneralSettings::default(), warnings);
    };
    match serde_json::from_str::<GeneralSettings>(&raw) {
        Ok(parsed) => match parsed.validate() {
            Ok(valid) => (valid, warnings),
            Err(e) => {
                warnings.push(format!(
                    "settings.json inválido: {e}. Valores padrão aplicados."
                ));
                (GeneralSettings::default(), warnings)
            }
        },
        Err(e) => {
            warnings.push(format!(
                "settings.json não pôde ser lido: {e}. Valores padrão aplicados."
            ));
            (GeneralSettings::default(), warnings)
        }
    }
}

pub fn load_appearance_at(root: &Path) -> (AppearanceSettings, Vec<String>) {
    let mut warnings = Vec::new();
    let path = appearance_file(root);
    let Ok(raw) = fs::read_to_string(&path) else {
        return (AppearanceSettings::default(), warnings);
    };
    match serde_json::from_str::<AppearanceSettings>(&raw) {
        Ok(parsed) => match parsed.validate() {
            Ok(valid) => (valid, warnings),
            Err(e) => {
                warnings.push(format!(
                    "appearance.json inválido: {e}. Valores padrão aplicados."
                ));
                (AppearanceSettings::default(), warnings)
            }
        },
        Err(e) => {
            warnings.push(format!(
                "appearance.json não pôde ser lido: {e}. Valores padrão aplicados."
            ));
            (AppearanceSettings::default(), warnings)
        }
    }
}

pub fn save_general_at(root: &Path, general: &GeneralSettings) -> Result<GeneralSettings, String> {
    let valid = general.validate()?;
    let json = serde_json::to_string_pretty(&valid).map_err(|e| e.to_string())?;
    atomic_write(&settings_file(root), json.as_bytes())?;
    crate::diagnostics::record(
        root,
        "info",
        "settings",
        "configuration",
        "save-general",
        "success",
        &format!(
            "Preferências gerais salvas (idioma={}, dicas={}, diagnóstico={}).",
            valid.language, valid.show_tooltips, valid.diagnostics_enabled
        ),
    );
    Ok(valid)
}

pub fn save_appearance_at(
    root: &Path,
    appearance: &AppearanceSettings,
) -> Result<AppearanceSettings, String> {
    let valid = appearance.validate()?;
    let json = serde_json::to_string_pretty(&valid).map_err(|e| e.to_string())?;
    atomic_write(&appearance_file(root), json.as_bytes())?;
    Ok(valid)
}

// ---------------------------------------------------------------------------
// Inicio com o Windows (HKCU\...\Run)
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

fn run_reg(args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("reg");
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hidden(&mut cmd);
    let output = cmd
        .output()
        .map_err(|e| format!("Não foi possível executar o reg: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn query_ui_startup() -> bool {
    #[cfg(not(windows))]
    {
        false
    }
    #[cfg(windows)]
    {
        match run_reg(&["query", RUN_KEY, "/v", STARTUP_VALUE_NAME]) {
            Ok(out) => out.contains(STARTUP_VALUE_NAME) && out.contains("REG_SZ"),
            Err(_) => false,
        }
    }
}

pub fn startup_status() -> StartupStatus {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let registered = query_ui_startup();
    let supported = cfg!(windows);
    StartupStatus {
        supported,
        ui_registered: registered,
        entry_name: STARTUP_VALUE_NAME.to_string(),
        command: format!("\"{exe}\""),
        core_startup_supported: false,
        desktop_shortcut_supported: cfg!(windows),
        detail: if cfg!(windows) {
            if registered {
                "A interface está registrada para iniciar com o Windows (chave HKCU\\...\\Run do usuário atual).".to_string()
            } else {
                "A interface não está registrada para iniciar com o Windows.".to_string()
            }
        } else {
            "Inicialização com o Windows disponível apenas no Windows.".to_string()
        },
    }
}

pub fn set_ui_startup(enabled: bool) -> Result<StartupStatus, String> {
    #[cfg(not(windows))]
    {
        let _ = enabled;
        return Err("Inicialização com o Windows disponível apenas no Windows.".to_string());
    }
    #[cfg(windows)]
    {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Caminho do executável indisponível: {e}"))?;
        let value = format!("\"{}\"", exe.display());
        if enabled {
            run_reg(&[
                "add",
                RUN_KEY,
                "/v",
                STARTUP_VALUE_NAME,
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ])
            .map_err(|e| format!("Falha ao registrar a inicialização com o Windows: {e}"))?;
        } else {
            match run_reg(&["delete", RUN_KEY, "/v", STARTUP_VALUE_NAME, "/f"]) {
                Ok(_) => {}
                Err(e)
                    if e.to_lowercase().contains("não foi possível encontrar")
                        || e.to_lowercase().contains("unable to find") => {}
                Err(e) if e.is_empty() => {}
                Err(e) => {
                    return Err(format!(
                        "Falha ao remover a inicialização com o Windows: {e}"
                    ))
                }
            }
        }
        let root = data_dir();
        crate::diagnostics::record(
            &root,
            "info",
            "settings",
            "configuration",
            "set-ui-startup",
            "success",
            &format!(
                "Inicialização da interface com o Windows: {}.",
                if enabled { "ativada" } else { "desativada" }
            ),
        );
        Ok(startup_status())
    }
}

// ---------------------------------------------------------------------------
// Atalho de area de trabalho (.lnk)
// ---------------------------------------------------------------------------

/// Cria um atalho .lnk apontando para `target` no caminho `lnk_path`.
/// Funcao interna separada para permitir teste em pasta temporaria.
#[cfg(windows)]
fn create_shortcut_in_dir(target: &Path, lnk_path: &Path) -> Result<PathBuf, String> {
    // Script fixo em bloco de script: os valores alvo e destino vao como
    // parametros -target/-lnk dentro do mesmo bloco (sem interpolar variaveis
    // do usuario no codigo do PowerShell).
    let command = format!(
        "& {{param($target, $lnk); $ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut($lnk); $s.TargetPath = $target; $s.Save(); $lnk}} -target '{}' -lnk '{}'",
        target.to_string_lossy(),
        lnk_path.to_string_lossy()
    );
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            command.as_str(),
        ])
        .output()
        .map_err(|e| format!("Falha ao executar o PowerShell: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("Falha ao criar o atalho: {stderr}"));
    }
    Ok(lnk_path.to_path_buf())
}

/// Cria um atalho .lnk na area de trabalho do usuario apontando para o EXE
/// em execucao. So no Windows. Usa o PowerShell com o COM WScript.Shell,
/// passando os caminhos como parametros (sem interpolar variaveis do
/// usuario no script).
#[tauri::command]
pub fn create_desktop_shortcut() -> Result<String, String> {
    #[cfg(not(windows))]
    {
        return Err("Atalho de area de trabalho disponivel apenas no Windows.".to_string());
    }
    #[cfg(windows)]
    {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Caminho do executavel indisponivel: {e}"))?;
        let user_profile = std::env::var("USERPROFILE")
            .map_err(|_| "Variavel de ambiente USERPROFILE nao encontrada.".to_string())?;
        let lnk_dir = PathBuf::from(&user_profile).join("Desktop");
        let lnk_path = lnk_dir.join("ZENTRA Control Center.lnk");
        create_shortcut_in_dir(&exe, &lnk_path).map(|lp| lp.to_string_lossy().to_string())
    }
}

// ---------------------------------------------------------------------------
// Informacoes de armazenamento
// ---------------------------------------------------------------------------

fn entry_size(path: &Path) -> (bool, u64) {
    let Ok(meta) = fs::metadata(path) else {
        return (false, 0);
    };
    if meta.is_file() {
        return (true, meta.len());
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    let mut visited = 0u32;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 4000 {
                break;
            }
            let p = entry.path();
            if let Ok(m) = entry.metadata() {
                if m.is_dir() {
                    stack.push(p);
                } else if m.is_file() {
                    total = total.saturating_add(m.len());
                }
            }
        }
    }
    (true, total)
}

fn probe_writable(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| format!("Não foi possível criar a pasta: {e}"))?;
    let probe = root.join(format!(".zentra-write-test-{}", std::process::id()));
    match fs::write(&probe, b"probe") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!("Sem permissão de escrita: {e}")),
    }
}

pub fn ensure_writable_dir(root: &Path) -> Result<(), String> {
    probe_writable(root)
}

const STORAGE_ENTRIES: &[(&str, &str)] = &[
    ("preferences", "settings.json"),
    ("visualProfile", "appearance.json"),
    ("providers", "providers.json"),
    ("routing", "routing.json"),
    ("sessions", "sessions"),
    ("manifests", "manifests"),
    ("logs", "logs"),
    ("backups", "backups"),
    ("exports", "exports"),
];

pub fn storage_info_at(root: &Path, general: &GeneralSettings) -> StorageInfo {
    let exists = root.is_dir();
    let (access_state, access_detail) = if !exists {
        ("missing".to_string(), "A pasta de dados ainda não foi criada. Ela será criada ao salvar uma configuração ou usar “Abrir pasta”.".to_string())
    } else {
        match probe_writable(root) {
            Ok(_) => (
                "writable".to_string(),
                "Leitura e escrita confirmadas por teste real na pasta.".to_string(),
            ),
            Err(e) => ("readonly".to_string(), e),
        }
    };

    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    for (key, rel) in STORAGE_ENTRIES {
        let (entry_exists, bytes) = entry_size(&root.join(rel));
        total_bytes = total_bytes.saturating_add(bytes);
        entries.push(StorageEntry {
            key: (*key).to_string(),
            relative_path: (*rel).to_string(),
            exists: entry_exists,
            bytes,
        });
    }

    let backup_count = fs::read_dir(backups_dir(root))
        .map(|it| {
            it.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x.eq_ignore_ascii_case("zentra-backup"))
                        .unwrap_or(false)
                })
                .count() as u32
        })
        .unwrap_or(0);

    let log_file_bytes = fs::metadata(logs_dir(root).join("diagnostics.log"))
        .map(|m| m.len())
        .unwrap_or(0);

    StorageInfo {
        root: root.display().to_string(),
        exists,
        access_state,
        access_detail,
        total_bytes,
        entries,
        log_file_bytes,
        log_enabled: general.diagnostics_enabled,
        backup_count,
        backups_dir: backups_dir(root).display().to_string(),
        logs_dir: logs_dir(root).display().to_string(),
        exports_dir: exports_dir(root).display().to_string(),
        manifests_dir: manifests_dir(root).display().to_string(),
    }
}

pub fn open_folder_at(root: &Path, kind: &str) -> Result<String, String> {
    let target = match kind {
        "data" | "" => root.to_path_buf(),
        "backups" => backups_dir(root),
        "logs" => logs_dir(root),
        "exports" => exports_dir(root),
        "manifests" => manifests_dir(root),
        other => return Err(format!("Pasta desconhecida: {other}")),
    };
    fs::create_dir_all(&target).map_err(|e| format!("Falha ao criar {}: {e}", target.display()))?;
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer.exe");
        cmd.arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map_err(|e| format!("Falha ao abrir o Explorador de Arquivos: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        return Err(
            "Abrir a pasta no Explorador de Arquivos está disponível apenas no Windows."
                .to_string(),
        );
    }
    Ok(target.display().to_string())
}

pub fn load_bundle_at(root: &Path) -> SettingsBundle {
    let (general, mut warnings) = load_general_at(root);
    let (appearance, appearance_warnings) = load_appearance_at(root);
    warnings.extend(appearance_warnings);
    SettingsBundle {
        app_version: APP_VERSION.to_string(),
        general: general.clone(),
        appearance,
        startup: startup_status(),
        storage: storage_info_at(root, &general),
        warnings,
    }
}

pub fn load_bundle() -> SettingsBundle {
    load_bundle_at(&data_dir())
}

pub fn save_bundle_at(
    root: &Path,
    general: &GeneralSettings,
    appearance: &AppearanceSettings,
) -> Result<SettingsBundle, String> {
    let saved_general = save_general_at(root, general)?;
    save_appearance_at(root, appearance)?;
    let mut bundle = load_bundle_at(root);
    bundle.warnings.clear();
    let _ = saved_general;
    Ok(bundle)
}

// ---------------------------------------------------------------------------
// Documentos legais embarcados (exibidos em Configurações > Sobre)
// ---------------------------------------------------------------------------

pub fn load_legal_document(doc_id: &str, language: Option<&str>) -> Result<LegalDocument, String> {
    let english = language
        .map(|value| value.eq_ignore_ascii_case("en"))
        .unwrap_or(false);
    let (id, title, content) = match doc_id {
        "terms" if english => (
            "terms",
            "Terms of use",
            include_str!("../../docs/TERMS_2.0.en.md"),
        ),
        "terms" => (
            "terms",
            "Termos de utilização",
            include_str!("../../docs/TERMS_2.0.md"),
        ),
        "privacy" => (
            "privacy",
            "Política de privacidade",
            include_str!("../../docs/legal/PRIVACY.md"),
        ),
        "licenses" => (
            "licenses",
            "Licenças de software",
            include_str!("../../docs/legal/LICENSES.md"),
        ),
        other => return Err(format!("Documento não encontrado: {other}")),
    };
    Ok(LegalDocument {
        id: id.to_string(),
        title: title.to_string(),
        updated_at: "2026-12-24".to_string(),
        content: content.to_string(),
    })
}

// ---------------------------------------------------------------------------
// Comandos Tauri
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn settings_load() -> SettingsBundle {
    load_bundle()
}

#[tauri::command]
pub fn settings_save(
    general: GeneralSettings,
    appearance: AppearanceSettings,
) -> Result<SettingsBundle, String> {
    save_bundle_at(&data_dir(), &general, &appearance)
}

#[tauri::command]
pub fn startup_set_ui(enabled: bool) -> Result<StartupStatus, String> {
    set_ui_startup(enabled)
}

#[tauri::command]
pub fn storage_info() -> StorageInfo {
    let root = data_dir();
    let (general, _) = load_general_at(&root);
    storage_info_at(&root, &general)
}

#[tauri::command]
pub fn open_data_folder(kind: Option<String>) -> Result<String, String> {
    open_folder_at(&data_dir(), kind.as_deref().unwrap_or("data"))
}

#[tauri::command]
pub fn legal_document(doc: String, language: Option<String>) -> Result<LegalDocument, String> {
    load_legal_document(&doc, language.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zentra-settings-test-{}-{}-{}",
            name,
            std::process::id(),
            now_ms()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn defaults_are_safe_and_logging_is_off() {
        let d = GeneralSettings::default();
        assert_eq!(d.language, "pt-BR");
        assert!(d.show_tooltips);
        assert_eq!(d.close_behavior, "exit");
        assert!(!d.diagnostics_enabled);
        assert!(!d.onboarding_completed);
        assert_eq!(d.terms_accepted_version, "");
        assert_eq!(d.last_seen_version, "");
        assert!(!d.migration_backup_completed);
        assert!(!d.whats_new_disabled);
        assert_eq!(AppearanceSettings::default().theme, "dark");
    }

    #[test]
    fn save_and_reload_roundtrip() {
        let root = test_root("roundtrip");
        let mut general = GeneralSettings::default();
        general.language = "en".to_string();
        general.show_tooltips = false;
        general.diagnostics_enabled = true;
        general.diagnostics_level = "debug".to_string();
        let mut appearance = AppearanceSettings::default();
        appearance.accent_color = "#123abc".to_string();
        let bundle = save_bundle_at(&root, &general, &appearance).expect("save");
        assert_eq!(bundle.general.language, "en");
        assert!(!bundle.general.show_tooltips);
        assert_eq!(bundle.appearance.accent_color, "#123abc");
        let reloaded = load_bundle_at(&root);
        assert_eq!(reloaded.general, general);
        assert_eq!(reloaded.appearance, appearance);
        assert!(reloaded.warnings.is_empty());
        // O teste habilita o log; remove o arquivo para nao deixar rastro.
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn light_theme_persists_in_appearance_json() {
        let root = test_root("light-theme");
        let mut appearance = AppearanceSettings::default();
        appearance.theme = "light".to_string();
        appearance.validate().expect("tema claro valido");
        save_bundle_at(&root, &GeneralSettings::default(), &appearance).expect("save");
        let raw = fs::read_to_string(appearance_file(&root)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["theme"], "light");
        let reloaded = load_bundle_at(&root);
        assert_eq!(reloaded.appearance.theme, "light");
        assert!(reloaded.warnings.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_invalid_values() {
        let root = test_root("invalid");
        let mut general = GeneralSettings::default();
        general.language = "fr".to_string();
        assert!(save_general_at(&root, &general).is_err());
        general = GeneralSettings::default();
        general.close_behavior = "background".to_string();
        assert!(save_general_at(&root, &general).is_err());
        let mut appearance = AppearanceSettings::default();
        appearance.accent_color = "roxo".to_string();
        assert!(save_appearance_at(&root, &appearance).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_settings_fall_back_to_defaults_with_warning() {
        let root = test_root("corrupt");
        fs::write(settings_file(&root), b"{ nao e json").unwrap();
        let (general, warnings) = load_general_at(&root);
        assert_eq!(general, GeneralSettings::default());
        assert_eq!(warnings.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn storage_info_reports_missing_and_then_writable() {
        let root = test_root("storage").join("root");
        let general = GeneralSettings::default();
        let missing = storage_info_at(&root, &general);
        assert_eq!(missing.access_state, "missing");
        fs::create_dir_all(&root).unwrap();
        let writable = storage_info_at(&root, &general);
        assert_eq!(writable.access_state, "writable");
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn legal_documents_are_available() {
        for id in ["terms", "privacy", "licenses"] {
            let doc = load_legal_document(id, None).expect("doc");
            assert!(!doc.content.trim().is_empty());
        }
        let pt = load_legal_document("terms", Some("pt-BR")).expect("terms pt");
        let en = load_legal_document("terms", Some("en")).expect("terms en");
        assert!(pt.content.contains("PolyForm"));
        assert!(en.content.contains("PolyForm"));
        assert_ne!(pt.title, en.title);
        assert!(load_legal_document("outro", None).is_err());
    }

    #[test]
    fn data_location_pointer_roundtrip_and_default_reset() {
        let base = test_root("pointer");
        let config = base.join("config");
        let custom = base.join("dados");
        fs::create_dir_all(&config).unwrap();
        assert_eq!(resolve_data_dir_at(&config), config);
        write_data_location(&config, Some(&custom)).expect("gravar ponteiro");
        assert_eq!(resolve_data_dir_at(&config), custom);
        assert_eq!(read_data_location(&config), Some(custom.clone()));
        // Apontar para a propria pasta de configuracao volta ao padrao e remove o arquivo.
        write_data_location(&config, Some(&config)).expect("resetar ponteiro");
        assert_eq!(resolve_data_dir_at(&config), config);
        assert!(!data_location_file(&config).exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn onboarding_fields_roundtrip_in_settings_json() {
        let root = test_root("onboarding-fields");
        let mut general = GeneralSettings::default();
        general.onboarding_completed = true;
        general.terms_accepted_version = TERMS_VERSION.to_string();
        general.last_seen_version = APP_VERSION.to_string();
        general.whats_new_disabled = true;
        save_general_at(&root, &general).expect("salvar");
        let (reloaded, warnings) = load_general_at(&root);
        assert!(warnings.is_empty());
        assert!(reloaded.onboarding_completed);
        assert_eq!(reloaded.terms_accepted_version, TERMS_VERSION);
        assert_eq!(reloaded.last_seen_version, APP_VERSION);
        assert!(reloaded.whats_new_disabled);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    #[cfg(windows)]
    fn create_desktop_shortcut_creates_lnk_in_temp_dir() {
        use std::fs;
        let temp =
            std::env::temp_dir().join(format!("zentra-shortcut-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&temp);
        let target = temp.join("zentra-control-center.exe");
        fs::write(&target, b"fake exe").unwrap();
        let lnk_path = temp.join("ZENTRA Control Center.lnk");
        let result = create_shortcut_in_dir(&target, &lnk_path);
        assert!(result.is_ok(), "deve criar o atalho: {:?}", result.err());
        let lp = result.unwrap();
        assert!(lp.is_file(), "o atalho deve ser um arquivo");
        assert!(
            lp.metadata().unwrap().len() > 0,
            "o atalho nao deve estar vazio"
        );
        let _ = fs::remove_dir_all(&temp);
    }
}
