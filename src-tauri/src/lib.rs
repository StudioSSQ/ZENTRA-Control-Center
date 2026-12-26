use serde::{Deserialize, Serialize};

pub mod backup;
pub mod connectivity;
pub mod diagnostics;
pub mod onboarding;
pub mod settings;
pub mod splash;
pub mod zcore;

/// Metadados publicos do produto. Nao acessa rede, arquivos nem processos.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrototypeInfo {
    product: &'static str,
    version: &'static str,
    semver: &'static str,
    mode: &'static str,
    architecture: &'static str,
    network: bool,
}

#[tauri::command]
fn prototype_info() -> PrototypeInfo {
    PrototypeInfo {
        product: "ZENTRA Control Center",
        version: "2.1.0.0",
        semver: "2.1.0",
        mode: "real",
        architecture: "Rust + Tauri 2",
        network: true,
    }
}

#[tauri::command]
fn app_exit(app: tauri::AppHandle) {
    app.exit(0);
}

// ---------------------------------------------------------------------------
// Core Fatia 5b — Provedores reais (store `providers.json` de `zcore::providers`)
// ---------------------------------------------------------------------------

/// Visao publica de um provedor para a UI. NUNCA inclui `credential_dpapi`
/// nem o texto puro da credencial: apenas o indicador `hasCredential`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderView {
    id: String,
    name: String,
    base_url: String,
    enabled: bool,
    order: i64,
    model_aliases: std::collections::BTreeMap<String, String>,
    has_credential: bool,
    created_at: String,
    updated_at: String,
}

/// Entrada da UI para criar/editar provedor (nome + URL base + aliases).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderInput {
    name: String,
    base_url: String,
    #[serde(default)]
    model_aliases: std::collections::BTreeMap<String, String>,
}

fn provider_view(provider: &zcore::providers::Provider) -> ProviderView {
    ProviderView {
        id: provider.id.clone(),
        name: provider.name.clone(),
        base_url: provider.base_url.clone(),
        enabled: provider.enabled,
        order: provider.order,
        model_aliases: provider.model_aliases.clone(),
        has_credential: provider.credential_dpapi.is_some(),
        created_at: provider.created_at.clone(),
        updated_at: provider.updated_at.clone(),
    }
}

/// Lista ordenada para a UI (`order` crescente, empate por `id`).
fn provider_views(store: &zcore::providers::ProviderStore) -> Vec<ProviderView> {
    let mut list: Vec<&zcore::providers::Provider> = store.providers.iter().collect();
    list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    list.into_iter().map(provider_view).collect()
}

/// Id do provedor e derivado do nome (slug minusculo `^[a-z0-9][a-z0-9._-]{0,63}$`).
/// Acentos e simbolos sao descartados; nome sem letras/numeros ASCII gera `None`.
fn provider_slug(name: &str) -> Option<String> {
    let mut out = String::new();
    for ch in name.trim().to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
        } else if matches!(ch, ' ' | '-' | '_' | '.') && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() || !zcore::providers::is_valid_provider_id(&trimmed) {
        None
    } else {
        Some(trimmed)
    }
}

/// Em colisao de id, acrescenta `-2`, `-3`, ... respeitando o limite de 64 chars.
fn unique_provider_id(base: &str, store: &zcore::providers::ProviderStore) -> String {
    let taken = |id: &str| store.providers.iter().any(|p| p.id == id);
    if zcore::providers::is_valid_provider_id(base) && !taken(base) {
        return base.to_string();
    }
    for n in 2..=999u32 {
        let suffix = format!("-{n}");
        let max_base = 64usize.saturating_sub(suffix.len());
        let truncated: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{}", truncated.trim_end_matches('-'), suffix);
        if zcore::providers::is_valid_provider_id(&candidate) && !taken(&candidate) {
            return candidate;
        }
    }
    base.to_string()
}

