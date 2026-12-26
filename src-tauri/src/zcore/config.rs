//! Configuracao estatica do ZENTRA Core (zcore).
//!
//! Fonte padrao: `<pasta de dados>/core.json` (D7). Overrides explicitos por
//! variaveis `ZENTRA_CORE_*` tem precedencia: env > arquivo > default.
//! Nada aqui sobe servidor nem abre porta; apenas le a configuracao e valida.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const CORE_CONFIG_FILE: &str = "core.json";
pub const DEFAULT_CORE_PORT: u16 = 8765;
pub const DEFAULT_CORE_BIND: &str = "loopback4";

/// Configuracao do Core MVP. Default seguro: desligado, loopback IPv4, porta 8765 (D1/D8).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CoreConfig {
    pub enabled: bool,
    pub port: u16,
    pub bind: String,
    pub allow_non_loopback: bool,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_CORE_PORT,
            bind: DEFAULT_CORE_BIND.to_string(),
            allow_non_loopback: false,
        }
    }
}

impl CoreConfig {
    /// Rejeita porta fora de 1..=65535 e bind vazio.
    pub fn validate(&self) -> Result<(), String> {
        validate_port(self.port as u32)?;
        if self.bind.trim().is_empty() {
            return Err(
                "bind vazio: use \"loopback4\", \"loopback6\" ou um IP literal.".to_string(),
            );
        }
        Ok(())
    }
}

/// Valida uma porta crua (inteiro sem sinal) no intervalo 1..=65535.
/// Usada no parse de `ZENTRA_CORE_PORT` e por `CoreConfig::validate`.
pub fn validate_port(raw: u32) -> Result<u16, String> {
    if (1..=65535).contains(&raw) {
        Ok(raw as u16)
    } else {
        Err(format!(
            "porta do Core fora do intervalo permitido (1..=65535): {raw}."
        ))
    }
}

fn strip_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "sim" => Some(true),
        "0" | "false" | "no" | "off" | "nao" | "não" => Some(false),
        _ => None,
    }
}

/// Le `<data_dir>/core.json` (se existir), tolerando BOM UTF-8, e aplica os
/// overrides de ambiente `ZENTRA_CORE_ENABLED`, `ZENTRA_CORE_PORT`,
/// `ZENTRA_CORE_BIND` e `ZENTRA_CORE_ALLOW_NON_LOOPBACK`.
/// Nunca entra em panico: arquivo invalido ou env invalido gera aviso e o valor
/// anterior (arquivo ou default) e mantido.
pub fn load_core_config(data_dir: &Path) -> (CoreConfig, Vec<String>) {
    load_core_config_with_env(data_dir, |key| std::env::var(key).ok())
}

/// Grava `enabled` em `<data_dir>/core.json` mantendo os demais campos
/// (escrita atomica). Cria o arquivo se nao existir. `enabled` e a politica de
/// auto-start: vale para a proxima abertura do aplicativo.
pub fn save_enabled(data_dir: &Path, enabled: bool) -> Result<(), String> {
    let (mut config, _warnings) = load_core_config(data_dir);
    config.enabled = enabled;
    let json = serde_json::to_string_pretty(&config)
        .map_err(|_| "Falha ao preparar core.json.".to_string())?;
    crate::settings::atomic_write(&data_dir.join(CORE_CONFIG_FILE), json.as_bytes())
}

fn load_core_config_with_env<F>(data_dir: &Path, get_env: F) -> (CoreConfig, Vec<String>)
where
    F: Fn(&str) -> Option<String>,
{
    let mut warnings = Vec::new();
    let mut config = CoreConfig::default();
    let path = data_dir.join(CORE_CONFIG_FILE);
    if let Ok(raw) = fs::read_to_string(&path) {
        match serde_json::from_str::<CoreConfig>(strip_bom(&raw)) {
            Ok(parsed) => match parsed.validate() {
                Ok(()) => config = parsed,
                Err(e) => {
                    warnings.push(format!("core.json inválido: {e} Valores padrão aplicados."));
                }
            },
            Err(e) => {
                warnings.push(format!(
                    "core.json não pôde ser lido: {e}. Valores padrão aplicados."
                ));
            }
        }
    }
    apply_env_overrides(&mut config, &get_env, &mut warnings);
    (config, warnings)
}

