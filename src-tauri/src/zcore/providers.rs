//! Store de provedores do ZENTRA Core (zcore) — Fatia 3 (D9 + Q5).
//!
//! Persiste `<pasta de dados>/providers.json` com escrita atomica
//! (`settings::atomic_write`). Credenciais ficam apenas cifradas com DPAPI da
//! conta Windows atual (`crate::backup::dpapi_protect_bytes`), em base64 no
//! campo `credential_dpapi`; o texto puro nunca e gravado, logado ou exposto.
//! `order` define a cadeia global (Q5): `derive_chain` devolve apenas os
//! provedores habilitados em ordem crescente de `order` (empate desempata por `id`).
//!
//! Nada aqui sobe servidor, registra comando Tauri ou expoe UI.
//!
//! Fatia 6: `model_aliases` (alias -> model ID real) por provedor, serializado
//! como `modelAliases`. `schemaVersion` passou a 2; arquivos v1 (sem o campo)
//! sao lidos com aliases vazios e migrados para v2 na primeira leitura.

use crate::zcore::auth::{b64_decode, b64_encode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const PROVIDERS_FILE: &str = "providers.json";
pub const PROVIDER_SCHEMA_VERSION: u32 = 2;
/// Versao de esquema minima aceita na leitura (migrada para a atual).
pub const PROVIDER_SCHEMA_VERSION_MIN: u32 = 1;
const MAX_ALIAS_CHARS: usize = 120;

fn default_next_order() -> i64 {
    1
}

/// Provedor do Core MVP. `credential_dpapi` e `Some(base64)` somente quando
/// existe credencial guardada; `None` e omitido do JSON.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub order: i64,
    /// Aliases de modelo (alias -> model ID real). Serializado como `modelAliases`.
    #[serde(default, rename = "modelAliases")]
    pub model_aliases: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_dpapi: Option<String>,
    pub created_at_ms: u64,
    pub created_at: String,
    pub updated_at_ms: u64,
    pub updated_at: String,
}

/// Conteudo de `providers.json`. `schemaVersion` e camelCase; os demais campos
/// seguem o padrao snake_case do store.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProviderStore {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    #[serde(default)]
    pub providers: Vec<Provider>,
    #[serde(default = "default_next_order")]
    pub next_order: i64,
}

impl Default for ProviderStore {
    fn default() -> Self {
        Self {
            schema_version: PROVIDER_SCHEMA_VERSION,
            providers: Vec::new(),
            next_order: 1,
        }
    }
}

pub fn providers_file(root: &Path) -> PathBuf {
    root.join(PROVIDERS_FILE)
}

fn strip_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

fn record_event(root: &Path, operation: &str, detail: &str) {
    crate::diagnostics::record(
        root,
        "info",
        "core",
        "providers",
        operation,
        "success",
        detail,
    );
}

// ---------------------------------------------------------------------------
// Validacao
// ---------------------------------------------------------------------------

/// Slug do provedor: `^[a-z0-9][a-z0-9._-]{0,63}$`.
pub fn is_valid_provider_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 64 {
        return false;
    }
    let bytes = id.as_bytes();
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

/// URL base: http/https, host nao vazio, sem espacos.
pub fn is_valid_base_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
}

fn validate_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nome do provedor não pode ficar vazio.".to_string());
    }
    if trimmed.chars().count() > 120 {
        return Err("Nome do provedor excede 120 caracteres.".to_string());
    }
    Ok(trimmed.to_string())
}

/// Valida um mapa de aliases (alias e modelo real nao vazios, ate 120 chars,
/// sem caracteres de controle).
pub fn validate_model_aliases(aliases: &BTreeMap<String, String>) -> Result<(), String> {
    for (alias, target) in aliases {
        let a = alias.trim();
        let t = target.trim();
        if a.is_empty() || t.is_empty() {
            return Err(
                "Alias de modelo inválido: alias e modelo real não podem ficar vazios.".to_string(),
            );
        }
        if a.chars().count() > MAX_ALIAS_CHARS || t.chars().count() > MAX_ALIAS_CHARS {
            return Err("Alias de modelo excede 120 caracteres.".to_string());
        }
        if a.chars().any(char::is_control) || t.chars().any(char::is_control) {
            return Err("Alias de modelo contém caractere inválido.".to_string());
        }
    }
    Ok(())
}