fn find_provider_view(
    store: &zcore::providers::ProviderStore,
    id: &str,
) -> Result<ProviderView, String> {
    store
        .providers
        .iter()
        .find(|provider| provider.id == id)
        .map(provider_view)
        .ok_or_else(|| "Provedor não encontrado.".to_string())
}

#[tauri::command]
fn providers_list() -> Result<Vec<ProviderView>, String> {
    let root = settings::data_dir();
    let store = zcore::providers::load_or_create(&root)?;
    Ok(provider_views(&store))
}

#[tauri::command]
fn providers_add(input: ProviderInput) -> Result<ProviderView, String> {
    let root = settings::data_dir();
    let store = zcore::providers::load_or_create(&root)?;
    let base = provider_slug(&input.name)
        .ok_or_else(|| "Nome inválido: use letras ou números no nome do provedor.".to_string())?;
    let id = unique_provider_id(&base, &store);
    zcore::providers::validate_model_aliases(&input.model_aliases)?;
    let updated = zcore::providers::add_provider(&root, &id, &input.name, &input.base_url)?;
    let updated = if input.model_aliases.is_empty() {
        updated
    } else {
        match zcore::providers::set_model_aliases(&root, &id, &input.model_aliases) {
            Ok(store) => store,
            Err(message) => {
                // Desfaz o cadastro para nao deixar aliases parciais.
                let _ = zcore::providers::remove_provider(&root, &id);
                return Err(message);
            }
        }
    };
    find_provider_view(&updated, &id)
}

#[tauri::command]
fn providers_update(id: String, input: ProviderInput) -> Result<ProviderView, String> {
    let root = settings::data_dir();
    zcore::providers::validate_model_aliases(&input.model_aliases)?;
    zcore::providers::update_provider(&root, &id, &input.name, &input.base_url)?;
    let updated = zcore::providers::set_model_aliases(&root, &id, &input.model_aliases)?;
    find_provider_view(&updated, &id)
}

#[tauri::command]
fn providers_remove(id: String) -> Result<(), String> {
    let root = settings::data_dir();
    zcore::providers::remove_provider(&root, &id)?;
    Ok(())
}

#[tauri::command]
fn providers_set_enabled(id: String, enabled: bool) -> Result<ProviderView, String> {
    let root = settings::data_dir();
    let updated = zcore::providers::set_enabled(&root, &id, enabled)?;
    find_provider_view(&updated, &id)
}

#[tauri::command]
fn providers_reorder(id: String, new_order: i64) -> Result<Vec<ProviderView>, String> {
    let root = settings::data_dir();
    let updated = zcore::providers::reorder(&root, &id, new_order)?;
    Ok(provider_views(&updated))
}

/// Recebe a credencial em texto puro apenas da UI e cifra com DPAPI no store.
/// O texto puro nunca e logado nem retornado; vazio e erro (para o usuario ser
/// explicito: limpar credencial e `providers_clear_credential`).
#[tauri::command]
fn providers_set_credential(id: String, plaintext: String) -> Result<(), String> {
    let trimmed = plaintext.trim();
    if trimmed.is_empty() {
        return Err(
            "Credencial vazia: informe um valor ou deixe em branco para manter a atual."
                .to_string(),
        );
    }
    let root = settings::data_dir();
    zcore::providers::set_credential(&root, &id, trimmed)?;
    Ok(())
}

#[tauri::command]
fn providers_clear_credential(id: String) -> Result<(), String> {
    let root = settings::data_dir();
    zcore::providers::clear_credential(&root, &id)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Core Fatia 5c — Painel do Core (status/start/stop, token, cadeia)
// ---------------------------------------------------------------------------

/// Instancia unica do runtime do Core (lazy, criada no primeiro uso).
static CORE_RUNTIME: std::sync::OnceLock<zcore::runtime::CoreRuntime> = std::sync::OnceLock::new();

fn core_runtime() -> &'static zcore::runtime::CoreRuntime {
    CORE_RUNTIME.get_or_init(zcore::runtime::CoreRuntime::new)
}

