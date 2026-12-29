//! Splash de carregamento para instalacao nova, atualizacao e migracao.
//!
//! O contexto e detectado no arranque e cada etapa do splash executa uma
//! operacao real no disco/sistema. As flags de previa
//! (`--preview-splash=new|update|migration` ou `ZENTRA_PREVIEW_SPLASH`) e
//! `--skip-splash` existem apenas para testes e usam uma pasta temporaria,
//! nunca os dados reais do usuario.

use crate::diagnostics::{self, LogEntry};
use crate::onboarding;
use crate::settings::{
    self, app_version_base, data_dir, load_general_at, AppearanceSettings, GeneralSettings,
    APP_VERSION, TERMS_VERSION,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Flags de previa e de teste (documentadas no diario de desenvolvimento)
// ---------------------------------------------------------------------------

fn normalize_kind(raw: &str) -> Option<String> {
    match raw.trim().to_lowercase().as_str() {
        "new" | "novo" | "nova" => Some("new".to_string()),
        "update" | "atualizacao" | "atualização" => Some("update".to_string()),
        "migration" | "migracao" | "migração" => Some("migration".to_string()),
        _ => None,
    }
}

pub fn preview_kind_from(args: &[String], env_value: Option<&str>) -> Option<String> {
    let mut kind: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if let Some(value) = arg.strip_prefix("--preview-splash=") {
            kind = normalize_kind(value);
        } else if arg == "--preview-splash" {
            if let Some(value) = args.get(index + 1) {
                kind = normalize_kind(value);
                index += 1;
            }
        }
        index += 1;
    }
    if kind.is_none() {
        if let Some(raw) = env_value {
            kind = normalize_kind(raw);
        }
    }
    kind
}

pub fn preview_kind() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let env_value = std::env::var("ZENTRA_PREVIEW_SPLASH").ok();
    preview_kind_from(&args, env_value.as_deref())
}

pub fn skip_splash_from(args: &[String], env_value: Option<&str>) -> bool {
    if args.iter().any(|arg| arg == "--skip-splash") {
        return true;
    }
    matches!(
        env_value.map(|value| value.trim().to_lowercase()),
        Some(value) if value == "1" || value == "true" || value == "yes"
    )
}

pub fn skip_splash() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let env_value = std::env::var("ZENTRA_SKIP_SPLASH").ok();
    skip_splash_from(&args, env_value.as_deref())
}

/// Pasta temporaria por processo usada quando uma previa de splash esta ativa.
pub fn preview_dir_for(kind: &str) -> PathBuf {
    std::env::temp_dir()
        .join("zentra-onboarding-preview")
        .join(format!("splash-{}-{}", kind, std::process::id()))
}

/// Cria o cenario sintetico da previa (nunca toca em dados reais).
/// A inicializacao roda uma unica vez por processo para que chamadas
/// simultaneas do arranque nao disputem os arquivos do cenario.
pub fn ensure_preview_fixture(kind: &str) -> PathBuf {
    static INIT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let dir = preview_dir_for(kind);
    INIT.get_or_init(|| {
        let _ = fs::create_dir_all(&dir);
        match kind {
            "update" => {
                if !settings::settings_file(&dir).is_file() {
                    let general = GeneralSettings {
                        onboarding_completed: true,
                        terms_accepted_version: TERMS_VERSION.to_string(),
                        last_seen_version: "1.9.0.0".to_string(),
                        ..Default::default()
                    };
                    let _ =
                        settings::save_bundle_at(&dir, &general, &AppearanceSettings::default());
                }
            }
            "migration" => {
                let legacy = dir.join("ZENTRA Manager API");
                let _ = fs::create_dir_all(legacy.join("data"));
                let settings_path = legacy.join("settings.json");
                if !settings_path.is_file() {
                    let _ = fs::write(
                        &settings_path,
                        b"{\n  \"language\": \"pt-BR\",\n  \"preview\": true\n}\n",
                    );
                }
                let providers_path = legacy.join("data").join("providers.json");
                if !providers_path.is_file() {
                    let _ = fs::write(
                        &providers_path,
                        b"{\n  \"providers\": [],\n  \"preview\": true\n}\n",
                    );
                }
            }
            _ => {}
        }
    });
    dir
}

// ---------------------------------------------------------------------------
// Contexto de arranque
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StartupContext {
    pub kind: String,
    pub previous_version: Option<String>,
    pub migration_path: Option<String>,
    pub preview: bool,
    pub skip: bool,
}

pub fn detect_startup_context_at(
    root: &Path,
    legacy_dir: &Path,
    preview_kind: Option<&str>,
    skip: bool,
) -> StartupContext {
    if let Some(kind) = preview_kind {
        let previous_version = if kind == "update" {
            let (general, _) = load_general_at(root);
            let value = general.last_seen_version.trim().to_string();
            if value.is_empty() {
                None
            } else {
                Some(value)
            }
        } else {
            None
        };
        let migration_path = if kind == "migration" {
            Some(root.join("ZENTRA Manager API").display().to_string())
        } else {
            None
        };
        return StartupContext {
            kind: kind.to_string(),
            previous_version,
            migration_path,
            preview: true,
            skip,
        };
    }

    let settings_exists = settings::settings_file(root).is_file();
    let (general, warnings) = load_general_at(root);
    let parsed_ok = settings_exists && warnings.is_empty();
    let legacy = onboarding::detect_legacy_at(legacy_dir);

    if parsed_ok && general.onboarding_completed {
        let previous = general.last_seen_version.trim();
        if !previous.is_empty() && app_version_base(previous) != app_version_base(APP_VERSION) {
            StartupContext {
                kind: "update".to_string(),
                previous_version: Some(previous.to_string()),
                migration_path: None,
                preview: false,
                skip,
            }
        } else {
            StartupContext {
                kind: "normal".to_string(),
                previous_version: None,
                migration_path: None,
                preview: false,
                skip,
            }
        }
    } else if legacy.detected {
        StartupContext {
            kind: "migration".to_string(),
            previous_version: None,
            migration_path: Some(legacy.path),
            preview: false,
            skip,
        }
    } else {
        StartupContext {
            kind: "new".to_string(),
            previous_version: None,
            migration_path: None,
            preview: false,
            skip,
        }
    }
}

fn legacy_dir_for(preview: Option<&str>, root: &Path) -> PathBuf {
    match preview {
        Some("migration") => root.join("ZENTRA Manager API"),
        Some(_) => PathBuf::new(),
        None => onboarding::legacy_data_dir(),
    }
}