fn validate_store(store: &ProviderStore) -> Result<(), String> {
    if !(PROVIDER_SCHEMA_VERSION_MIN..=PROVIDER_SCHEMA_VERSION).contains(&store.schema_version) {
        return Err("Versão de esquema de providers.json não suportada.".to_string());
    }
    if store.next_order < 1 {
        return Err("next_order inválido em providers.json.".to_string());
    }
    let mut seen = std::collections::BTreeSet::new();
    for provider in &store.providers {
        if !is_valid_provider_id(&provider.id) {
            return Err(format!("Id de provedor inválido: \"{}\".", provider.id));
        }
        if !seen.insert(provider.id.as_str()) {
            return Err(format!("Id de provedor duplicado: \"{}\".", provider.id));
        }
        validate_name(&provider.name)?;
        if !is_valid_base_url(&provider.base_url) {
            return Err(format!(
                "URL base inválida para o provedor \"{}\".",
                provider.id
            ));
        }
        validate_model_aliases(&provider.model_aliases)?;
    }
    Ok(())
}

fn find_index(store: &ProviderStore, id: &str) -> Option<usize> {
    store.providers.iter().position(|p| p.id == id)
}

fn require_index(store: &ProviderStore, id: &str) -> Result<usize, String> {
    find_index(store, id).ok_or_else(|| format!("Provedor não encontrado: \"{id}\"."))
}

// ---------------------------------------------------------------------------
// Persistencia
// ---------------------------------------------------------------------------

/// Le `providers.json` (tolerando BOM UTF-8). Se o arquivo nao existir, cria e
/// grava um store vazio (schemaVersion atual). Arquivo v1 (sem `modelAliases`)
/// e aceito: aliases ficam vazios e o store e migrado para v2 na leitura.
/// Se existir e for invalido, devolve erro sanitizado sem sobrescrever o
/// arquivo do usuario.
pub fn load_or_create(root: &Path) -> Result<ProviderStore, String> {
    let path = providers_file(root);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let store = ProviderStore::default();
            save(root, &store)?;
            return Ok(store);
        }
        Err(e) => return Err(format!("Falha ao ler providers.json: {e}")),
    };
    let mut store: ProviderStore = serde_json::from_str(strip_bom(&raw))
        .map_err(|e| format!("providers.json inválido: {e}"))?;
    validate_store(&store)?;
    if store.schema_version < PROVIDER_SCHEMA_VERSION {
        store.schema_version = PROVIDER_SCHEMA_VERSION;
        save(root, &store)?;
    }
    Ok(store)
}

pub fn save(root: &Path, store: &ProviderStore) -> Result<(), String> {
    validate_store(store)?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    crate::settings::atomic_write(&providers_file(root), json.as_bytes())
}

// ---------------------------------------------------------------------------
// Operacoes
// ---------------------------------------------------------------------------

/// Adiciona um provedor novo. A ordem padrao e a ordem de insercao (Q5):
/// recebe `next_order` e `next_order` e incrementado.
pub fn add_provider(
    root: &Path,
    id: &str,
    name: &str,
    base_url: &str,
) -> Result<ProviderStore, String> {
    if !is_valid_provider_id(id) {
        return Err(format!(
            "Id de provedor inválido: \"{id}\". Use a-z, 0-9, ponto, hífen ou sublinhado (até 64)."
        ));
    }
    let name = validate_name(name)?;
    let base_url = base_url.trim();
    if !is_valid_base_url(base_url) {
        return Err("URL base inválida: use http:// ou https:// com endereço.".to_string());
    }
    let mut store = load_or_create(root)?;
    if find_index(&store, id).is_some() {
        return Err(format!("Provedor já cadastrado: \"{id}\"."));
    }
    let order = store.next_order.max(1);
    store.next_order = order + 1;
    let ms = crate::settings::now_ms();
    let iso = crate::settings::format_iso_utc(ms);
    store.providers.push(Provider {
        id: id.to_string(),
        name,
        base_url: base_url.to_string(),
        enabled: true,
        order,
        model_aliases: BTreeMap::new(),
        credential_dpapi: None,
        created_at_ms: ms,
        created_at: iso.clone(),
        updated_at_ms: ms,
        updated_at: iso,
    });
    save(root, &store)?;
    record_event(
        root,
        "core-provider-added",
        &format!("Provedor {id} adicionado (ordem {order})."),
    );
    Ok(store)
}