/// Retrato do Core para a UI. Nunca contem token nem segredo.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreStatusView {
    state: String,
    addr: Option<String>,
    error: Option<String>,
    enabled: bool,
    port: u16,
}

/// Token sempre mascarado (4 primeiros + "…" + 4 ultimos hex).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreTokenView {
    masked: String,
}

fn mask_token(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() <= 8 {
        return "…".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

fn core_status_view(
    status: zcore::runtime::CoreStatus,
    config: &zcore::config::CoreConfig,
) -> CoreStatusView {
    CoreStatusView {
        state: status.state,
        addr: status.addr,
        error: status.error,
        enabled: config.enabled,
        port: config.port,
    }
}

fn load_core_context() -> Result<(std::path::PathBuf, zcore::config::CoreConfig), String> {
    let root = settings::data_dir();
    let (config, _warnings) = zcore::config::load_core_config(&root);
    config.validate()?;
    Ok((root, config))
}

/// Le a configuracao e o snapshot atual do runtime, sem iniciar nada.
#[tauri::command]
fn core_status() -> CoreStatusView {
    let root = settings::data_dir();
    let (config, _warnings) = zcore::config::load_core_config(&root);
    core_status_view(zcore::runtime::status(core_runtime()), &config)
}

/// Inicia o Core (manual). Idempotente quando ja esta em execucao.
#[tauri::command]
async fn core_start() -> Result<CoreStatusView, String> {
    let (root, config) = load_core_context()?;
    let store = zcore::providers::load_or_create(&root)?;
    let token_state = zcore::auth::load_or_create_token(&root)?;
    let status =
        zcore::runtime::start(core_runtime(), &root, &config, &store, &token_state).await?;
    Ok(core_status_view(status, &config))
}

/// Para o Core. Sem servidor ativo e no-op.
#[tauri::command]
async fn core_stop() -> Result<CoreStatusView, String> {
    let (root, config) = load_core_context()?;
    let _ = root;
    let status = zcore::runtime::stop(core_runtime()).await?;
    Ok(core_status_view(status, &config))
}

/// Cria o token se ainda nao existir e devolve apenas a forma mascarada.
#[tauri::command]
fn core_token_masked() -> Result<CoreTokenView, String> {
    let root = settings::data_dir();
    let state = zcore::auth::load_or_create_token(&root)?;
    Ok(CoreTokenView {
        masked: mask_token(&state.token),
    })
}

/// Copia o token para a area de transferencia do Windows pelo backend.
/// O texto puro vai por stdin para o PowerShell e nunca cruza a ponte Tauri,
/// nunca e logado e nunca aparece em linha de comando.
fn copy_token_to_clipboard(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    const FAIL: &str = "Não foi possível copiar o token para a área de transferência.";
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "$t=[Console]::In.ReadToEnd().Trim(); if ($t.Length -gt 0) { Set-Clipboard -Value $t }",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|_| FAIL.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|_| FAIL.to_string())?;
        }
        let status = child.wait().map_err(|_| FAIL.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(FAIL.to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("Cópia do token disponível apenas no Windows.".to_string())
    }
}

/// Copia o token atual para a area de transferencia (o plaintext nao e devolvido).
#[tauri::command]
fn core_token_copy() -> Result<(), String> {
    let root = settings::data_dir();
    let state = zcore::auth::load_or_create_token(&root)?;
    copy_token_to_clipboard(&state.token)
}

/// Rotaciona o token (invalida o anterior na hora) e devolve o novo mascarado.
#[tauri::command]
fn core_token_rotate() -> Result<CoreTokenView, String> {
    let root = settings::data_dir();
    let state = zcore::auth::rotate_token(&root)?;
    Ok(CoreTokenView {
        masked: mask_token(&state.token),
    })
}

/// Cadeia ordenada: apenas provedores habilitados, por `order` (empate por `id`).
#[tauri::command]
fn core_chain() -> Result<Vec<ProviderView>, String> {
    let root = settings::data_dir();
    let store = zcore::providers::load_or_create(&root)?;
    Ok(zcore::providers::derive_chain(&store)
        .into_iter()
        .map(provider_view)
        .collect())
}

// ---------------------------------------------------------------------------
// Core Fatia 6 — Testar conexão, auto-start, aliases de modelo
// ---------------------------------------------------------------------------

/// Resultado do teste de conexão de um provedor. Nunca inclui credencial,
/// Authorization nem URL com segredo.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TestConnectionResult {
    ok: bool,
    status: Option<u16>,
    error: Option<String>,
    models_count: Option<usize>,
    models_sample: Option<Vec<String>>,
}

