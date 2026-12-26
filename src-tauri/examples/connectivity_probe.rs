//! Sonda manual da camada de conectividade (nao faz parte do aplicativo).
//! Uso: cargo run --example connectivity_probe

use zentra_control_center_lib::connectivity::{scan_inventory, verify_connection};

fn main() {
    let inv = scan_inventory();
    println!("warnings: {:?}", inv.warnings);
    for c in &inv.clients {
        println!(
            "{} | detected={} | version={:?} ({:?}) | running={} pids={:?} ports={:?} | steps={:?}",
            c.manifest.display_name,
            c.detected,
            c.version,
            c.version_source,
            c.process_running,
            c.process_ids,
            c.listening_ports,
            c.status_steps
        );
        println!("  install: {:?}", c.install_path);
        println!("  config: {:?}", c.config_paths);
        println!("  data: {:?}", c.data_paths);
        let v = verify_connection(&c.manifest.id);
        println!(
            "  verify supported={} verified={} method={:?} sessions={:?}",
            v.supported, v.verified, v.method, v.sessions_visible
        );
        println!("  verify detail: {}", v.detail);
    }
}