pub fn remove_provider(root: &Path, id: &str) -> Result<ProviderStore, String> {
    let mut store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    store.providers.remove(idx);
    save(root, &store)?;
    record_event(
        root,
        "core-provider-removed",
        &format!("Provedor {id} removido."),
    );
    Ok(store)
}

pub fn update_provider(
    root: &Path,
    id: &str,
    name: &str,
    base_url: &str,
) -> Result<ProviderStore, String> {
    let name = validate_name(name)?;
    let base_url = base_url.trim();
    if !is_valid_base_url(base_url) {
        return Err("URL base inválida: use http:// ou https:// com endereço.".to_string());
    }
    let mut store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    let ms = crate::settings::now_ms();
    let provider = &mut store.providers[idx];
    provider.name = name;
    provider.base_url = base_url.to_string();
    provider.updated_at_ms = ms;
    provider.updated_at = crate::settings::format_iso_utc(ms);
    save(root, &store)?;
    record_event(
        root,
        "core-provider-updated",
        &format!("Provedor {id} atualizado."),
    );
    Ok(store)
}

pub fn set_enabled(root: &Path, id: &str, enabled: bool) -> Result<ProviderStore, String> {
    let mut store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    let ms = crate::settings::now_ms();
    let provider = &mut store.providers[idx];
    provider.enabled = enabled;
    provider.updated_at_ms = ms;
    provider.updated_at = crate::settings::format_iso_utc(ms);
    save(root, &store)?;
    record_event(
        root,
        "core-provider-updated",
        &format!(
            "Provedor {id} {}.",
            if enabled {
                "habilitado"
            } else {
                "desabilitado"
            }
        ),
    );
    Ok(store)
}

/// Move o provedor para a posicao `new_order` (1 = primeiro da cadeia) e
/// renumera `order` de 1..=N para todos. `next_order` continua monotono para
/// novos cadastros. Posicoes fora do intervalo sao ajustadas para as pontas.
pub fn reorder(root: &Path, id: &str, new_order: i64) -> Result<ProviderStore, String> {
    let mut store = load_or_create(root)?;
    if find_index(&store, id).is_none() {
        return Err(format!("Provedor não encontrado: \"{id}\"."));
    }
    let mut sorted: Vec<Provider> = store.providers.clone();
    sorted.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    let pos = sorted.iter().position(|p| p.id == id).unwrap_or(0);
    let moved = sorted.remove(pos);
    let len = sorted.len();
    let target = (new_order.max(1) as usize - 1).min(len);
    sorted.insert(target, moved);
    let ms = crate::settings::now_ms();
    let iso = crate::settings::format_iso_utc(ms);
    for (i, provider) in sorted.iter_mut().enumerate() {
        provider.order = (i + 1) as i64;
        if provider.id == id && i != pos {
            provider.updated_at_ms = ms;
            provider.updated_at = iso.clone();
        }
    }
    store.providers = sorted;
    save(root, &store)?;
    record_event(
        root,
        "core-provider-updated",
        &format!("Provedor {id} reordenado para a posição {}.", target + 1),
    );
    Ok(store)
}

/// Substitui os aliases de modelo do provedor (mapa vazio limpa). Chaves e
/// valores sao aparados; espacos viram alias vazio e sao rejeitados. Registra
/// `core-provider-updated` sem expor nomes de modelos em texto de log alem da
/// contagem.
pub fn set_model_aliases(
    root: &Path,
    id: &str,
    aliases: &BTreeMap<String, String>,
) -> Result<ProviderStore, String> {
    let mut normalized: BTreeMap<String, String> = BTreeMap::new();
    for (alias, target) in aliases {
        let a = alias.trim();
        let t = target.trim();
        if a.is_empty() || t.is_empty() {
            return Err(
                "Alias de modelo inválido: alias e modelo real não podem ficar vazios.".to_string(),
            );
        }
        if normalized.insert(a.to_string(), t.to_string()).is_some() {
            return Err(format!("Alias de modelo duplicado: \"{a}\"."));
        }
    }
    validate_model_aliases(&normalized)?;
    let mut store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    let ms = crate::settings::now_ms();
    let count = normalized.len();
    let provider = &mut store.providers[idx];
    provider.model_aliases = normalized;
    provider.updated_at_ms = ms;
    provider.updated_at = crate::settings::format_iso_utc(ms);
    save(root, &store)?;
    record_event(
        root,
        "core-provider-updated",
        &format!("Aliases de modelo do provedor {id} atualizados ({count})."),
    );
    Ok(store)
}

