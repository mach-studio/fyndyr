use fyndyr::hosts::connection::*;
use fyndyr::hosts::drive::*;
use fyndyr::hosts::host::*;
use std::sync::Once;

static INIT: Once = Once::new();

#[test]
fn test_debug() {
    init_logger();
    let host_connection = HostConnection::Disconnected {
        host: Host {
            name: "localhost".to_string(),
            ip: "127.0.0.1".to_string(),
            port: 22,
            active_drive: Drive::default(),
            drives: Vec::new(),
        },
    };
    tracing::info!("Debug: {:?}", host_connection);
    tracing::info!("Pretty: {:#?}", host_connection);
    let result = true;
    assert!(result);
}

fn init_logger() {
    INIT.call_once(|| {
        tracing_subscriber::fmt()
            .with_test_writer()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_line_number(true)
            .without_time()
            .with_target(true)
            .with_ansi(true)
            .compact()
            .init();
    });
}