#[tauri::command]
pub fn splash_context() -> StartupContext {
    let preview = preview_kind();
    let skip = skip_splash();
    let root = data_dir();
    let legacy = legacy_dir_for(preview.as_deref(), &root);
    detect_startup_context_at(&root, &legacy, preview.as_deref(), skip)
}

// ---------------------------------------------------------------------------
// Resultado de cada etapa
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplashStepResult {
    pub step: String,
    pub status: String,
    pub message: String,
    pub detail: String,
    pub duration_ms: u64,
}

fn sanitize(text: &str, root: &Path, legacy_dir: &Path) -> String {
    let mut out = text.to_string();
    for path in [legacy_dir, root] {
        let display = path.display().to_string();
        if display.len() > 3 {
            out = out.replace(&display, "<pasta>");
        }
    }
    if out.chars().count() > 500 {
        out = out.chars().take(500).collect();
    }
    out
}

fn log_step(
    root: &Path,
    legacy_dir: &Path,
    kind: &str,
    step: &str,
    status: &str,
    detail: &str,
    duration_ms: u64,
) {
    diagnostics::record_entry(
        root,
        LogEntry {
            level: if status == "ok" {
                "info".to_string()
            } else {
                "error".to_string()
            },
            component: "splash".to_string(),
            category: "startup".to_string(),
            operation: format!("{kind}/{step}"),
            result: status.to_string(),
            duration_ms: Some(duration_ms),
            detail: sanitize(detail, root, legacy_dir),
            ..LogEntry::default()
        },
    );
}

/// Mensagem amigavel exibida ao usuario quando uma etapa falha.
/// O detalhe tecnico completo fica somente no log de diagnostico local.
fn friendly_failure(kind: &str, step: &str) -> String {
    match (kind, step) {
        ("new", "prepare_environment") => {
            "Não foi possível preparar a pasta de dados do ZENTRA. Verifique o espaço em disco e as permissões e tente novamente.".to_string()
        }
        ("new", "verify_components") => {
            "Não foi possível verificar os componentes necessários para abrir o ZENTRA. Tente novamente.".to_string()
        }
        ("new", "load_interface") => {
            "Não foi possível carregar a interface do ZENTRA. Tente novamente.".to_string()
        }
        ("update", _) => {
            "Não foi possível concluir a preparação desta versão do ZENTRA. Tente novamente.".to_string()
        }
        ("migration", "verify_previous_install") => {
            "Não foi possível verificar os dados da versão anterior. Nenhum dado foi alterado. Tente novamente.".to_string()
        }
        ("migration", "prepare_components") => {
            "Não foi possível preparar o ambiente do ZENTRA. Nenhum dado antigo foi alterado. Tente novamente.".to_string()
        }
        ("migration", "prepare_migration") => {
            "Não foi possível proteger seus dados anteriores. Nenhum dado antigo foi alterado e a preparação não foi concluída. Tente novamente.".to_string()
        }
        _ => "Não foi possível concluir esta etapa da preparação. Tente novamente.".to_string(),
    }
}

pub fn run_splash_step_at(
    root: &Path,
    legacy_dir: &Path,
    kind: &str,
    step: &str,
    ui_check: &dyn Fn() -> Result<String, String>,
) -> SplashStepResult {
    let started = Instant::now();
    let outcome = match (kind, step) {
        ("new", "prepare_environment") => step_new_prepare_environment(root),
        ("new", "verify_components") => step_verify_components(ui_check),
        ("new", "load_interface") => step_load_interface(root, ui_check),
        ("update", "check_previous_version") => step_check_previous_version(root),
        ("update", "prepare_components") => step_prepare_components(root),
        ("update", "apply_updates") => step_apply_updates(root),
        ("migration", "verify_previous_install") => step_verify_previous_install(legacy_dir),
        ("migration", "prepare_components") => step_migration_prepare_components(root),
        ("migration", "prepare_migration") => step_prepare_migration(root, legacy_dir),
        _ => Err(format!("Etapa de carregamento desconhecida: {kind}/{step}")),
    };
    let duration_ms = started.elapsed().as_millis() as u64;
    let (status, message, detail) = match outcome {
        Ok(detail) => ("ok".to_string(), String::new(), detail),
        Err(error) => ("failed".to_string(), friendly_failure(kind, step), error),
    };
    log_step(root, legacy_dir, kind, step, &status, &detail, duration_ms);
    SplashStepResult {
        step: step.to_string(),
        status,
        message,
        detail,
        duration_ms,
    }
}

#[tauri::command]
pub fn splash_step(app: tauri::AppHandle, kind: String, step: String) -> SplashStepResult {
    let preview = preview_kind();
    let root = data_dir();
    let legacy = legacy_dir_for(preview.as_deref(), &root);
    let ui_check = || ui_assets_check(&app);
    run_splash_step_at(&root, &legacy, &kind, &step, &ui_check)
}

// ---------------------------------------------------------------------------
// Etapas reais — instalacao nova
// ---------------------------------------------------------------------------

fn step_new_prepare_environment(root: &Path) -> Result<String, String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("Não foi possível criar a pasta de dados: {e}"))?;
    settings::ensure_writable_dir(root)
        .map_err(|e| format!("A pasta de dados não permite escrita: {e}"))?;
    let settings_path = settings::settings_file(root);
    if settings_path.is_file() {
        return Ok("Pasta de dados verificada; settings.json existente preservado.".to_string());
    }
    settings::save_bundle_at(
        root,
        &GeneralSettings::default(),
        &AppearanceSettings::default(),
    )
    .map_err(|e| format!("Não foi possível criar os arquivos padrão: {e}"))?;
    let settings_size = fs::metadata(&settings_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let appearance_size = fs::metadata(settings::appearance_file(root))
        .map(|meta| meta.len())
        .unwrap_or(0);
    Ok(format!(
        "Pasta de dados e arquivos padrão criados (settings.json {settings_size} B, appearance.json {appearance_size} B)."
    ))
}

#[cfg(windows)]
fn hidden_command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
fn hidden_command(program: &str) -> Command {
    Command::new(program)
}