/// Cadeia global derivada (Q5): apenas habilitados, ordenados por `order`
/// (empate por `id`). Usada pelo roteamento do Core.
pub fn derive_chain(store: &ProviderStore) -> Vec<&Provider> {
    let mut chain: Vec<&Provider> = store.providers.iter().filter(|p| p.enabled).collect();
    chain.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    chain
}

// ---------------------------------------------------------------------------
// Credenciais (DPAPI)
// ---------------------------------------------------------------------------

/// Cifra a credencial com DPAPI e grava apenas o base64 em `credential_dpapi`.
/// O texto puro nunca e gravado nem vai para log.
pub fn set_credential(root: &Path, id: &str, plaintext: &str) -> Result<ProviderStore, String> {
    if plaintext.is_empty() {
        return Err("Credencial vazia: informe um valor.".to_string());
    }
    let mut store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    let protected = crate::backup::dpapi_protect_bytes(plaintext.as_bytes())?;
    let blob = b64_encode(&protected);
    let ms = crate::settings::now_ms();
    let provider = &mut store.providers[idx];
    provider.credential_dpapi = Some(blob);
    provider.updated_at_ms = ms;
    provider.updated_at = crate::settings::format_iso_utc(ms);
    save(root, &store)?;
    record_event(
        root,
        "core-credential-set",
        &format!("Credencial do provedor {id} definida (protegida por DPAPI)."),
    );
    Ok(store)
}

/// Decifra e devolve a credencial em memoria. `Ok(None)` quando nao ha
/// credencial guardada. Nunca inclui o blob nem o texto em mensagens de erro.
pub fn get_credential(root: &Path, id: &str) -> Result<Option<String>, String> {
    let store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    let Some(blob) = store.providers[idx].credential_dpapi.as_ref() else {
        return Ok(None);
    };
    let protected =
        b64_decode(blob).map_err(|_| format!("Credencial inválida para o provedor \"{id}\"."))?;
    let plain = crate::backup::dpapi_unprotect_bytes(&protected)
        .map_err(|_| format!("Falha ao decifrar a credencial do provedor \"{id}\"."))?;
    let text = String::from_utf8(plain)
        .map_err(|_| format!("Credencial inválida para o provedor \"{id}\"."))?;
    Ok(Some(text))
}

