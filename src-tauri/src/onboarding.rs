//! Onboarding, termos 2.0, migracao da versao 1.x, novidades e pasta de dados.
//!
//! As flags de previa (`--preview-onboarding`, `--preview-whatsnew`,
//! `--preview-migration` ou `ZENTRA_ONBOARDING_PREVIEW=1`) existem apenas para
//! testes e usam uma pasta temporaria, nunca os dados reais do usuario.

use crate::settings::{
    self, data_dir, load_appearance_at, load_bundle_at, load_general_at, resolve_data_dir_at,
    save_bundle_at, write_data_location, AppearanceSettings, GeneralSettings, SettingsBundle,
    APP_VERSION, TERMS_VERSION,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ---------------------------------------------------------------------------
// Flags de previa (somente testes; documentadas no diario de desenvolvimento)
// ---------------------------------------------------------------------------

pub fn preview_mode_from(args: &[String], env_value: Option<&str>) -> Option<String> {
    let mut mode: Option<String> = None;
    for arg in args {
        match arg.as_str() {
            "--preview-onboarding" => mode = Some("onboarding".to_string()),
            "--preview-whatsnew" => mode = Some("whatsnew".to_string()),
            "--preview-migration" => mode = Some("migration".to_string()),
            _ => {}
        }
    }
    if mode.is_none() {
        if let Some(raw) = env_value {
            let value = raw.trim().to_lowercase();
            if !value.is_empty() && value != "0" && value != "false" {
                mode = Some(match value.as_str() {
                    "migration" | "migracao" => "migration".to_string(),
                    "whatsnew" | "whats-new" | "novidades" => "whatsnew".to_string(),
                    _ => "onboarding".to_string(),
                });
            }
        }
    }
    mode
}

pub fn preview_mode() -> Option<String> {
    // A previa do splash forca o contexto de arranque e tambem define a tela
    // seguinte (boas-vindas, migracao ou novidades) dentro da pasta temporaria.
    if let Some(kind) = crate::splash::preview_kind() {
        return Some(match kind.as_str() {
            "new" => "onboarding".to_string(),
            "update" => "whatsnew".to_string(),
            other => other.to_string(),
        });
    }
    let args: Vec<String> = std::env::args().collect();
    let env_value = std::env::var("ZENTRA_ONBOARDING_PREVIEW").ok();
    preview_mode_from(&args, env_value.as_deref())
}

/// Pasta temporaria por processo usada quando uma flag de previa esta ativa.
pub fn preview_data_dir() -> Option<PathBuf> {
    if let Some(kind) = crate::splash::preview_kind() {
        return Some(crate::splash::ensure_preview_fixture(&kind));
    }
    let mode = preview_mode()?;
    let dir = std::env::temp_dir()
        .join("zentra-onboarding-preview")
        .join(format!("{}-{}", mode, std::process::id()));
    let _ = fs::create_dir_all(&dir);
    Some(dir)
}

// ---------------------------------------------------------------------------
// Deteccao somente leitura dos dados da versao 1.0.1.10
// ---------------------------------------------------------------------------

pub fn legacy_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ZENTRA_LEGACY_DATA_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local).join("ZENTRA Manager API");
        }
    }
    PathBuf::from("ZENTRA Manager API")
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyInfo {
    pub detected: bool,
    pub path: String,
    pub items: Vec<String>,
}

fn is_valid_legacy_json(path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&raw).is_ok()
}

pub fn detect_legacy_at(root: &Path) -> LegacyInfo {
    let mut items = Vec::new();
    if is_valid_legacy_json(&root.join("settings.json")) {
        items.push("settings.json".to_string());
    }
    if is_valid_legacy_json(&root.join("data").join("providers.json")) {
        items.push("data\\providers.json".to_string());
    }
    LegacyInfo {
        detected: !items.is_empty(),
        path: root.display().to_string(),
        items,
    }
}

fn no_legacy() -> LegacyInfo {
    LegacyInfo {
        detected: false,
        path: String::new(),
        items: Vec::new(),
    }
}

fn synthetic_migration_info(preview_root: &Path) -> LegacyInfo {
    LegacyInfo {
        detected: true,
        path: preview_root
            .join("ZENTRA Manager API")
            .display()
            .to_string(),
        items: vec![
            "settings.json".to_string(),
            "data\\providers.json".to_string(),
        ],
    }
}

