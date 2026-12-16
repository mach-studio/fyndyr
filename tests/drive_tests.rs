use fyndyr::hosts::drive::*;
use std::sync::Once;

static INIT: Once = Once::new();

#[test]
fn test_debug() {
    init_logger();
    let drive = Drive {
        name: "localhost".to_string(),
        mount_point: "/home/kenny".to_string(),
        file_system: "ext4".to_string(),
        kind: "local".to_string(),
        drive_type: "".to_string(),
        is_removable: false,
        total_space: 0,
        available_space: 0,
        unmounted: false,
        label: String::new(),
    };
    tracing::info!("Debug: {:?}", drive);
    tracing::info!("Pretty: {:#?}", drive);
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
