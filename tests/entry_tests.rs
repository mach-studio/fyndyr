use fyndyr::file_systems::entry::*;
use std::path::PathBuf;

use std::sync::Once;

static INIT: Once = Once::new();

#[test]
fn test_debug() {
    init_logger();
    let entry = FileSystemEntry {
        path: PathBuf::from("/home/kenny"),
        ..Default::default()
    };
    tracing::info!("Debug: {:?}", entry);
    tracing::info!("Pretty: {:#?}", entry);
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
