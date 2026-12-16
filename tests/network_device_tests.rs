use fyndyr::hosts::network_device::*;
use std::sync::Once;

static INIT: Once = Once::new();

#[test]
fn test_logging() {
    init_logger();
    let device = NetworkDevice {
        name: "localhost".to_string(),
        ip: "127.0.0.1".to_string(),
        port: 22,
        fullname: None,
        service: None,
    };
    tracing::info!("Debug: {:?}", device);
    tracing::info!("Pretty: {:#?}", device);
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
