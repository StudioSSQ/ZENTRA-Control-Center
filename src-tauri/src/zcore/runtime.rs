//! Ciclo de vida do ZENTRA Core (Fatia 5a): estado em memoria + `start`,
//! `stop` e `status` como funcoes Rust. Sem Tauri commands, sem UI e sem
//! auto-start (Fatias 5b/6).
//!
//! Modelo de estado: `CoreRuntime` e `Arc` com dois cadeados:
//! - `tokio::sync::Mutex<RuntimeInner>` serializa `start`/`stop` (segurado
//!   durante o await do servidor e do encerramento);
//! - `std::sync::Mutex<CoreState>` guarda um retrato do estado para `status()`
//!   sincrono e nao-bloqueante (nunca segurado durante await).
//!
//! Decisao sobre `config.enabled`: `start()` manual NAO consulta `enabled`.
//! O start manual e explicito do usuario/chamador; `enabled` e a politica de
//! auto-start (Fatia 6+), onde o Core sobe sozinho no boot do app.

use crate::zcore::auth::TokenState;
use crate::zcore::config::CoreConfig;
use crate::zcore::providers::ProviderStore;
use crate::zcore::server::{self, ServerHandle};
use serde::Serialize;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::Mutex as AsyncMutex;

/// Estado do Core. Serializavel para a UI na Fatia 5b.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CoreState {
    Stopped,
    Running { addr: SocketAddr },
    Error(String),
}

/// Retrato serializavel e plano do estado para consumidores (UI/status).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CoreStatus {
    /// `"stopped"` | `"running"` | `"error"`.
    pub state: String,
    /// Endereco real quando em execucao (ex.: `127.0.0.1:8765`).
    pub addr: Option<String>,
    /// Mensagem sanitizada quando `state == "error"`.
    pub error: Option<String>,
}

impl CoreStatus {
    pub fn from_state(state: &CoreState) -> Self {
        match state {
            CoreState::Stopped => Self {
                state: "stopped".to_string(),
                addr: None,
                error: None,
            },
            CoreState::Running { addr } => Self {
                state: "running".to_string(),
                addr: Some(addr.to_string()),
                error: None,
            },
            CoreState::Error(message) => Self {
                state: "error".to_string(),
                addr: None,
                error: Some(message.clone()),
            },
        }
    }
}

struct RuntimeInner {
    state: CoreState,
    handle: Option<ServerHandle>,
    root: Option<PathBuf>,
}

/// Estado de ciclo de vida do Core (clone barato: compartilha o Arc).
#[derive(Clone)]
pub struct CoreRuntime {
    inner: Arc<AsyncMutex<RuntimeInner>>,
    snapshot: Arc<StdMutex<CoreState>>,
}

impl CoreRuntime {
    /// Comeca sempre `Stopped`.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(AsyncMutex::new(RuntimeInner {
                state: CoreState::Stopped,
                handle: None,
                root: None,
            })),
            snapshot: Arc::new(StdMutex::new(CoreState::Stopped)),
        }
    }

    fn publish(&self, state: &CoreState) {
        if let Ok(mut guard) = self.snapshot.lock() {
            *guard = state.clone();
        }
    }
}

impl Default for CoreRuntime {
    fn default() -> Self {
        Self::new()
    }
}

fn record_event(root: Option<&Path>, level: &str, operation: &str, result: &str, detail: &str) {
    if let Some(root) = root {
        crate::diagnostics::record(root, level, "core", "runtime", operation, result, detail);
    }
}

/// Inicia o Core (manual). Idempotente: se ja estiver `Running`, devolve o
/// status atual sem subir outro servidor. Nao consulta `config.enabled`.
/// Erro de bind/loopback vira `CoreState::Error(msg)` + evento
/// `core-start-failed` e devolve `Err(msg)` (msg sanitizada).
pub async fn start(
    runtime: &CoreRuntime,
    root: &Path,
    config: &CoreConfig,
    store: &ProviderStore,
    token_state: &TokenState,
) -> Result<CoreStatus, String> {
    let mut inner = runtime.inner.lock().await;
    if matches!(inner.state, CoreState::Running { .. }) && inner.handle.is_some() {
        return Ok(CoreStatus::from_state(&inner.state));
    }
    inner.root = Some(root.to_path_buf());
    match server::start_server(root, config, store.clone(), token_state.clone()).await {
        Ok(handle) => {
            let addr = handle.addr;
            inner.handle = Some(handle);
            inner.state = CoreState::Running { addr };
            runtime.publish(&inner.state);
            record_event(
                inner.root.as_deref(),
                "info",
                "core-started",
                "success",
                &format!("Core iniciado em {addr}."),
            );
            Ok(CoreStatus::from_state(&inner.state))
        }
        Err(message) => {
            inner.handle = None;
            inner.state = CoreState::Error(message.clone());
            runtime.publish(&inner.state);
            record_event(
                inner.root.as_deref(),
                "error",
                "core-start-failed",
                "failure",
                &format!("Falha ao iniciar o Core: {message}"),
            );
            Err(message)
        }
    }
}