/// Mensagem em linguagem de usuario para um status HTTP de falha no teste.
fn friendly_http_status(status: u16) -> String {
    match status {
        401 | 403 => "Credencial recusada pelo provedor.".to_string(),
        404 => "Endereço não respondeu como esperado.".to_string(),
        429 => "O provedor limitou as requisições agora. Tente em instantes.".to_string(),
        500..=599 => "O servidor do provedor respondeu com erro.".to_string(),
        _ => format!("O provedor respondeu com o código {status}."),
    }
}

/// Extrai contagem e ate `limit` nomes de modelo de um JSON de `/models`
/// (formatos `{data:[{id}]}`, `{models:[{id|name}]}` ou lista simples).
/// Nomes sao sanitizados (sem caracteres de controle, ate 120 chars).
fn parse_models_sample(body: &str, limit: usize) -> (usize, Vec<String>) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return (0, Vec::new());
    };
    let items: Vec<&serde_json::Value> =
        if let Some(arr) = value.get("data").and_then(|v| v.as_array()) {
            arr.iter().collect()
        } else if let Some(arr) = value.get("models").and_then(|v| v.as_array()) {
            arr.iter().collect()
        } else if let Some(arr) = value.as_array() {
            arr.iter().collect()
        } else {
            Vec::new()
        };
    let mut names: Vec<String> = Vec::new();
    for item in &items {
        let raw = item
            .get("id")
            .and_then(|v| v.as_str())
            .or_else(|| item.get("name").and_then(|v| v.as_str()))
            .or_else(|| item.as_str());
        if let Some(name) = raw {
            let clean: String = name
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect();
            if !clean.is_empty() && !names.contains(&clean) {
                names.push(clean);
            }
        }
    }
    let sample = names.into_iter().take(limit).collect();
    (items.len(), sample)
}

fn record_provider_test(
    root: &std::path::Path,
    id: &str,
    ok: bool,
    status: Option<u16>,
    kind: &str,
) {
    crate::diagnostics::record(
        root,
        if ok { "info" } else { "warn" },
        "core",
        "providers",
        "provider-test-connection",
        if ok { "success" } else { "failure" },
        &format!(
            "Teste de conexão do provedor {id}: ok={ok} status={} resultado={kind}.",
            status
                .map(|s| s.to_string())
                .unwrap_or_else(|| "-".to_string())
        ),
    );
}