// ---------------------------------------------------------------------------
// Estado do onboarding
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingState {
    pub app_version: String,
    pub terms_version: String,
    pub terms_accepted: bool,
    pub onboarding_completed: bool,
    pub last_seen_version: String,
    pub whats_new_disabled: bool,
    pub legacy_detected: bool,
    pub legacy_path: String,
    pub legacy_items: Vec<String>,
    pub preview_mode: String,
    pub preview: bool,
    pub data_dir: String,
}

pub fn make_state(
    general: &GeneralSettings,
    root: &Path,
    legacy: LegacyInfo,
    preview_mode: Option<&str>,
) -> OnboardingState {
    let terms_accepted = general.terms_accepted_version == TERMS_VERSION;
    OnboardingState {
        app_version: APP_VERSION.to_string(),
        terms_version: TERMS_VERSION.to_string(),
        terms_accepted,
        onboarding_completed: general.onboarding_completed,
        last_seen_version: general.last_seen_version.clone(),
        whats_new_disabled: general.whats_new_disabled,
        legacy_detected: legacy.detected,
        legacy_path: legacy.path,
        legacy_items: legacy.items,
        preview_mode: preview_mode.unwrap_or("").to_string(),
        preview: preview_mode.is_some(),
        data_dir: root.display().to_string(),
    }
}

#[tauri::command]
pub fn onboarding_state() -> OnboardingState {
    let root = data_dir();
    let (general, _) = load_general_at(&root);
    let preview = preview_mode();
    let legacy = match preview.as_deref() {
        Some("migration") => synthetic_migration_info(&root),
        Some(_) => no_legacy(),
        None => detect_legacy_at(&legacy_data_dir()),
    };
    make_state(&general, &root, legacy, preview.as_deref())
}

// ---------------------------------------------------------------------------
// Aplicacao das escolhas da personalizacao
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingApplyRequest {
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    #[serde(default)]
    pub data_dir: Option<String>,
    #[serde(default)]
    pub startup_with_windows: bool,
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

fn validate_target_dir(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Informe uma pasta de dados válida.".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err("A pasta de dados deve usar um caminho absoluto.".to_string());
    }
    settings::ensure_writable_dir(&path)
        .map_err(|e| format!("Não foi possível usar a pasta escolhida: {e}"))?;
    Ok(path)
}

/// Salva as escolhas do onboarding. Nao altera o registro do Windows; essa
/// parte fica no comando para que os testes de unidade nao toquem o sistema.
pub fn apply_onboarding_at(
    request: &OnboardingApplyRequest,
    config_root: &Path,
    current_root: &Path,
    preview: bool,
) -> Result<(SettingsBundle, PathBuf), String> {
    let general = request.general.validate()?;
    if !general.onboarding_completed {
        return Err("O onboarding só pode ser concluído com a etapa final confirmada.".to_string());
    }
    if general.terms_accepted_version != TERMS_VERSION {
        return Err("Aceite os termos de uso da versão atual antes de concluir.".to_string());
    }
    let appearance = request.appearance.validate()?;

    let requested = request
        .data_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut target = current_root.to_path_buf();
    let mut pointer_change: Option<Option<PathBuf>> = None;

    if let Some(new_dir) = requested {
        if !preview {
            let new_path = validate_target_dir(new_dir)?;
            if normalize_dir(&new_path) != normalize_dir(current_root) {
                target = new_path;
                let pointer = if normalize_dir(&target) == normalize_dir(config_root) {
                    None
                } else {
                    Some(target.clone())
                };
                pointer_change = Some(pointer);
            }
        }
    }

    let bundle = save_bundle_at(&target, &general, &appearance)?;
    if let Some(change) = pointer_change {
        write_data_location(config_root, change.as_deref())?;
        let _ = resolve_data_dir_at(config_root);
    }
    Ok((bundle, target))
}

#[tauri::command]
pub fn onboarding_apply(request: OnboardingApplyRequest) -> Result<SettingsBundle, String> {
    let preview = preview_mode().is_some();
    let config_root = settings::config_dir();
    let current_root = data_dir();
    let (bundle, target) = apply_onboarding_at(&request, &config_root, &current_root, preview)?;
    if preview {
        return Ok(bundle);
    }
    let startup = settings::startup_status();
    if startup.supported && startup.ui_registered != request.startup_with_windows {
        settings::set_ui_startup(request.startup_with_windows)?;
    }
    Ok(load_bundle_at(&target))
}

// ---------------------------------------------------------------------------
// Troca de pasta de dados depois do onboarding (Configuracoes > Geral)
// ---------------------------------------------------------------------------

