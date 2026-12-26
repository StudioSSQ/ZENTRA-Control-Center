//! Resolucao do endereco de bind do ZENTRA Core e abertura de listener.
//!
//! Padrao: loopback IPv4 (`127.0.0.1`) (D8). IPv6 (`loopback6` -> `[::1]`) e
//! IP literal nao-local sao opt-in; IP nao-local exige `allow_non_loopback` true.

use super::config::CoreConfig;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};

/// Resolve o endereco de bind a partir da configuracao.
/// Erros sao textos curtos e sanitizados (sem caminhos nem segredos).
pub fn resolve_bind_addr(config: &CoreConfig) -> Result<SocketAddr, String> {
    let bind = config.bind.trim();
    if bind.is_empty() {
        return Err("bind vazio: use \"loopback4\", \"loopback6\" ou um IP literal.".to_string());
    }
    let ip: IpAddr = match bind {
        "loopback4" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "loopback6" => IpAddr::V6(Ipv6Addr::LOCALHOST),
        other => other.parse::<IpAddr>().map_err(|_| {
            format!(
                "bind inválido: \"{other}\". Use \"loopback4\", \"loopback6\" ou um IP literal."
            )
        })?,
    };
    if !ip.is_loopback() && !config.allow_non_loopback {
        return Err(format!(
            "bind não-local bloqueado ({ip}): habilite allow_non_loopback para permitir."
        ));
    }
    Ok(SocketAddr::new(ip, config.port))
}

/// Abre o listener TCP no endereco resolvido. Nesta fatia nao ha servidor
/// nem thread de aceite: o chamador decide quando/encerrar o listener.
pub fn bind_listener(config: &CoreConfig) -> Result<TcpListener, String> {
    let addr = resolve_bind_addr(config)?;
    TcpListener::bind(addr).map_err(|e| format!("falha ao abrir o endereço {addr}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(bind: &str) -> CoreConfig {
        CoreConfig {
            bind: bind.to_string(),
            ..CoreConfig::default()
        }
    }

    #[test]
    fn resolves_loopback4() {
        let cfg = config("loopback4");
        let addr = resolve_bind_addr(&cfg).expect("loopback4 valido");
        assert_eq!(addr, "127.0.0.1:8765".parse::<SocketAddr>().unwrap());
        assert!(addr.ip().is_loopback());
    }

    #[test]
    fn resolves_loopback6() {
        let cfg = config("loopback6");
        let addr = resolve_bind_addr(&cfg).expect("loopback6 valido");
        assert_eq!(addr, "[::1]:8765".parse::<SocketAddr>().unwrap());
        assert!(addr.ip().is_loopback());
    }

    #[test]
    fn blocks_non_loopback_ip_without_flag() {
        let cfg = config("192.168.0.10");
        let err = resolve_bind_addr(&cfg).expect_err("nao-local bloqueado sem flag");
        assert!(err.contains("allow_non_loopback"));
    }

    #[test]
    fn allows_non_loopback_ip_with_flag() {
        let mut cfg = config("192.168.0.10");
        cfg.allow_non_loopback = true;
        let addr = resolve_bind_addr(&cfg).expect("nao-local liberado com flag");
        assert_eq!(addr, "192.168.0.10:8765".parse::<SocketAddr>().unwrap());
        assert!(!addr.ip().is_loopback());
    }

    #[test]
    fn rejects_invalid_ip_and_empty_bind() {
        assert!(resolve_bind_addr(&config("nao-e-ip")).is_err());
        assert!(resolve_bind_addr(&config("")).is_err());
        assert!(resolve_bind_addr(&config("   ")).is_err());
    }

    #[test]
    fn binds_ephemeral_loopback_addresses() {
        let mut cfg4 = config("loopback4");
        cfg4.port = 0;
        let listener4 = bind_listener(&cfg4).expect("bind 127.0.0.1:0");
        let addr4 = listener4.local_addr().expect("local addr v4");
        assert!(addr4.is_ipv4());
        assert!(addr4.ip().is_loopback());
        assert_ne!(addr4.port(), 0);

        let mut cfg6 = config("loopback6");
        cfg6.port = 0;
        let listener6 = bind_listener(&cfg6).expect("bind [::1]:0");
        let addr6 = listener6.local_addr().expect("local addr v6");
        assert!(addr6.is_ipv6());
        assert!(addr6.ip().is_loopback());
        assert_ne!(addr6.port(), 0);
    }
}