/// Testa a conexao do provedor: GET `{base_url}/models` com a credencial
/// (quando existe), timeout curto de 8s, sem seguir redirect. O resultado e
/// sanitizado; credencial e Authorization nunca aparecem em `error` ou log.
#[tauri::command]
async fn providers_test_connection(id: String) -> Result<TestConnectionResult, String> {
    let root = settings::data_dir();
    let store = zcore::providers::load_or_create(&root)?;
    let provider = store
        .providers
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| "Provedor não encontrado.".to_string())?;
    let credential = match zcore::providers::get_credential(&root, &id) {
        Ok(Some(value)) if !value.is_empty() => Some(value),
        _ => None,
    };
    let url = zcore::proxy::build_upstream_url(&provider.base_url, "/models");
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Falha ao preparar o teste de conexão.".to_string())?;
    let mut request = client.get(&url);
    if let Some(secret) = &credential {
        request = request.header(reqwest::header::AUTHORIZATION, format!("Bearer {secret}"));
    }
    let response = match request.send().await {
        Ok(response) => response,
        Err(error) => {
            let (kind, message) = if error.is_timeout() {
                ("timeout", "Tempo esgotado ao conectar ao provedor.")
            } else {
                ("unreachable", "Não foi possível conectar ao provedor.")
            };
            record_provider_test(&root, &provider.id, false, None, kind);
            return Ok(TestConnectionResult {
                ok: false,
                status: None,
                error: Some(message.to_string()),
                models_count: None,
                models_sample: None,
            });
        }
    };
    let status = response.status().as_u16();
    if response.status().is_success() {
        let body = response.text().await.unwrap_or_default();
        let (count, sample) = parse_models_sample(&body, 5);
        record_provider_test(&root, &provider.id, true, Some(status), "ok");
        return Ok(TestConnectionResult {
            ok: true,
            status: Some(status),
            error: None,
            models_count: Some(count),
            models_sample: Some(sample),
        });
    }
    record_provider_test(&root, &provider.id, false, Some(status), "http");
    Ok(TestConnectionResult {
        ok: false,
        status: Some(status),
        error: Some(friendly_http_status(status)),
        models_count: None,
        models_sample: None,
    })
}

/// Grava `enabled` (auto-start) em `core.json`. Nao liga nem desliga o runtime
/// agora: a configuracao vale para a proxima abertura do aplicativo.
#[tauri::command]
fn core_set_enabled(enabled: bool) -> Result<CoreStatusView, String> {
    let root = settings::data_dir();
    zcore::config::save_enabled(&root, enabled)?;
    let (config, _warnings) = zcore::config::load_core_config(&root);
    Ok(core_status_view(
        zcore::runtime::status(core_runtime()),
        &config,
    ))
}

fn record_auto_start(root: &std::path::Path, ok: bool, detail: &str) {
    crate::diagnostics::record(
        root,
        if ok { "info" } else { "error" },
        "core",
        "runtime",
        if ok {
            "core-auto-start-ok"
        } else {
            "core-auto-start-failed"
        },
        if ok { "success" } else { "failure" },
        &if ok {
            format!("Core iniciado automaticamente ao abrir o aplicativo em {detail}.")
        } else {
            format!("Falha ao iniciar o Core automaticamente: {detail}")
        },
    );
}