/// Leva as preferencias atuais para a nova pasta e atualiza o ponteiro.
/// Nao move backups, logs nem outros arquivos: apenas settings/appearance.
pub fn change_data_folder_at(
    new_dir: &str,
    config_root: &Path,
    current_root: &Path,
    preview: bool,
) -> Result<(SettingsBundle, PathBuf), String> {
    if preview {
        return Err("Alterar a pasta de dados não está disponível no modo de prévia.".to_string());
    }
    let target = validate_target_dir(new_dir)?;
    if normalize_dir(&target) == normalize_dir(current_root) {
        return Ok((load_bundle_at(current_root), current_root.to_path_buf()));
    }
    let (general, _) = load_general_at(current_root);
    let (appearance, _) = settings::load_appearance_at(current_root);
    let bundle = save_bundle_at(&target, &general, &appearance)?;
    let pointer = if normalize_dir(&target) == normalize_dir(config_root) {
        None
    } else {
        Some(target.clone())
    };
    write_data_location(config_root, pointer.as_deref())?;
    Ok((bundle, target))
}

#[tauri::command]
pub fn data_folder_set(path: String) -> Result<SettingsBundle, String> {
    if let Ok(dir) = std::env::var("ZENTRA_DATA_DIR") {
        if !dir.trim().is_empty() {
            return Err(
                "A pasta de dados foi definida por este ambiente e não pode ser alterada aqui."
                    .to_string(),
            );
        }
    }
    let preview = preview_mode().is_some();
    let config_root = settings::config_dir();
    let current_root = data_dir();
    let (_, target) = change_data_folder_at(&path, &config_root, &current_root, preview)?;
    Ok(load_bundle_at(&target))
}

// ---------------------------------------------------------------------------
// Novidades
// ---------------------------------------------------------------------------

pub fn dismiss_whats_new_at(root: &Path, disabled: bool) -> Result<SettingsBundle, String> {
    let (mut general, _) = load_general_at(root);
    general.last_seen_version = APP_VERSION.to_string();
    general.whats_new_disabled = disabled;
    let (appearance, _) = settings::load_appearance_at(root);
    save_bundle_at(root, &general, &appearance)
}

#[tauri::command]
pub fn whats_new_dismiss(disabled: bool) -> Result<SettingsBundle, String> {
    dismiss_whats_new_at(&data_dir(), disabled)
}

/// Define se o onboarding esta concluido, sem apagar nenhum dado do usuario.
/// Usado pelo botao "Rever introducao" em Configuracoes > Geral.
pub fn set_onboarding_completed_at(root: &Path, completed: bool) -> Result<SettingsBundle, String> {
    let (mut general, _) = load_general_at(root);
    general.onboarding_completed = completed;
    let appearance = load_appearance_at(root).0;
    save_bundle_at(root, &general, &appearance)
}

#[tauri::command]
pub fn onboarding_set_completed(completed: bool) -> Result<SettingsBundle, String> {
    set_onboarding_completed_at(&data_dir(), completed)
}

// ---------------------------------------------------------------------------
// Seletor nativo de pasta
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn pick_folder_native(initial: Option<&str>) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let escaped = initial
        .unwrap_or("")
        .replace(['\r', '\n'], "")
        .replace('\'', "''");
    let script = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
         Add-Type -AssemblyName System.Windows.Forms | Out-Null; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = 'Escolha a pasta de dados do ZENTRA Control Center'; \
         $d.ShowNewFolderButton = $true; \
         $inicial = '{escaped}'; \
         if ($inicial -ne '' -and (Test-Path -LiteralPath $inicial)) {{ $d.SelectedPath = $inicial }}; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write($d.SelectedPath) }}"
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-STA",
        "-WindowStyle",
        "Hidden",
        "-Command",
        &script,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = cmd
        .output()
        .map_err(|e| format!("Não foi possível abrir o seletor de pasta: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "O seletor de pasta foi encerrado com erro.".to_string()
        } else {
            format!("Falha no seletor de pasta: {err}")
        });
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

#[cfg(not(windows))]
pub fn pick_folder_native(_initial: Option<&str>) -> Result<Option<String>, String> {
    Err("O seletor de pasta está disponível apenas no Windows.".to_string())
}