#[cfg(windows)]
fn query_webview2_version() -> Option<String> {
    const KEYS: [&str; 3] = [
        r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"HKCU\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    ];
    for key in KEYS {
        let mut cmd = hidden_command("reg");
        cmd.args(["query", key, "/v", "pv"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let Ok(output) = cmd.output() else { continue };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if !trimmed.to_lowercase().starts_with("pv") {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if let Some(last) = parts.last() {
                if *last != "REG_SZ" && *last != "REG_DWORD" {
                    return Some((*last).to_string());
                }
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn query_webview2_version() -> Option<String> {
    None
}

fn step_verify_components(ui_check: &dyn Fn() -> Result<String, String>) -> Result<String, String> {
    let webview = if cfg!(windows) {
        match query_webview2_version() {
            Some(version) => format!("WebView2 Runtime {version} detectado"),
            None => {
                return Err(
                    "WebView2 Runtime não foi encontrado no registro do Windows.".to_string(),
                )
            }
        }
    } else {
        "WebView2 não se aplica fora do Windows".to_string()
    };

    let exe = std::env::current_exe()
        .map_err(|e| format!("Não foi possível localizar o executável em execução: {e}"))?;
    let metadata = fs::metadata(&exe)
        .map_err(|e| format!("O executável em execução não pôde ser lido: {e}"))?;
    if !exe.is_file() || metadata.len() == 0 {
        return Err("O executável do ZENTRA não foi encontrado ou está vazio.".to_string());
    }
    let exe_name = exe
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "executável".to_string());

    let ui = ui_check()?;
    Ok(format!(
        "{webview}; {exe_name} presente ({} B); {ui}.",
        metadata.len()
    ))
}

fn step_load_interface(
    root: &Path,
    ui_check: &dyn Fn() -> Result<String, String>,
) -> Result<String, String> {
    let ui = ui_check()?;
    let bundle = settings::load_bundle_at(root);
    Ok(format!(
        "Interface carregada ({ui}); preferências lidas (idioma={}, tema={}).",
        bundle.general.language, bundle.appearance.theme
    ))
}

#[cfg(windows)]
fn ui_assets_check(app: &tauri::AppHandle) -> Result<String, String> {
    let resolver = app.asset_resolver();
    let index = resolver.get("index.html".to_string()).ok_or_else(|| {
        "index.html não encontrado nos recursos embutidos da interface.".to_string()
    })?;
    let html = String::from_utf8_lossy(&index.bytes).to_string();
    let mut checked = 0usize;
    for marker in ["src=\"", "href=\""] {
        for part in html.split(marker).skip(1) {
            let Some(end) = part.find('"') else { continue };
            let path = &part[..end];
            if !path.starts_with("/assets/") && !path.starts_with("assets/") {
                continue;
            }
            let key = path.trim_start_matches('/').to_string();
            if resolver.get(key.clone()).is_none() {
                return Err(format!("Recurso da interface ausente no bundle: {key}"));
            }
            checked += 1;
        }
    }
    Ok(format!(
        "index.html presente ({} B) e {checked} recurso(s) da interface conferido(s)",
        index.bytes.len()
    ))
}

#[cfg(not(windows))]
fn ui_assets_check(_app: &tauri::AppHandle) -> Result<String, String> {
    Ok("interface embutida disponível".to_string())
}

// ---------------------------------------------------------------------------
// Etapas reais — atualizacao 2.x -> 2.y
// ---------------------------------------------------------------------------

fn step_check_previous_version(root: &Path) -> Result<String, String> {
    let path = settings::settings_file(root);
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("Não foi possível ler settings.json: {e}"))?;
    let general: GeneralSettings =
        serde_json::from_str(&raw).map_err(|e| format!("settings.json inválido: {e}"))?;
    let previous = general.last_seen_version.trim();
    Ok(format!(
        "settings.json lido; versão anterior registrada: {} (schema {}).",
        if previous.is_empty() {
            "desconhecida"
        } else {
            previous
        },
        general.schema_version
    ))
}

fn step_prepare_components(root: &Path) -> Result<String, String> {
    let (general, warnings) = load_general_at(root);
    if !warnings.is_empty() {
        return Err(warnings.join(" "));
    }
    let (appearance, appearance_warnings) = settings::load_appearance_at(root);
    if !appearance_warnings.is_empty() {
        return Err(appearance_warnings.join(" "));
    }
    Ok(format!(
        "Preferências e perfil visual carregados e validados (schema {}, idioma {}, tema {}).",
        general.schema_version, general.language, appearance.theme
    ))
}

fn step_apply_updates(root: &Path) -> Result<String, String> {
    let (general, warnings) = load_general_at(root);
    if !warnings.is_empty() {
        return Err(warnings.join(" "));
    }
    let (appearance, appearance_warnings) = settings::load_appearance_at(root);
    if !appearance_warnings.is_empty() {
        return Err(appearance_warnings.join(" "));
    }
    let previous_version = general.last_seen_version.clone();
    let previous_schema = general.schema_version;
    let mut updated = general.clone();
    updated.schema_version = settings::SETTINGS_SCHEMA_VERSION;
    updated.last_seen_version = app_version_base(APP_VERSION).to_string();
    let saved = settings::save_bundle_at(root, &updated, &appearance)
        .map_err(|e| format!("Não foi possível gravar as atualizações: {e}"))?;
    if saved.general.last_seen_version != app_version_base(APP_VERSION) {
        return Err("Não foi possível confirmar a gravação da versão inicializada.".to_string());
    }
    let previous_label = if previous_version.trim().is_empty() {
        "(vazio)".to_string()
    } else {
        previous_version.trim().to_string()
    };
    Ok(format!(
        "Schema {previous_schema} → {}; lastSeenVersion {previous_label} → {}; preferências atualizadas.",
        saved.general.schema_version, saved.general.last_seen_version
    ))
}

// ---------------------------------------------------------------------------
// Etapas reais — migracao 1.0.1.10 -> 2.0
// ---------------------------------------------------------------------------

fn validate_legacy_json(label: &str, path: &Path) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Falha ao ler {label} da versão anterior: {e}"))?;
    let _: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("{label} da versão anterior não é JSON válido: {e}"))?;
    Ok(Some(format!("{label} ({} B, JSON válido)", raw.len())))
}

fn step_verify_previous_install(legacy_dir: &Path) -> Result<String, String> {
    let mut found = Vec::new();
    if let Some(item) = validate_legacy_json("settings.json", &legacy_dir.join("settings.json"))? {
        found.push(item);
    }
    if let Some(item) = validate_legacy_json(
        "data\\providers.json",
        &legacy_dir.join("data").join("providers.json"),
    )? {
        found.push(item);
    }
    if found.is_empty() {
        return Err("Nenhum dado da versão anterior foi encontrado para validar.".to_string());
    }
    Ok(format!(
        "Instalação anterior validada: {}.",
        found.join(", ")
    ))
}

fn step_migration_prepare_components(root: &Path) -> Result<String, String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("Não foi possível criar a pasta de dados: {e}"))?;
    settings::ensure_writable_dir(root)
        .map_err(|e| format!("A pasta de dados não permite escrita: {e}"))?;
    let mut created = Vec::new();
    if !settings::settings_file(root).is_file() {
        settings::save_bundle_at(
            root,
            &GeneralSettings::default(),
            &AppearanceSettings::default(),
        )
        .map_err(|e| format!("Não foi possível criar os arquivos padrão do 2.0: {e}"))?;
        created.push("settings.json");
        created.push("appearance.json");
    } else if !settings::appearance_file(root).is_file() {
        settings::save_appearance_at(root, &AppearanceSettings::default())
            .map_err(|e| format!("Não foi possível criar appearance.json: {e}"))?;
        created.push("appearance.json");
    }
    let backups = settings::backups_dir(root);
    fs::create_dir_all(&backups)
        .map_err(|e| format!("Não foi possível preparar a pasta de backups: {e}"))?;
    Ok(format!(
        "Componentes 2.0 preparados ({}); pasta de backups pronta.",
        if created.is_empty() {
            "arquivos existentes preservados".to_string()
        } else {
            format!("criados: {}", created.join(", "))
        }
    ))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MigrationBackupEntry {
    name: String,
    source: String,
    bytes: u64,
    sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MigrationBackupManifest {
    created_at: String,
    source_version: String,
    files: Vec<MigrationBackupEntry>,
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Confere o conteudo de um backup de migracao usando o manifesto e os hashes SHA-256.
/// Um backup sem manifesto valido, com arquivo ausente ou hash divergente nao e aceito.
fn verify_migration_backup(backup_dir: &Path) -> Result<MigrationBackupManifest, String> {
    let manifest_path = backup_dir.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Manifesto do backup ausente ou ilegível: {e}"))?;
    let manifest: MigrationBackupManifest =
        serde_json::from_str(&raw).map_err(|e| format!("Manifesto do backup inválido: {e}"))?;
    if manifest.files.is_empty() {
        return Err("Manifesto do backup não lista arquivos.".to_string());
    }
    for entry in &manifest.files {
        let safe_name = !entry.name.is_empty()
            && !entry.name.contains('/')
            && !entry.name.contains('\\')
            && !entry.name.contains("..");
        if !safe_name {
            return Err("Nome de arquivo inválido no manifesto do backup.".to_string());
        }
        let path = backup_dir.join(&entry.name);
        let data = fs::read(&path).map_err(|e| {
            format!(
                "Arquivo do backup ausente ou ilegível ({}): {e}",
                entry.name
            )
        })?;
        if data.len() as u64 != entry.bytes {
            return Err(format!(
                "Tamanho do arquivo do backup não confere ({}).",
                entry.name
            ));
        }
        if sha256_hex(&data) != entry.sha256 {
            return Err(format!(
                "Integridade do arquivo do backup não confere ({}).",
                entry.name
            ));
        }
    }
    Ok(manifest)
}

fn find_valid_migration_backup(root: &Path) -> Option<(PathBuf, MigrationBackupManifest)> {
    let dir = settings::backups_dir(root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return None;
    };
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .map(|name| name.to_string_lossy().starts_with("migration-"))
                    .unwrap_or(false)
        })
        .collect();
    candidates.sort();
    candidates.reverse();
    for candidate in candidates {
        if let Ok(manifest) = verify_migration_backup(&candidate) {
            return Some((candidate, manifest));
        }
    }
    None
}

/// Grava o marcador persistente somente depois de o backup existir e estar integro.
fn mark_migration_backup_completed(root: &Path) -> Result<(), String> {
    let (mut general, warnings) = load_general_at(root);
    if !warnings.is_empty() {
        return Err(warnings.join(" "));
    }
    general.migration_backup_completed = true;
    settings::save_general_at(root, &general)
        .map_err(|e| format!("Não foi possível registrar a conclusão do backup: {e}"))?;
    let (confirmed, confirm_warnings) = load_general_at(root);
    if !confirm_warnings.is_empty() || !confirmed.migration_backup_completed {
        return Err("Não foi possível confirmar o registro de conclusão do backup.".to_string());
    }
    Ok(())
}

fn step_prepare_migration(root: &Path, legacy_dir: &Path) -> Result<String, String> {
    let (general, warnings) = load_general_at(root);
    if !warnings.is_empty() {
        return Err(warnings.join(" "));
    }
    if general.migration_backup_completed {
        return Ok(
            "Backup dos dados anteriores já concluído; nenhuma nova cópia foi criada.".to_string(),
        );
    }
    // Interrupcao entre criar o backup e gravar o marcador: reaproveita um backup integro.
    if let Some((existing, manifest)) = find_valid_migration_backup(root) {
        mark_migration_backup_completed(root)?;
        let name = existing
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        return Ok(format!(
            "Backup íntegro já existente em backups/{name} ({} arquivo(s)); nenhuma nova cópia foi criada.",
            manifest.files.len()
        ));
    }

    let backups = settings::backups_dir(root);
    fs::create_dir_all(&backups)
        .map_err(|e| format!("Não foi possível criar a pasta de backup: {e}"))?;
    let stamp = settings::format_stamp(settings::now_ms());
    let mut backup_name = format!("migration-{stamp}");
    let mut suffix = 2;
    while backups.join(&backup_name).exists() {
        backup_name = format!("migration-{stamp}-{suffix}");
        suffix += 1;
    }
    let backup_root = backups.join(&backup_name);
    fs::create_dir_all(&backup_root)
        .map_err(|e| format!("Não foi possível criar a pasta de backup: {e}"))?;
    let files = [
        (
            legacy_dir.join("settings.json"),
            "legacy-settings.json",
            "settings.json",
            false,
        ),
        (
            legacy_dir.join("data").join("providers.json"),
            "legacy-data-providers.json",
            "data\\providers.json",
            true,
        ),
    ];
    let mut copied = Vec::new();
    let mut entries: Vec<MigrationBackupEntry> = Vec::new();
    let mut total = 0u64;
    for (source, manifest_name, label, is_providers) in files {
        if !source.is_file() {
            continue;
        }
        let data =
            fs::read(&source).map_err(|e| format!("Falha ao ler {label} para o backup: {e}"))?;
        // Se o providers.json legado tiver credencial, a copia e protegida por DPAPI.
        let mut stored_data = data.clone();
        let mut manifest_name = manifest_name.to_string();
        let mut protected_note = String::new();
        if is_providers && crate::backup::bytes_contain_secret_fields(&data) {
            stored_data = crate::backup::dpapi_protect_bytes(&data)
                .map_err(|e| format!("Falha ao proteger credenciais de {label} com DPAPI: {e}"))?;
            manifest_name = manifest_name.replace(".json", ".dpapi");
            protected_note = ", protegido por DPAPI".to_string();
        }
        let target = backup_root.join(&manifest_name);
        fs::write(&target, &stored_data)
            .map_err(|e| format!("Falha ao copiar {label} para o backup: {e}"))?;
        let copied_back =
            fs::read(&target).map_err(|e| format!("Falha ao conferir {label} no backup: {e}"))?;
        if copied_back != stored_data {
            return Err(format!("Cópia de backup incompleta para {label}."));
        }
        let bytes = stored_data.len() as u64;
        let hash = sha256_hex(&stored_data);
        total += bytes;
        copied.push(format!("{label} ({bytes} B{protected_note})"));
        entries.push(MigrationBackupEntry {
            name: manifest_name,
            source: label.to_string(),
            bytes,
            sha256: hash,
        });
    }
    if entries.is_empty() {
        let _ = fs::remove_dir_all(&backup_root);
        return Err("Nenhum arquivo da versão anterior foi encontrado para o backup.".to_string());
    }
    let manifest = MigrationBackupManifest {
        created_at: settings::format_iso_utc(settings::now_ms()),
        source_version: "1.0.1.10".to_string(),
        files: entries,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Falha ao preparar o manifesto do backup: {e}"))?;
    fs::write(backup_root.join("manifest.json"), manifest_json.as_bytes())
        .map_err(|e| format!("Falha ao gravar o manifesto do backup: {e}"))?;
    // Nunca considerar o backup concluido sem conferir o conteudo e os hashes.
    if let Err(error) = verify_migration_backup(&backup_root) {
        let _ = fs::remove_dir_all(&backup_root);
        return Err(format!("Backup incompleto: {error}"));
    }
    mark_migration_backup_completed(root)?;
    Ok(format!(
        "Backup somente leitura da versão anterior criado em backups/{backup_name} com integridade SHA-256 conferida: {} ({} B no total).",
        copied.join(", "),
        total
    ))
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn test_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zentra-splash-test-{}-{}-{}",
            name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake_ui() -> Result<String, String> {
        Ok("index.html presente (100 B) e 2 recurso(s) da interface conferido(s)".to_string())
    }

    fn completed_general(last_seen: &str) -> GeneralSettings {
        let mut general = GeneralSettings::default();
        general.onboarding_completed = true;
        general.terms_accepted_version = TERMS_VERSION.to_string();
        general.last_seen_version = last_seen.to_string();
        general
    }

    fn legacy_fixture(base: &Path) -> PathBuf {
        let legacy = base.join("legacy");
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(legacy.join("settings.json"), b"{\"language\":\"pt-BR\"}").unwrap();
        fs::write(
            legacy.join("data").join("providers.json"),
            b"{\"providers\":[]}",
        )
        .unwrap();
        legacy
    }

    fn migration_backup_dirs(root: &Path) -> usize {
        fs::read_dir(settings::backups_dir(root))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.is_dir()
                            && path
                                .file_name()
                                .map(|name| name.to_string_lossy().starts_with("migration-"))
                                .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    #[test]
    fn preview_and_skip_flags_are_parsed() {
        let args = vec!["zentra.exe".to_string(), "--preview-splash=new".to_string()];
        assert_eq!(preview_kind_from(&args, None).as_deref(), Some("new"));
        let args = vec![
            "zentra.exe".to_string(),
            "--preview-splash".to_string(),
            "migration".to_string(),
        ];
        assert_eq!(preview_kind_from(&args, None).as_deref(), Some("migration"));
        let args = vec![
            "zentra.exe".to_string(),
            "--preview-splash=update".to_string(),
        ];
        assert_eq!(
            preview_kind_from(&args, Some("new")).as_deref(),
            Some("update")
        );
        let none: Vec<String> = vec!["zentra.exe".to_string()];
        assert_eq!(preview_kind_from(&none, None), None);
        assert_eq!(preview_kind_from(&none, Some("invalido")), None);
        assert_eq!(
            preview_kind_from(&none, Some("update")).as_deref(),
            Some("update")
        );
        assert!(skip_splash_from(
            &vec!["z".into(), "--skip-splash".into()],
            None
        ));
        assert!(skip_splash_from(&none, Some("1")));
        assert!(!skip_splash_from(&none, Some("0")));
        assert!(!skip_splash_from(&none, None));
    }

    #[test]
    fn detects_new_update_migration_and_normal_contexts() {
        let base = test_root("detect");
        let empty_legacy = base.join("legacy-vazio");
        let legacy = base.join("legacy");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("settings.json"), b"{}").unwrap();

        let root_new = base.join("new");
        fs::create_dir_all(&root_new).unwrap();
        let ctx = detect_startup_context_at(&root_new, &empty_legacy, None, false);
        assert_eq!(ctx.kind, "new");
        assert_eq!(ctx.previous_version, None);
        assert!(!ctx.preview);

        let ctx = detect_startup_context_at(&root_new, &legacy, None, false);
        assert_eq!(ctx.kind, "migration");
        assert_eq!(
            ctx.migration_path.as_deref(),
            Some(legacy.display().to_string().as_str())
        );

        let root_update = base.join("update");
        fs::create_dir_all(&root_update).unwrap();
        settings::save_bundle_at(
            &root_update,
            &completed_general("1.9.0.0"),
            &AppearanceSettings::default(),
        )
        .unwrap();
        let ctx = detect_startup_context_at(&root_update, &empty_legacy, None, false);
        assert_eq!(ctx.kind, "update");
        assert_eq!(ctx.previous_version.as_deref(), Some("1.9.0.0"));

        let root_normal = base.join("normal");
        fs::create_dir_all(&root_normal).unwrap();
        settings::save_bundle_at(
            &root_normal,
            &completed_general(APP_VERSION),
            &AppearanceSettings::default(),
        )
        .unwrap();
        let ctx = detect_startup_context_at(&root_normal, &empty_legacy, None, false);
        assert_eq!(ctx.kind, "normal");
        assert_eq!(ctx.previous_version, None);

        // Novo usuario concluiu o onboarding (lastSeenVersion vazio) nao e atualizacao.
        let root_new_done = base.join("new-done");
        fs::create_dir_all(&root_new_done).unwrap();
        settings::save_bundle_at(
            &root_new_done,
            &completed_general(""),
            &AppearanceSettings::default(),
        )
        .unwrap();
        let ctx = detect_startup_context_at(&root_new_done, &legacy, None, false);
        assert_eq!(ctx.kind, "normal");

        // Previa forca o contexto e marca preview.
        let ctx = detect_startup_context_at(&root_new, &empty_legacy, Some("update"), true);
        assert_eq!(ctx.kind, "update");
        assert!(ctx.preview);
        assert!(ctx.skip);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn new_context_steps_create_defaults_and_verify_components() {
        let base = test_root("new-steps");
        let root = base.join("data");
        let legacy = base.join("legacy-vazio");

        let r = run_splash_step_at(&root, &legacy, "new", "prepare_environment", &fake_ui);
        assert_eq!(r.status, "ok");
        assert!(settings::settings_file(&root).is_file());
        assert!(settings::appearance_file(&root).is_file());
        let (general, warnings) = load_general_at(&root);
        assert!(warnings.is_empty());
        assert!(!general.onboarding_completed);

        let r = run_splash_step_at(&root, &legacy, "new", "verify_components", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        assert!(r.detail.contains("WebView2") || !cfg!(windows));
        assert!(r.detail.contains("index.html"));

        let r = run_splash_step_at(&root, &legacy, "new", "load_interface", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        assert!(r.detail.contains("Interface carregada"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn failed_step_reports_error_without_panicking() {
        let base = test_root("fail");
        let blocker = base.join("arquivo-bloqueador");
        fs::write(&blocker, b"x").unwrap();
        let root = blocker.join("subpasta");
        let legacy = base.join("legacy-vazio");
        let r = run_splash_step_at(&root, &legacy, "new", "prepare_environment", &fake_ui);
        assert_eq!(r.status, "failed");
        assert!(!r.message.is_empty());
        assert_eq!(r.status, "failed");

        let base2 = test_root("fail-dir");
        let root2 = base2.join("data");
        fs::create_dir_all(root2.join("settings.json")).unwrap();
        let r = run_splash_step_at(&root2, &legacy, "new", "prepare_environment", &fake_ui);
        assert_eq!(r.status, "failed");

        let r = run_splash_step_at(&root2, &legacy, "new", "etapa-inexistente", &fake_ui);
        assert_eq!(r.status, "failed");

        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&base2);
    }

    #[test]
    fn update_steps_apply_last_seen_and_log_when_diagnostics_enabled() {
        let base = test_root("update-steps");
        let root = base.join("data");
        let legacy = base.join("legacy-vazio");
        fs::create_dir_all(&root).unwrap();
        let mut general = completed_general("1.9.0.0");
        general.diagnostics_enabled = true;
        settings::save_bundle_at(&root, &general, &AppearanceSettings::default()).unwrap();

        let r1 = run_splash_step_at(&root, &legacy, "update", "check_previous_version", &fake_ui);
        assert_eq!(r1.status, "ok", "{}", r1.message);
        assert!(r1.detail.contains("1.9.0.0"));
        let r2 = run_splash_step_at(&root, &legacy, "update", "prepare_components", &fake_ui);
        assert_eq!(r2.status, "ok", "{}", r2.message);
        let r3 = run_splash_step_at(&root, &legacy, "update", "apply_updates", &fake_ui);
        assert_eq!(r3.status, "ok", "{}", r3.message);

        let (saved, warnings) = load_general_at(&root);
        assert!(warnings.is_empty());
        assert_eq!(saved.last_seen_version, app_version_base(APP_VERSION));
        assert!(saved.onboarding_completed);
        assert_eq!(saved.terms_accepted_version, TERMS_VERSION);
        assert_eq!(saved.schema_version, settings::SETTINGS_SCHEMA_VERSION);

        let log_path = settings::logs_dir(&root).join("diagnostics.log");
        let log = fs::read_to_string(&log_path).expect("log de diagnóstico");
        assert!(log.contains("update/check_previous_version"));
        assert!(log.contains("update/prepare_components"));
        assert!(log.contains("update/apply_updates"));
        assert!(log.contains("\"component\":\"splash\""));
        assert!(!log.contains(&root.display().to_string()));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn update_step_fails_on_corrupted_settings() {
        let base = test_root("update-corrupt");
        let root = base.join("data");
        let legacy = base.join("legacy-vazio");
        fs::create_dir_all(&root).unwrap();
        fs::write(settings::settings_file(&root), b"{ nao e json").unwrap();
        let r = run_splash_step_at(&root, &legacy, "update", "check_previous_version", &fake_ui);
        assert_eq!(r.status, "failed");
        let r = run_splash_step_at(&root, &legacy, "update", "prepare_components", &fake_ui);
        assert_eq!(r.status, "failed");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn migration_steps_backup_legacy_without_modifying_it() {
        let base = test_root("migration-steps");
        let root = base.join("data");
        let legacy = base.join("legacy");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(legacy.join("data")).unwrap();
        let legacy_settings =
            b"{\n  \"language\": \"pt-BR\",\n  \"lastVersion\": \"1.0.1.10\"\n}\n";
        let legacy_providers = b"{\n  \"providers\": [{\"name\": \"exemplo\"}]\n}\n";
        fs::write(legacy.join("settings.json"), legacy_settings).unwrap();
        fs::write(legacy.join("data").join("providers.json"), legacy_providers).unwrap();

        let mut general = GeneralSettings::default();
        general.diagnostics_enabled = true;
        settings::save_bundle_at(&root, &general, &AppearanceSettings::default()).unwrap();

        let r1 = run_splash_step_at(
            &root,
            &legacy,
            "migration",
            "verify_previous_install",
            &fake_ui,
        );
        assert_eq!(r1.status, "ok", "{}", r1.message);
        assert!(r1.detail.contains("settings.json"));
        assert!(r1.detail.contains("providers.json"));
        assert!(!r1.detail.contains("exemplo"));

        let r2 = run_splash_step_at(&root, &legacy, "migration", "prepare_components", &fake_ui);
        assert_eq!(r2.status, "ok", "{}", r2.message);

        let r3 = run_splash_step_at(&root, &legacy, "migration", "prepare_migration", &fake_ui);
        assert_eq!(r3.status, "ok", "{}", r3.message);

        // Legado intacto.
        assert_eq!(
            fs::read(legacy.join("settings.json")).unwrap(),
            legacy_settings
        );
        assert_eq!(
            fs::read(legacy.join("data").join("providers.json")).unwrap(),
            legacy_providers
        );

        // Backup criado com os dois arquivos e manifesto.
        let backups = settings::backups_dir(&root);
        let backup_dir = fs::read_dir(&backups)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .find(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .map(|n| n.to_string_lossy().starts_with("migration-"))
                        .unwrap_or(false)
            })
            .expect("pasta de backup da migracao");
        assert_eq!(
            fs::read(backup_dir.join("legacy-settings.json")).unwrap(),
            legacy_settings
        );
        assert_eq!(
            fs::read(backup_dir.join("legacy-data-providers.json")).unwrap(),
            legacy_providers
        );
        assert!(backup_dir.join("manifest.json").is_file());

        let log = fs::read_to_string(settings::logs_dir(&root).join("diagnostics.log")).unwrap();
        assert!(log.contains("migration/verify_previous_install"));
        assert!(log.contains("migration/prepare_migration"));
        assert!(!log.contains("exemplo"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn migration_backup_protects_legacy_providers_credentials_with_dpapi() {
        let base = test_root("migration-creds");
        let root = base.join("data");
        let legacy = base.join("legacy");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(legacy.join("settings.json"), b"{\"language\":\"pt-BR\"}").unwrap();
        let providers =
            b"{\"providers\":[{\"name\":\"exemplo\",\"apiKey\":\"valor-ficticio-nao-real\"}]}";
        fs::write(legacy.join("data").join("providers.json"), providers).unwrap();
        settings::save_bundle_at(
            &root,
            &GeneralSettings::default(),
            &AppearanceSettings::default(),
        )
        .unwrap();

        let _ = run_splash_step_at(
            &root,
            &legacy,
            "migration",
            "verify_previous_install",
            &fake_ui,
        );
        let _ = run_splash_step_at(&root, &legacy, "migration", "prepare_components", &fake_ui);
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_migration", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);

        let backups = settings::backups_dir(&root);
        let backup_dir = fs::read_dir(&backups)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .find(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .map(|n| n.to_string_lossy().starts_with("migration-"))
                        .unwrap_or(false)
            })
            .expect("pasta de backup da migracao");
        let protected_path = backup_dir.join("legacy-data-providers.dpapi");
        assert!(protected_path.is_file());
        assert!(!backup_dir.join("legacy-data-providers.json").exists());
        let raw = fs::read(&protected_path).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("valor-ficticio-nao-real"));
        let plain = crate::backup::dpapi_unprotect_bytes(&raw).unwrap();
        assert_eq!(plain, providers);
        assert!(verify_migration_backup(&backup_dir).is_ok());
        // Legado original permanece intacto.
        assert_eq!(
            fs::read(legacy.join("data").join("providers.json")).unwrap(),
            providers
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn migration_prepare_components_creates_defaults_in_empty_root() {
        let base = test_root("migration-empty");
        let root = base.join("data");
        let legacy = base.join("legacy-vazio");
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_components", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        assert!(settings::settings_file(&root).is_file());
        assert!(settings::appearance_file(&root).is_file());
        assert!(settings::backups_dir(&root).is_dir());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn update_context_requires_app_version_change_not_schema_or_config() {
        let base = test_root("update-rules");
        let empty = base.join("legacy-vazio");
        let root = base.join("data");
        fs::create_dir_all(&root).unwrap();
        let raw = format!(
            "{{\n  \"schemaVersion\": 0,\n  \"language\": \"en\",\n  \"onboardingCompleted\": true,\n  \"termsAcceptedVersion\": \"{}\",\n  \"lastSeenVersion\": \"{}\"\n}}\n",
            TERMS_VERSION, APP_VERSION
        );
        fs::write(settings::settings_file(&root), raw).unwrap();
        // Schema e configuracao diferentes, mas a versao do aplicativo e a mesma: uso normal.
        let ctx = detect_startup_context_at(&root, &empty, None, false);
        assert_eq!(ctx.kind, "normal");

        let mut general = completed_general("1.9.0.0");
        general.language = "en".to_string();
        settings::save_bundle_at(&root, &general, &AppearanceSettings::default()).unwrap();
        let ctx = detect_startup_context_at(&root, &empty, None, false);
        assert_eq!(ctx.kind, "update");
        assert_eq!(ctx.previous_version.as_deref(), Some("1.9.0.0"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn invalid_legacy_data_is_ignored_and_valid_legacy_wins_over_first_run() {
        let base = test_root("legacy-valid");
        let root = base.join("data");
        fs::create_dir_all(&root).unwrap();
        let legacy = base.join("legacy");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("settings.json"), b"{ nao e json").unwrap();
        let ctx = detect_startup_context_at(&root, &legacy, None, false);
        assert_eq!(ctx.kind, "new");

        fs::write(legacy.join("settings.json"), b"{\"language\":\"pt-BR\"}").unwrap();
        let ctx = detect_startup_context_at(&root, &legacy, None, false);
        assert_eq!(ctx.kind, "migration");
        assert_eq!(
            ctx.migration_path.as_deref(),
            Some(legacy.display().to_string().as_str())
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn migration_backup_is_idempotent_and_reuses_valid_backup() {
        let base = test_root("migration-idempotent");
        let root = base.join("data");
        fs::create_dir_all(&root).unwrap();
        let legacy = legacy_fixture(&base);
        settings::save_bundle_at(
            &root,
            &GeneralSettings::default(),
            &AppearanceSettings::default(),
        )
        .unwrap();

        let r = run_splash_step_at(
            &root,
            &legacy,
            "migration",
            "verify_previous_install",
            &fake_ui,
        );
        assert_eq!(r.status, "ok", "{}", r.message);
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_components", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_migration", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        assert_eq!(migration_backup_dirs(&root), 1);
        let (saved, _) = load_general_at(&root);
        assert!(saved.migration_backup_completed);

        // Segunda abertura: marcador presente, nenhum novo backup.
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_migration", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        assert_eq!(migration_backup_dirs(&root), 1);

        // Simula interrupcao depois de criar o backup e antes de gravar o marcador.
        let mut general = saved.clone();
        general.migration_backup_completed = false;
        settings::save_general_at(&root, &general).unwrap();
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_migration", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        assert_eq!(migration_backup_dirs(&root), 1);
        assert!(r.detail.contains("já existente"));
        let (saved, _) = load_general_at(&root);
        assert!(saved.migration_backup_completed);

        let backup_dir = fs::read_dir(settings::backups_dir(&root))
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.is_dir())
            .unwrap();
        let manifest_raw = fs::read_to_string(backup_dir.join("manifest.json")).unwrap();
        let manifest: MigrationBackupManifest = serde_json::from_str(&manifest_raw).unwrap();
        let entry = manifest
            .files
            .iter()
            .find(|entry| entry.name == "legacy-settings.json")
            .unwrap();
        assert_eq!(entry.sha256, sha256_hex(b"{\"language\":\"pt-BR\"}"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn incomplete_backup_does_not_mark_success() {
        let base = test_root("migration-incomplete");
        let root = base.join("data");
        fs::create_dir_all(&root).unwrap();
        let legacy = legacy_fixture(&base);
        settings::save_bundle_at(
            &root,
            &GeneralSettings::default(),
            &AppearanceSettings::default(),
        )
        .unwrap();
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_components", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);

        let backups = settings::backups_dir(&root);
        fs::remove_dir_all(&backups).unwrap();
        fs::write(&backups, b"bloqueio").unwrap();
        let r = run_splash_step_at(&root, &legacy, "migration", "prepare_migration", &fake_ui);
        assert_eq!(r.status, "failed");
        assert!(!r.message.is_empty());
        assert!(!r.message.contains("pasta de backup"));
        assert!(r.detail.contains("pasta de backup"));
        let (saved, _) = load_general_at(&root);
        assert!(!saved.migration_backup_completed);

        fs::remove_file(&backups).unwrap();
        let bad = base.join("bad-backup");
        fs::create_dir_all(&bad).unwrap();
        let content = b"{\"language\":\"pt-BR\"}";
        fs::write(bad.join("legacy-settings.json"), content).unwrap();
        let bad_manifest = format!(
            "{{\"createdAt\":\"2026-01-01T00:00:00Z\",\"sourceVersion\":\"1.0.1.10\",\"files\":[{{\"name\":\"legacy-settings.json\",\"source\":\"settings.json\",\"bytes\":{},\"sha256\":\"{}\"}}]}}",
            content.len(),
            "0".repeat(64)
        );
        fs::write(bad.join("manifest.json"), bad_manifest).unwrap();
        assert!(verify_migration_backup(&bad).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn update_does_not_backup_legacy_and_last_seen_only_after_success() {
        let base = test_root("update-rules-steps");
        let root = base.join("data");
        fs::create_dir_all(&root).unwrap();
        let legacy = legacy_fixture(&base);
        settings::save_bundle_at(
            &root,
            &completed_general("1.9.0.0"),
            &AppearanceSettings::default(),
        )
        .unwrap();
        fs::write(settings::appearance_file(&root), b"{ invalido").unwrap();
        let r = run_splash_step_at(&root, &legacy, "update", "check_previous_version", &fake_ui);
        assert_eq!(r.status, "ok", "{}", r.message);
        let r = run_splash_step_at(&root, &legacy, "update", "prepare_components", &fake_ui);
        assert_eq!(r.status, "failed");
        let (saved, _) = load_general_at(&root);
        assert_eq!(saved.last_seen_version, "1.9.0.0");

        settings::save_appearance_at(&root, &AppearanceSettings::default()).unwrap();
        for step in [
            "check_previous_version",
            "prepare_components",
            "apply_updates",
        ] {
            let r = run_splash_step_at(&root, &legacy, "update", step, &fake_ui);
            assert_eq!(r.status, "ok", "{}", r.message);
        }
        let (saved, _) = load_general_at(&root);
        assert_eq!(saved.last_seen_version, app_version_base(APP_VERSION));
        assert!(!saved.migration_backup_completed);
        assert_eq!(migration_backup_dirs(&root), 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn custom_data_dir_environment_is_respected() {
        let base = test_root("custom-dir");
        let custom = base.join("dados-custom");
        let previous = std::env::var("ZENTRA_DATA_DIR").ok();
        std::env::set_var("ZENTRA_DATA_DIR", &custom);
        let resolved = settings::data_dir();
        match previous {
            Some(value) => std::env::set_var("ZENTRA_DATA_DIR", value),
            None => std::env::remove_var("ZENTRA_DATA_DIR"),
        }
        assert_eq!(resolved, custom);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn preview_directories_are_isolated_in_temp() {
        let dir = preview_dir_for("migration");
        assert!(dir.starts_with(std::env::temp_dir()));
        assert_ne!(dir, onboarding::legacy_data_dir());
        let fixture = ensure_preview_fixture("migration");
        assert!(fixture.starts_with(std::env::temp_dir()));
        assert!(fixture
            .join("ZENTRA Manager API")
            .join("settings.json")
            .is_file());
        let _ = fs::remove_dir_all(&fixture);
    }

    #[test]
    fn gate_novidades_compara_base_numerica_antes_do_sufixo() {
        // Extracao da base numerica (4 componentes antes do primeiro "-").
        assert_eq!(app_version_base("2.1.1.0-teste.1"), "2.1.1.0");
        assert_eq!(app_version_base("2.1.1.0"), "2.1.1.0");
        assert_eq!(app_version_base("2.0.0.0"), "2.0.0.0");

        // Mesmo fundo numerico (2.1.1.0) com sufixo diferente nao dispara novidades.
        assert_eq!(
            app_version_base("2.1.1.0"),
            app_version_base(APP_VERSION),
            "nao deve disparar novidades quando o fundo numerico e igual"
        );
        // Fundo numerico diferente dispara novidades normalmente.
        assert_ne!(
            app_version_base("2.0.0.0"),
            app_version_base(APP_VERSION),
            "deve disparar novidades quando o fundo numerico e diferente"
        );
    }
}