/// Hook de auto-start chamado no `setup` do Tauri: se `core.json` tem
/// `enabled=true`, sobe o Core em background (nao bloqueia a janela).
fn spawn_core_auto_start() {
    let root = settings::data_dir();
    let (config, _warnings) = zcore::config::load_core_config(&root);
    if !config.enabled {
        return;
    }
    if let Err(message) = config.validate() {
        record_auto_start(&root, false, &message);
        return;
    }
    tauri::async_runtime::spawn(async move {
        let store = match zcore::providers::load_or_create(&root) {
            Ok(store) => store,
            Err(message) => {
                record_auto_start(&root, false, &message);
                return;
            }
        };
        let token_state = match zcore::auth::load_or_create_token(&root) {
            Ok(state) => state,
            Err(message) => {
                record_auto_start(&root, false, &message);
                return;
            }
        };
        match zcore::runtime::start(core_runtime(), &root, &config, &store, &token_state).await {
            Ok(status) => record_auto_start(&root, true, status.addr.as_deref().unwrap_or("-")),
            Err(message) => record_auto_start(&root, false, &message),
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|_app| {
            spawn_core_auto_start();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            prototype_info,
            app_exit,
            connectivity::client_manifests,
            connectivity::client_inventory,
            connectivity::verify_client_connection,
            connectivity::opencode_list_sessions,
            connectivity::import_client_manifest,
            connectivity::create_client_manifest,
            settings::settings_load,
            settings::settings_save,
            settings::startup_set_ui,
            settings::create_desktop_shortcut,
            settings::storage_info,
            settings::open_data_folder,
            settings::legal_document,
            onboarding::onboarding_state,
            onboarding::onboarding_apply,
            onboarding::onboarding_set_completed,
            onboarding::whats_new_dismiss,
            onboarding::pick_data_folder,
            onboarding::data_folder_set,
            splash::splash_context,
            splash::splash_step,
            backup::backups_list,
            backup::backup_create,
            backup::backup_inspect,
            backup::backup_restore,
            diagnostics::diagnostics_read,
            diagnostics::diagnostics_clear,
            diagnostics::diagnostics_health,
            diagnostics::diagnostics_repair,
            diagnostics::diagnostics_export,
            providers_list,
            providers_add,
            providers_update,
            providers_remove,
            providers_set_enabled,
            providers_reorder,
            providers_set_credential,
            providers_clear_credential,
            core_status,
            core_start,
            core_stop,
            core_token_masked,
            core_token_copy,
            core_token_rotate,
            core_chain,
            providers_test_connection,
            core_set_enabled
        ])
        .run(tauri::generate_context!())
        .expect("erro ao executar o ZENTRA Control Center");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prototype_info_keeps_public_identity_and_offline_mode() {
        let info = prototype_info();
        assert_eq!(info.product, "ZENTRA Control Center");
        assert_eq!(info.version, "2.1.0.0");
        assert_eq!(info.semver, "2.1.0");
        assert_eq!(info.mode, "real");
        assert_eq!(info.architecture, "Rust + Tauri 2");
        assert!(info.network);
    }

    fn sample_provider(id: &str, credential: Option<&str>) -> zcore::providers::Provider {
        zcore::providers::Provider {
            id: id.to_string(),
            name: format!("Provedor {id}"),
            base_url: "https://api.exemplo.invalid/v1".to_string(),
            enabled: true,
            order: 1,
            model_aliases: std::collections::BTreeMap::new(),
            credential_dpapi: credential.map(|c| c.to_string()),
            created_at_ms: 1,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at_ms: 1,
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn provider_slug_is_lowercase_slug_and_rejects_empty() {
        assert_eq!(provider_slug("Minha API 2").as_deref(), Some("minha-api-2"));
        assert_eq!(
            provider_slug("  OpenAI_Pro -- v1 ").as_deref(),
            Some("openai-pro-v1")
        );
        assert_eq!(
            provider_slug("Provedor.Rapido").as_deref(),
            Some("provedor-rapido")
        );
        assert_eq!(provider_slug("!!!"), None);
        assert_eq!(provider_slug("    "), None);
        let long = provider_slug(&"A".repeat(80)).expect("slug longo");
        assert!(long.len() <= 64);
        assert!(zcore::providers::is_valid_provider_id(&long));
    }

    #[test]
    fn unique_provider_id_appends_suffix_on_collision() {
        let mut store = zcore::providers::ProviderStore::default();
        store.providers = vec![sample_provider("meu", None), sample_provider("meu-2", None)];
        assert_eq!(unique_provider_id("meu", &store), "meu-3");
        assert_eq!(unique_provider_id("novo", &store), "novo");
    }

    #[test]
    fn provider_view_flags_credential_without_leaking_blob() {
        let blob = "QmxvYkJhc2U2NC1EUC1BUEk=";
        let view = provider_view(&sample_provider("p1", Some(blob)));
        assert!(view.has_credential);
        let json = serde_json::to_string(&view).expect("serializa view");
        assert!(json.contains("\"hasCredential\":true"));
        assert!(json.contains("\"baseUrl\":\"https://api.exemplo.invalid/v1\""));
        assert!(!json.contains("credential_dpapi"));
        assert!(!json.contains("credentialDpapi"));
        assert!(!json.contains(blob), "blob DPAPI nunca vai para a UI");
        assert!(!provider_view(&sample_provider("p2", None)).has_credential);
    }

    #[test]
    fn mask_token_shows_only_first_and_last_four() {
        let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let masked = mask_token(token);
        assert_eq!(masked, "0123…cdef");
        assert!(!masked.contains(token));
        assert!(!masked.contains("456789abcdef0123"));
        assert_eq!(masked.chars().count(), 9);
        assert_eq!(mask_token("curto"), "…");
    }

    #[test]
    fn core_status_view_serializes_camel_case_without_secrets() {
        let config = zcore::config::CoreConfig::default();
        let view = core_status_view(
            zcore::runtime::CoreStatus {
                state: "stopped".to_string(),
                addr: None,
                error: None,
            },
            &config,
        );
        let json = serde_json::to_string(&view).expect("serializa status");
        assert!(json.contains("\"state\":\"stopped\""));
        assert!(json.contains("\"port\":8765"));
        assert!(json.contains("\"enabled\":false"));
        assert!(!json.contains("token"));
        let token_view = CoreTokenView {
            masked: mask_token("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        };
        let token_json = serde_json::to_string(&token_view).expect("serializa token view");
        assert!(token_json.contains("\"masked\":\"aaaa…aaaa\""));
        assert!(!token_json.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
    }

    #[test]
    fn test_connection_helpers_map_status_and_sample_models() {
        assert!(friendly_http_status(401).contains("Credencial recusada"));
        assert!(friendly_http_status(403).contains("Credencial recusada"));
        assert!(friendly_http_status(404).contains("Endereço"));
        assert!(friendly_http_status(429).contains("limitou"));
        assert!(friendly_http_status(503).contains("erro"));
        assert!(friendly_http_status(418).contains("418"));
        let (count, sample) = parse_models_sample(
            r#"{"data":[{"id":"gpt-4"},{"id":"llama-3"},{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"}]}"#,
            5,
        );
        assert_eq!(count, 6);
        assert_eq!(sample, vec!["gpt-4", "llama-3", "a", "b", "c"]);
        let (count2, sample2) = parse_models_sample(r#"{"models":[{"name":"m1"},{"id":"m2"}]}"#, 5);
        assert_eq!(count2, 2);
        assert_eq!(sample2, vec!["m1", "m2"]);
        assert_eq!(parse_models_sample("nao json", 5), (0, Vec::new()));
        assert_eq!(parse_models_sample("[]", 5), (0, Vec::new()));
    }

    /// Mock TCP minimo que captura o corpo das requisicoes e responde JSON.
    async fn spawn_alias_mock(
        status: u16,
        body: &'static str,
    ) -> (
        std::net::SocketAddr,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock");
        let addr = listener.local_addr().expect("addr mock");
        let captured: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = std::sync::Arc::clone(&captured);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let sink = std::sync::Arc::clone(&sink);
                tokio::spawn(async move {
                    let mut data: Vec<u8> = Vec::new();
                    let mut chunk = [0u8; 8192];
                    loop {
                        let n = match stream.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        data.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&data).to_string();
                        if let Some(pos) = text.find("\r\n\r\n") {
                            let head = text[..pos].to_ascii_lowercase();
                            let len = head
                                .lines()
                                .find_map(|line| {
                                    line.strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            if data.len() >= pos + 4 + len {
                                break;
                            }
                        }
                    }
                    let text = String::from_utf8_lossy(&data).to_string();
                    if let Some(pos) = text.find("\r\n\r\n") {
                        sink.lock().unwrap().push(text[pos + 4..].to_string());
                    }
                    let reason = if (200..300).contains(&status) {
                        "OK"
                    } else {
                        "ERR"
                    };
                    let response = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        (addr, captured)
    }

    fn test_root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zentra-slice6-{}-{}-{}",
            name,
            std::process::id(),
            crate::settings::now_ms()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn test_token_state() -> (String, zcore::auth::TokenState) {
        let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string();
        let state = zcore::auth::TokenState {
            token: token.clone(),
            created_at_ms: 1,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            rotated_at_ms: 1,
            rotated_at: "2026-01-01T00:00:00Z".to_string(),
        };
        (token, state)
    }

    fn test_core_config() -> zcore::config::CoreConfig {
        zcore::config::CoreConfig {
            enabled: false,
            port: 0,
            bind: "127.0.0.1".to_string(),
            allow_non_loopback: false,
        }
    }

    #[tokio::test]
    async fn alias_replaces_model_in_request() {
        let root = test_root("alias");
        let (mock_addr, captured) = spawn_alias_mock(200, r#"{"ok":true}"#).await;
        zcore::providers::add_provider(&root, "p1", "Mock", &format!("http://{mock_addr}/v1"))
            .unwrap();
        zcore::providers::set_credential(&root, "p1", "cred-1").unwrap();
        let mut aliases = std::collections::BTreeMap::new();
        aliases.insert("gpt-4".to_string(), "nemotron-3.5".to_string());
        zcore::providers::set_model_aliases(&root, "p1", &aliases).unwrap();
        let store = zcore::providers::load_or_create(&root).unwrap();
        let (token, token_state) = test_token_state();
        let handle = zcore::server::start_server(&root, &test_core_config(), store, token_state)
            .await
            .expect("start server");
        let base = format!("http://{}", handle.addr());
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let resp = client
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&serde_json::json!({"model": "gpt-4", "messages": [{"role": "user", "content": "oi"}]}))
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        let bodies = captured.lock().unwrap().clone();
        assert_eq!(bodies.len(), 1);
        let sent: serde_json::Value = serde_json::from_str(&bodies[0]).expect("json no provedor");
        assert_eq!(sent["model"], "nemotron-3.5");
        assert_eq!(sent["messages"][0]["content"], "oi");
        zcore::server::stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn alias_applied_per_provider_on_fallback() {
        let root = test_root("alias-fallback");
        let (mock_a, captured_a) = spawn_alias_mock(500, r#"{"error":"a caiu"}"#).await;
        let (mock_b, captured_b) = spawn_alias_mock(200, r#"{"ok":true}"#).await;
        zcore::providers::add_provider(&root, "pa", "Mock A", &format!("http://{mock_a}/v1"))
            .unwrap();
        zcore::providers::add_provider(&root, "pb", "Mock B", &format!("http://{mock_b}/v1"))
            .unwrap();
        zcore::providers::set_credential(&root, "pa", "cred-a").unwrap();
        zcore::providers::set_credential(&root, "pb", "cred-b").unwrap();
        let mut aliases_a = std::collections::BTreeMap::new();
        aliases_a.insert("m1".to_string(), "modelA".to_string());
        zcore::providers::set_model_aliases(&root, "pa", &aliases_a).unwrap();
        let mut aliases_b = std::collections::BTreeMap::new();
        aliases_b.insert("m1".to_string(), "modelB".to_string());
        zcore::providers::set_model_aliases(&root, "pb", &aliases_b).unwrap();
        let store = zcore::providers::load_or_create(&root).unwrap();
        let (token, token_state) = test_token_state();
        let handle = zcore::server::start_server(&root, &test_core_config(), store, token_state)
            .await
            .expect("start server");
        let base = format!("http://{}", handle.addr());
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let resp = client
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&serde_json::json!({"model": "m1", "messages": []}))
            .send()
            .await
            .expect("proxy");
        assert_eq!(resp.status(), 200);
        let body_a: serde_json::Value =
            serde_json::from_str(&captured_a.lock().unwrap()[0]).expect("json A");
        let body_b: serde_json::Value =
            serde_json::from_str(&captured_b.lock().unwrap()[0]).expect("json B");
        assert_eq!(body_a["model"], "modelA", "provider A recebe o alias dele");
        assert_eq!(
            body_b["model"], "modelB",
            "provider B recebe o alias dele, nao o de A"
        );
        zcore::server::stop_server(handle).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }
}