fn apply_env_overrides<F>(config: &mut CoreConfig, get_env: &F, warnings: &mut Vec<String>)
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(raw) = get_env("ZENTRA_CORE_ENABLED") {
        match parse_bool(&raw) {
            Some(value) => config.enabled = value,
            None => warnings.push(
                "ZENTRA_CORE_ENABLED inválido: use 1/0, true/false ou sim/não. Valor anterior mantido."
                    .to_string(),
            ),
        }
    }
    if let Some(raw) = get_env("ZENTRA_CORE_PORT") {
        match raw.trim().parse::<u32>() {
            Ok(value) => match validate_port(value) {
                Ok(port) => config.port = port,
                Err(e) => warnings.push(format!(
                    "ZENTRA_CORE_PORT inválido: {e} Valor anterior mantido."
                )),
            },
            Err(_) => warnings.push(
                "ZENTRA_CORE_PORT inválido: use um número entre 1 e 65535. Valor anterior mantido."
                    .to_string(),
            ),
        }
    }
    if let Some(raw) = get_env("ZENTRA_CORE_BIND") {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            warnings.push("ZENTRA_CORE_BIND vazio; valor anterior mantido.".to_string());
        } else {
            config.bind = trimmed.to_string();
        }
    }
    if let Some(raw) = get_env("ZENTRA_CORE_ALLOW_NON_LOOPBACK") {
        match parse_bool(&raw) {
            Some(value) => config.allow_non_loopback = value,
            None => warnings.push(
                "ZENTRA_CORE_ALLOW_NON_LOOPBACK inválido: use 1/0, true/false ou sim/não. Valor anterior mantido."
                    .to_string(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "zentra-zcore-config-{}-{}-{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn defaults_without_file() {
        let dir = test_dir("defaults");
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert_eq!(config, CoreConfig::default());
        assert!(warnings.is_empty());
        assert!(!config.enabled);
        assert_eq!(config.port, 8765);
        assert_eq!(config.bind, "loopback4");
        assert!(!config.allow_non_loopback);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_core_json_file() {
        let dir = test_dir("file");
        fs::write(
            dir.join(CORE_CONFIG_FILE),
            br#"{"enabled":true,"port":9000,"bind":"loopback6"}"#,
        )
        .unwrap();
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert!(warnings.is_empty());
        assert!(config.enabled);
        assert_eq!(config.port, 9000);
        assert_eq!(config.bind, "loopback6");
        assert!(!config.allow_non_loopback);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tolerates_utf8_bom() {
        let dir = test_dir("bom");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(br#"{"port":9100,"bind":"127.0.0.1"}"#);
        fs::write(dir.join(CORE_CONFIG_FILE), bytes).unwrap();
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert!(warnings.is_empty());
        assert_eq!(config.port, 9100);
        assert_eq!(config.bind, "127.0.0.1");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_overrides_file_and_defaults() {
        let dir = test_dir("precedence");
        fs::write(
            dir.join(CORE_CONFIG_FILE),
            br#"{"enabled":false,"port":9000,"bind":"loopback4"}"#,
        )
        .unwrap();
        let env = |key: &str| match key {
            "ZENTRA_CORE_ENABLED" => Some("true".to_string()),
            "ZENTRA_CORE_PORT" => Some("9200".to_string()),
            "ZENTRA_CORE_BIND" => Some("127.0.0.1".to_string()),
            "ZENTRA_CORE_ALLOW_NON_LOOPBACK" => Some("1".to_string()),
            _ => None,
        };
        let (config, warnings) = load_core_config_with_env(&dir, env);
        assert!(warnings.is_empty());
        assert!(config.enabled);
        assert_eq!(config.port, 9200);
        assert_eq!(config.bind, "127.0.0.1");
        assert!(config.allow_non_loopback);

        // Sem arquivo: env vence o default.
        let empty = test_dir("precedence-empty");
        let (config, warnings) = load_core_config_with_env(&empty, |key| {
            if key == "ZENTRA_CORE_PORT" {
                Some("9300".to_string())
            } else {
                None
            }
        });
        assert!(warnings.is_empty());
        assert_eq!(config.port, 9300);
        assert_eq!(config.bind, "loopback4");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn invalid_json_falls_back_to_defaults_with_warning() {
        let dir = test_dir("corrupt");
        fs::write(dir.join(CORE_CONFIG_FILE), b"{ nao e json").unwrap();
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert_eq!(config, CoreConfig::default());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("core.json"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_env_values_are_ignored_with_warning() {
        let dir = test_dir("bad-env");
        fs::write(
            dir.join(CORE_CONFIG_FILE),
            br#"{"enabled":true,"port":9000,"bind":"loopback6"}"#,
        )
        .unwrap();
        let env = |key: &str| match key {
            "ZENTRA_CORE_ENABLED" => Some("talvez".to_string()),
            "ZENTRA_CORE_PORT" => Some("70000".to_string()),
            "ZENTRA_CORE_BIND" => Some("   ".to_string()),
            "ZENTRA_CORE_ALLOW_NON_LOOPBACK" => Some("2".to_string()),
            _ => None,
        };
        let (config, warnings) = load_core_config_with_env(&dir, env);
        assert_eq!(warnings.len(), 4);
        assert!(config.enabled);
        assert_eq!(config.port, 9000);
        assert_eq!(config.bind, "loopback6");
        assert!(!config.allow_non_loopback);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_port_0_and_65536() {
        assert!(validate_port(0).is_err());
        assert!(validate_port(65536).is_err());
        assert_eq!(validate_port(1).unwrap(), 1);
        assert_eq!(validate_port(65535).unwrap(), 65535);
        let zero = CoreConfig {
            port: 0,
            ..CoreConfig::default()
        };
        assert!(zero.validate().is_err());

        // u16 nao representa 65536: no arquivo, o JSON inteiro cai em defaults com aviso.
        let dir = test_dir("port-65536");
        fs::write(dir.join(CORE_CONFIG_FILE), br#"{"port":65536}"#).unwrap();
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert_eq!(config.port, 8765);
        assert_eq!(warnings.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_enabled_persists_to_config() {
        let dir = test_dir("save-enabled");
        save_enabled(&dir, true).expect("gravar enabled=true");
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert!(warnings.is_empty());
        assert!(config.enabled);
        assert_eq!(config.port, DEFAULT_CORE_PORT, "demais campos preservados");
        save_enabled(&dir, false).expect("gravar enabled=false");
        let (config, _) = load_core_config_with_env(&dir, |_| None);
        assert!(!config.enabled);
        // Preserva campos ja gravados no arquivo.
        fs::write(
            dir.join(CORE_CONFIG_FILE),
            br#"{"enabled":false,"port":9010,"bind":"127.0.0.1"}"#,
        )
        .unwrap();
        save_enabled(&dir, true).expect("gravar sobre arquivo existente");
        let (config, _) = load_core_config_with_env(&dir, |_| None);
        assert!(config.enabled);
        assert_eq!(config.port, 9010);
        assert_eq!(config.bind, "127.0.0.1");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_empty_bind() {
        let config = CoreConfig {
            bind: "  ".to_string(),
            ..CoreConfig::default()
        };
        assert!(config.validate().is_err());
        let dir = test_dir("empty-bind");
        fs::write(dir.join(CORE_CONFIG_FILE), br#"{"bind":""}"#).unwrap();
        let (config, warnings) = load_core_config_with_env(&dir, |_| None);
        assert_eq!(config, CoreConfig::default());
        assert_eq!(warnings.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
