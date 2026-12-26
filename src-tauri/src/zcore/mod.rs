//! Modulo base do ZENTRA Core (zcore) — Fatia 1.
//!
//! Nesta fatia existem apenas configuracao estatica (`core.json` + overrides
//! `ZENTRA_CORE_*`) e resolucao/abertura de bind em loopback. Nao ha servidor,
//! comandos Tauri nem UI; `enabled` e `false` por padrao e nada sobe sozinho.

pub mod auth;
pub mod bind;
pub mod config;
pub mod providers;
pub mod proxy;
pub mod runtime;
pub mod server;

pub use bind::{bind_listener, resolve_bind_addr};
pub use config::{load_core_config, CoreConfig};