/// Para o Core. Se ja estiver parado (sem handle), e no-op e devolve o status.
/// Erro no encerramento vira `CoreState::Error(msg)` + evento
/// `core-stop-failed` e devolve `Err(msg)`.
pub async fn stop(runtime: &CoreRuntime) -> Result<CoreStatus, String> {
    let mut inner = runtime.inner.lock().await;
    let Some(handle) = inner.handle.take() else {
        if inner.state != CoreState::Stopped {
            inner.state = CoreState::Stopped;
            runtime.publish(&inner.state);
            record_event(
                inner.root.as_deref(),
                "info",
                "core-stopped",
                "success",
                "Core já estava sem servidor ativo.",
            );
        }
        return Ok(CoreStatus::from_state(&inner.state));
    };
    match server::stop_server(handle).await {
        Ok(()) => {
            inner.state = CoreState::Stopped;
            runtime.publish(&inner.state);
            record_event(
                inner.root.as_deref(),
                "info",
                "core-stopped",
                "success",
                "Core encerrado.",
            );
            Ok(CoreStatus::from_state(&inner.state))
        }
        Err(message) => {
            inner.state = CoreState::Error(message.clone());
            runtime.publish(&inner.state);
            record_event(
                inner.root.as_deref(),
                "error",
                "core-stop-failed",
                "failure",
                &format!("Falha ao encerrar o Core: {message}"),
            );
            Err(message)
        }
    }
}

/// Retrato sincrono e nao-bloqueante do estado atual.
pub fn status(runtime: &CoreRuntime) -> CoreStatus {
    match runtime.snapshot.lock() {
        Ok(guard) => CoreStatus::from_state(&guard),
        Err(_) => CoreStatus {
            state: "error".to_string(),
            addr: None,
            error: Some("Estado do Core indisponível.".to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn test_root(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "zentra-zcore-runtime-{}-{}-{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn test_config() -> CoreConfig {
        CoreConfig {
            enabled: false,
            port: 0,
            bind: "127.0.0.1".to_string(),
            allow_non_loopback: false,
        }
    }

    fn token_state() -> TokenState {
        TokenState {
            token: TOKEN.to_string(),
            created_at_ms: 1,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            rotated_at_ms: 1,
            rotated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(2))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client")
    }

    #[tokio::test]
    async fn start_and_stop_transition_states() {
        let root = test_root("lifecycle");
        let store = crate::zcore::providers::load_or_create(&root).unwrap();
        let runtime = CoreRuntime::new();
        assert_eq!(
            status(&runtime),
            CoreStatus {
                state: "stopped".into(),
                addr: None,
                error: None
            }
        );

        let running = start(&runtime, &root, &test_config(), &store, &token_state())
            .await
            .expect("start");
        assert_eq!(running.state, "running");
        let addr = running.addr.clone().expect("addr");
        assert!(running.error.is_none());

        // /health responde sem auth.
        let resp = client()
            .get(format!("http://{addr}/health"))
            .send()
            .await
            .expect("health");
        assert_eq!(resp.status(), 200);

        let snapshot = status(&runtime);
        assert_eq!(snapshot.state, "running");
        assert_eq!(snapshot.addr, Some(addr.clone()));

        let stopped = stop(&runtime).await.expect("stop");
        assert_eq!(
            stopped,
            CoreStatus {
                state: "stopped".into(),
                addr: None,
                error: None
            }
        );
        // stop com Core ja parado e no-op.
        assert_eq!(stop(&runtime).await.expect("stop no-op").state, "stopped");

        // Depois de parar, /health nao responde mais.
        let after = client().get(format!("http://{addr}/health")).send().await;
        assert!(after.is_err(), "health deveria falhar com o Core parado");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn start_twice_is_idempotent() {
        let root = test_root("idempotent");
        let store = crate::zcore::providers::load_or_create(&root).unwrap();
        let runtime = CoreRuntime::new();
        let first = start(&runtime, &root, &test_config(), &store, &token_state())
            .await
            .expect("start 1");
        let second = start(&runtime, &root, &test_config(), &store, &token_state())
            .await
            .expect("start 2");
        assert_eq!(second.state, "running");
        assert_eq!(
            second.addr, first.addr,
            "segundo start devolve o mesmo listener"
        );
        stop(&runtime).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn bind_error_sets_error_state_and_allows_retry() {
        let root = test_root("binderr");
        let store = crate::zcore::providers::load_or_create(&root).unwrap();
        let runtime = CoreRuntime::new();
        // Porta ocupada por outro listener.
        let blocker = std::net::TcpListener::bind("127.0.0.1:0").expect("dummy listener");
        let port = blocker.local_addr().unwrap().port();
        let mut config = test_config();
        config.port = port;

        let result = start(&runtime, &root, &config, &store, &token_state()).await;
        assert!(result.is_err(), "bind ocupado deve falhar");
        let snapshot = status(&runtime);
        assert_eq!(snapshot.state, "error");
        assert!(snapshot.addr.is_none());
        let message = snapshot.error.expect("mensagem de erro");
        assert!(!message.is_empty());

        // Liberando a porta, um novo start funciona (Error nao e terminal).
        drop(blocker);
        let retry = start(&runtime, &root, &config, &store, &token_state())
            .await
            .expect("retry apos liberar a porta");
        assert_eq!(retry.state, "running");
        assert_eq!(retry.addr, Some(format!("127.0.0.1:{port}")));
        stop(&runtime).await.expect("stop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn runtime_records_events_in_diagnostics() {
        let root = test_root("events");
        std::fs::write(
            root.join("settings.json"),
            br#"{"diagnosticsEnabled":true,"diagnosticsLevel":"debug"}"#,
        )
        .unwrap();
        let store = crate::zcore::providers::load_or_create(&root).unwrap();
        let runtime = CoreRuntime::new();
        start(&runtime, &root, &test_config(), &store, &token_state())
            .await
            .expect("start");
        stop(&runtime).await.expect("stop");
        let log = std::fs::read_to_string(root.join("logs").join("diagnostics.log"))
            .expect("diagnostics.log");
        assert!(
            log.contains("core-started"),
            "evento core-started registrado"
        );
        assert!(
            log.contains("core-stopped"),
            "evento core-stopped registrado"
        );
        assert!(!log.contains(TOKEN), "token nunca vai para o log");
        let _ = std::fs::remove_dir_all(&root);
    }
}