pub fn clear_credential(root: &Path, id: &str) -> Result<ProviderStore, String> {
    let mut store = load_or_create(root)?;
    let idx = require_index(&store, id)?;
    let ms = crate::settings::now_ms();
    let provider = &mut store.providers[idx];
    provider.credential_dpapi = None;
    provider.updated_at_ms = ms;
    provider.updated_at = crate::settings::format_iso_utc(ms);
    save(root, &store)?;
    record_event(
        root,
        "core-credential-cleared",
        &format!("Credencial do provedor {id} removida."),
    );
    Ok(store)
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
            "zentra-zcore-providers-{}-{}-{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn add_remove_update_roundtrip_and_next_order() {
        let dir = test_dir("crud");
        let empty = load_or_create(&dir).expect("criar vazio");
        assert_eq!(empty, ProviderStore::default());
        assert!(providers_file(&dir).is_file());

        let store = add_provider(&dir, "p1", "Provedor 1", "https://api1.exemplo.invalid/v1")
            .expect("add p1");
        assert_eq!(store.providers[0].order, 1);
        assert_eq!(store.next_order, 2);
        let store =
            add_provider(&dir, "p2", "Provedor 2", "http://127.0.0.1:9001/v1").expect("add p2");
        assert_eq!(store.providers[1].order, 2);
        assert_eq!(store.next_order, 3);

        let store = update_provider(
            &dir,
            "p1",
            "Provedor 1 Novo",
            "https://api1b.exemplo.invalid/v1",
        )
        .expect("update");
        assert_eq!(store.providers[0].name, "Provedor 1 Novo");
        assert_eq!(
            store.providers[0].base_url,
            "https://api1b.exemplo.invalid/v1"
        );

        let store = remove_provider(&dir, "p2").expect("remove");
        assert_eq!(store.providers.len(), 1);
        assert_eq!(store.next_order, 3);

        let store =
            add_provider(&dir, "p3", "Provedor 3", "https://api3.exemplo.invalid").expect("add p3");
        assert_eq!(store.providers[1].id, "p3");
        assert_eq!(store.providers[1].order, 3, "next_order continua monotono");
        assert_eq!(store.next_order, 4);

        // Persistencia: recarregar do disco devolve o mesmo conteudo.
        let reloaded = load_or_create(&dir).expect("reload");
        assert_eq!(reloaded, store);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn adds_duplicate_id_and_invalid_inputs_are_rejected() {
        let dir = test_dir("invalid");
        add_provider(&dir, "p1", "P1", "https://a.exemplo.invalid").expect("add");
        assert!(
            add_provider(&dir, "p1", "Outro", "https://b.exemplo.invalid").is_err(),
            "id duplicado"
        );
        for bad_id in [
            "",
            "Maiusculo",
            "com espaco",
            "-comeca-hifen",
            "a/b",
            &"a".repeat(65),
        ] {
            assert!(
                !is_valid_provider_id(bad_id),
                "id deveria ser invalido: {bad_id}"
            );
            assert!(add_provider(&dir, bad_id, "X", "https://a.exemplo.invalid").is_err());
        }
        assert!(is_valid_provider_id("groq-1.2_x"));
        for bad_url in [
            "",
            "ftp://a.exemplo.invalid",
            "nao-e-url",
            "https://",
            "https://a b.invalid",
            "http://",
        ] {
            assert!(
                !is_valid_base_url(bad_url),
                "url deveria ser invalida: {bad_url}"
            );
            assert!(add_provider(&dir, "p2", "P2", bad_url).is_err());
        }
        assert!(
            add_provider(&dir, "p2", "   ", "https://ok.exemplo.invalid").is_err(),
            "nome vazio"
        );
        assert!(update_provider(&dir, "nao-existe", "N", "https://ok.exemplo.invalid").is_err());
        assert!(remove_provider(&dir, "nao-existe").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reorder_and_set_enabled_shape_derive_chain() {
        let dir = test_dir("chain");
        add_provider(&dir, "a", "A", "https://a.exemplo.invalid").unwrap();
        add_provider(&dir, "b", "B", "https://b.exemplo.invalid").unwrap();
        add_provider(&dir, "c", "C", "https://c.exemplo.invalid").unwrap();
        let store = load_or_create(&dir).unwrap();
        let ids: Vec<&str> = derive_chain(&store)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["a", "b", "c"]);

        let store = reorder(&dir, "c", 1).expect("reorder c para 1");
        let ids: Vec<&str> = derive_chain(&store)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["c", "a", "b"]);
        let order_of = |id: &str| {
            store
                .providers
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.order)
                .unwrap_or(0)
        };
        assert_eq!(
            (order_of("c"), order_of("a"), order_of("b")),
            (1, 2, 3),
            "ordens renumeradas 1..=3"
        );

        let store = reorder(&dir, "a", 99).expect("reorder para o fim");
        let ids: Vec<&str> = derive_chain(&store)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["c", "b", "a"]);

        let store = set_enabled(&dir, "c", false).expect("desabilitar c");
        assert!(
            !store
                .providers
                .iter()
                .find(|p| p.id == "c")
                .unwrap()
                .enabled
        );
        let ids: Vec<&str> = derive_chain(&store)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["b", "a"], "derive_chain ignora desabilitados");

        let store = set_enabled(&dir, "c", true).expect("habilitar c");
        let ids: Vec<&str> = derive_chain(&store)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["c", "b", "a"]);

        // Reordenar nao muda next_order.
        assert_eq!(store.next_order, 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn credential_dpapi_roundtrip_without_plaintext_in_json() {
        let dir = test_dir("cred");
        add_provider(&dir, "p1", "P1", "https://a.exemplo.invalid").unwrap();
        let secret = "chave-secreta-de-teste-123";
        let store = set_credential(&dir, "p1", secret).expect("set credencial");
        let provider = &store.providers[0];
        assert!(provider.credential_dpapi.is_some());

        let raw = fs::read_to_string(providers_file(&dir)).unwrap();
        assert!(
            !raw.contains(secret),
            "providers.json nao pode conter a credencial em claro"
        );

        assert_eq!(
            get_credential(&dir, "p1").expect("get"),
            Some(secret.to_string())
        );

        let store = clear_credential(&dir, "p1").expect("clear");
        assert!(store.providers[0].credential_dpapi.is_none());
        assert_eq!(get_credential(&dir, "p1").expect("get apos clear"), None);
        let raw = fs::read_to_string(providers_file(&dir)).unwrap();
        assert!(
            !raw.contains("credential_dpapi"),
            "campo omitido quando ausente"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn get_credential_none_when_absent_and_errors_are_sanitized() {
        let dir = test_dir("nocred");
        add_provider(&dir, "p1", "P1", "https://a.exemplo.invalid").unwrap();
        assert_eq!(get_credential(&dir, "p1").expect("sem credencial"), None);
        assert!(set_credential(&dir, "p1", "").is_err(), "credencial vazia");
        assert!(set_credential(&dir, "nao-existe", "x").is_err());
        assert!(get_credential(&dir, "nao-existe").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_v1_is_migrated_to_v2_with_empty_aliases() {
        let dir = test_dir("migrate");
        let v1 = r#"{"schemaVersion":1,"next_order":2,"providers":[{"id":"p1","name":"P1","base_url":"https://a.exemplo.invalid/v1","enabled":true,"order":1,"created_at_ms":1,"created_at":"2026-01-01T00:00:00Z","updated_at_ms":1,"updated_at":"2026-01-01T00:00:00Z"}]}"#;
        fs::write(providers_file(&dir), v1).unwrap();
        let store = load_or_create(&dir).expect("migrar v1");
        assert_eq!(store.schema_version, PROVIDER_SCHEMA_VERSION);
        assert_eq!(store.providers.len(), 1);
        assert!(store.providers[0].model_aliases.is_empty());
        let raw = fs::read_to_string(providers_file(&dir)).unwrap();
        assert!(raw.contains(&format!("\"schemaVersion\": {PROVIDER_SCHEMA_VERSION}")));
        assert!(raw.contains("modelAliases"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_model_aliases_roundtrip_and_validation() {
        let dir = test_dir("aliases");
        add_provider(&dir, "p1", "P1", "https://a.exemplo.invalid/v1").unwrap();
        let mut aliases = BTreeMap::new();
        aliases.insert(" gpt-4 ".to_string(), " nemotron-3.5 ".to_string());
        let store = set_model_aliases(&dir, "p1", &aliases).expect("salvar aliases");
        assert_eq!(
            store.providers[0]
                .model_aliases
                .get("gpt-4")
                .map(String::as_str),
            Some("nemotron-3.5")
        );
        let raw = fs::read_to_string(providers_file(&dir)).unwrap();
        assert!(raw.contains("\"modelAliases\""));
        assert!(raw.contains("\"gpt-4\": \"nemotron-3.5\""));
        let reloaded = load_or_create(&dir).unwrap();
        assert_eq!(
            reloaded.providers[0].model_aliases,
            store.providers[0].model_aliases
        );

        let mut invalid = BTreeMap::new();
        invalid.insert("   ".to_string(), "x".to_string());
        assert!(
            set_model_aliases(&dir, "p1", &invalid).is_err(),
            "alias vazio"
        );
        let mut empty_target = BTreeMap::new();
        empty_target.insert("a".to_string(), "  ".to_string());
        assert!(
            set_model_aliases(&dir, "p1", &empty_target).is_err(),
            "modelo vazio"
        );
        assert!(set_model_aliases(&dir, "nao-existe", &BTreeMap::new()).is_err());

        let cleared = set_model_aliases(&dir, "p1", &BTreeMap::new()).expect("limpar");
        assert!(cleared.providers[0].model_aliases.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_providers_json_is_not_overwritten() {
        let dir = test_dir("corrupt");
        let raw = b"{ nao e json";
        fs::write(providers_file(&dir), raw).unwrap();
        assert!(load_or_create(&dir).is_err());
        assert_eq!(
            fs::read(providers_file(&dir)).unwrap(),
            raw,
            "arquivo preservado"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
