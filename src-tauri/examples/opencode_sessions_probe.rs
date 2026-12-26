//! Sonda manual somente-leitura das sessoes do OpenCode via API HTTP local.
//! Uso: cargo run --example opencode_sessions_probe
//! Imprime apenas contagens/metadados; nunca imprime titulos nem conteudo.

use zentra_control_center_lib::connectivity::list_opencode_sessions;

fn main() {
    match list_opencode_sessions(Some(20)) {
        Ok(list) => {
            println!(
                "sessions_returned={} checked_at_ms={}",
                list.returned, list.checked_at_ms
            );
            for s in &list.sessions {
                println!(
                    "id_len={} title_chars={} created_at_ms={:?} updated_at_ms={:?} provider={:?} model={:?}",
                    s.id.len(),
                    s.title.chars().count(),
                    s.created_at_ms,
                    s.updated_at_ms,
                    s.provider_id,
                    s.model_id
                );
            }
        }
        Err(e) => {
            eprintln!("erro: {e}");
            std::process::exit(1);
        }
    }
}