#[tauri::command]
pub fn pick_data_folder(initial: Option<String>) -> Result<Option<String>, String> {
    pick_folder_native(initial.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{load_appearance_at, load_general_at, now_ms, TERMS_VERSION};

    fn test_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zentra-onboarding-test-{}-{}-{}",
            name,
            std::process::id(),
            now_ms()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn completed_general() -> GeneralSettings {
        let mut general = GeneralSettings::default();
        general.onboarding_completed = true;
        general.terms_accepted_version = TERMS_VERSION.to_string();
        general
    }

    #[test]
    fn preview_mode_parses_flags_and_env() {
        let args = vec!["zentra.exe".to_string(), "--preview-migration".to_string()];
        assert_eq!(preview_mode_from(&args, None).as_deref(), Some("migration"));
        let args = vec!["zentra.exe".to_string(), "--preview-whatsnew".to_string()];
        assert_eq!(
            preview_mode_from(&args, Some("onboarding")).as_deref(),
            Some("whatsnew")
        );
        let none: Vec<String> = vec!["zentra.exe".to_string()];
        assert_eq!(preview_mode_from(&none, None), None);
        assert_eq!(preview_mode_from(&none, Some("0")), None);
        assert_eq!(
            preview_mode_from(&none, Some("1")).as_deref(),
            Some("onboarding")
        );
    }

    #[test]
    fn legacy_detection_is_read_only_and_requires_known_files() {
        let root = test_root("legacy");
        assert!(!detect_legacy_at(&root).detected);
        fs::write(root.join("settings.json"), b"{}").unwrap();
        let info = detect_legacy_at(&root);
        assert!(info.detected);
        assert_eq!(info.items, vec!["settings.json".to_string()]);
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data").join("providers.json"), b"{}").unwrap();
        let info = detect_legacy_at(&root);
        assert_eq!(info.items.len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_requires_terms_and_completion() {
        let base = test_root("apply-guard");
        let config = base.join("config");
        let current = base.join("current");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&current).unwrap();
        let request = OnboardingApplyRequest {
            general: GeneralSettings::default(),
            appearance: AppearanceSettings::default(),
            data_dir: None,
            startup_with_windows: false,
        };
        assert!(apply_onboarding_at(&request, &config, &current, false).is_err());
        let mut general = completed_general();
        general.terms_accepted_version = "antiga".to_string();
        let request = OnboardingApplyRequest {
            general,
            appearance: AppearanceSettings::default(),
            data_dir: None,
            startup_with_windows: false,
        };
        assert!(apply_onboarding_at(&request, &config, &current, false).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_saves_preferences_to_current_folder_without_pointer() {
        let base = test_root("apply-current");
        let config = base.join("config");
        let current = base.join("current");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&current).unwrap();
        let mut general = completed_general();
        general.language = "en".to_string();
        let request = OnboardingApplyRequest {
            general,
            appearance: AppearanceSettings::default(),
            data_dir: None,
            startup_with_windows: false,
        };
        let (bundle, target) =
            apply_onboarding_at(&request, &config, &current, false).expect("apply");
        assert_eq!(target, current);
        assert_eq!(bundle.general.language, "en");
        let (reloaded, warnings) = load_general_at(&current);
        assert!(warnings.is_empty());
        assert!(reloaded.onboarding_completed);
        assert_eq!(reloaded.terms_accepted_version, TERMS_VERSION);
        assert!(!settings::data_location_file(&config).exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_custom_folder_writes_pointer_and_can_reset_to_default() {
        let base = test_root("apply-custom");
        let config = base.join("config");
        let current = base.join("current");
        let custom = base.join("custom-data");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&current).unwrap();
        let mut general = completed_general();
        general.language = "en".to_string();
        let request = OnboardingApplyRequest {
            general,
            appearance: AppearanceSettings::default(),
            data_dir: Some(custom.display().to_string()),
            startup_with_windows: false,
        };
        let (bundle, target) =
            apply_onboarding_at(&request, &config, &current, false).expect("apply");
        assert_eq!(target, custom);
        assert_eq!(bundle.general.language, "en");
        assert_eq!(resolve_data_dir_at(&config), custom);
        let (saved, _) = load_general_at(&custom);
        assert!(saved.onboarding_completed);
        let (_, appearance_warnings) = load_appearance_at(&custom);
        assert!(appearance_warnings.is_empty());

        // Escolher a propria pasta de configuracao remove o ponteiro.
        let mut general2 = completed_general();
        general2.language = "pt-BR".to_string();
        let request2 = OnboardingApplyRequest {
            general: general2,
            appearance: AppearanceSettings::default(),
            data_dir: Some(config.display().to_string()),
            startup_with_windows: false,
        };
        let (_, target2) = apply_onboarding_at(&request2, &config, &custom, false).expect("reset");
        assert_eq!(target2, config);
        assert_eq!(resolve_data_dir_at(&config), config);
        assert!(!settings::data_location_file(&config).exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn preview_apply_ignores_custom_folder_and_never_writes_pointer() {
        let base = test_root("preview-apply");
        let config = base.join("config");
        let current = base.join("preview-temp");
        let custom = base.join("nao-usar");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&current).unwrap();
        let request = OnboardingApplyRequest {
            general: completed_general(),
            appearance: AppearanceSettings::default(),
            data_dir: Some(custom.display().to_string()),
            startup_with_windows: true,
        };
        let (_, target) = apply_onboarding_at(&request, &config, &current, true).expect("preview");
        assert_eq!(target, current);
        assert!(!custom.exists());
        assert!(!settings::data_location_file(&config).exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn dismiss_whats_new_records_version_and_checkbox() {
        let root = test_root("whatsnew");
        let mut general = completed_general();
        general.last_seen_version = String::new();
        general.whats_new_disabled = false;
        save_bundle_at(&root, &general, &AppearanceSettings::default()).expect("save");
        let bundle = dismiss_whats_new_at(&root, true).expect("dismiss");
        assert_eq!(bundle.general.last_seen_version, APP_VERSION);
        assert!(bundle.general.whats_new_disabled);
        let (reloaded, _) = load_general_at(&root);
        assert_eq!(reloaded.last_seen_version, APP_VERSION);
        assert!(reloaded.whats_new_disabled);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn state_reports_terms_and_migration_flags() {
        let root = PathBuf::from(r"C:\dados");
        let mut general = GeneralSettings::default();
        general.terms_accepted_version = TERMS_VERSION.to_string();
        let legacy = LegacyInfo {
            detected: true,
            path: r"C:\legado".to_string(),
            items: vec!["settings.json".to_string()],
        };
        let state = make_state(&general, &root, legacy, Some("migration"));
        assert!(state.terms_accepted);
        assert!(!state.onboarding_completed);
        assert!(state.legacy_detected);
        assert!(state.preview);
        assert_eq!(state.preview_mode, "migration");
        assert_eq!(state.terms_version, TERMS_VERSION);
        assert_eq!(state.app_version, APP_VERSION);
    }

    #[test]
    fn change_data_folder_carries_preferences_and_updates_pointer() {
        let base = test_root("change-folder");
        let config = base.join("config");
        let current = base.join("current");
        let target = base.join("nova-pasta");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&current).unwrap();
        let mut general = completed_general();
        general.language = "en".to_string();
        save_bundle_at(&current, &general, &AppearanceSettings::default()).expect("save current");

        let (bundle, new_root) =
            change_data_folder_at(&target.display().to_string(), &config, &current, false)
                .expect("change");
        assert_eq!(new_root, target);
        assert_eq!(bundle.general.language, "en");
        assert!(bundle.general.onboarding_completed);
        assert_eq!(resolve_data_dir_at(&config), target);
        let (saved, _) = load_general_at(&target);
        assert_eq!(saved.language, "en");

        // Trocar para a propria pasta equivale a resetar o ponteiro para o padrao.
        let (_, reset_root) =
            change_data_folder_at(&config.display().to_string(), &config, &target, false)
                .expect("reset");
        assert_eq!(reset_root, config);
        assert_eq!(resolve_data_dir_at(&config), config);
        assert!(!settings::data_location_file(&config).exists());

        // Preview nunca altera pasta nem ponteiro.
        assert!(
            change_data_folder_at(&target.display().to_string(), &config, &config, true).is_err()
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn set_onboarding_completed_roundtrip() {
        let root = test_root("set-completed");
        // Estado inicial: nao concluido (default).
        let (initial, _) = load_general_at(&root);
        assert!(!initial.onboarding_completed);

        // Define como concluido e verifica.
        set_onboarding_completed_at(&root, true).expect("set true");
        let (after_true, _) = load_general_at(&root);
        assert!(after_true.onboarding_completed);

        // Define como nao concluido e verifica.
        set_onboarding_completed_at(&root, false).expect("set false");
        let (after_false, _) = load_general_at(&root);
        assert!(!after_false.onboarding_completed);

        // Volta para concluido e verifica.
        set_onboarding_completed_at(&root, true).expect("set true again");
        let (after_true_again, _) = load_general_at(&root);
        assert!(after_true_again.onboarding_completed);

        let _ = fs::remove_dir_all(&root);
    }
}
