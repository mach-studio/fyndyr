use fyndyr::utils::*;
use std::path::PathBuf;
use std::sync::Once;

static INIT: Once = Once::new();

#[test]
fn test_build_sftp_path() {
    init_logger();
    let path = build_sftp_path("192.168.1.100", "/Users/kenny");
    assert_eq!(path, PathBuf::from("sftp://192.168.1.100/Users/kenny"));
}

#[test]
fn test_format_size() {
    init_logger();
    assert_eq!(format_size(1024), "1.02 KB");
}

#[test]
fn test_format_size_zero() {
    init_logger();
    assert_eq!(format_size(0), "0 B");
}

pub fn init_logger() {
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
