//! By default Fyndyr logs warnings and its own info messages, not every path it touches.
use fyndyr::utils::DEFAULT_LOG_FILTER;
use tracing_subscriber::EnvFilter;

#[test]
fn test_the_default_log_filter_is_quiet() {
    let parts: Vec<&str> = DEFAULT_LOG_FILTER.split(',').collect();
    assert_eq!(parts[0], "warn");
    assert!(parts.contains(&"fyndyr=info"));
    assert!(!DEFAULT_LOG_FILTER.contains("debug"));
    assert!(!DEFAULT_LOG_FILTER.contains("trace"));
}

#[test]
fn test_the_default_log_filter_parses() {
    assert!(EnvFilter::try_new(DEFAULT_LOG_FILTER).is_ok());
}

#[test]
fn test_no_model_dumps_are_logged() {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut pending = vec![std::path::PathBuf::from(src)];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for line in text.lines().filter(|l| l.contains("tracing::")) {
                    assert!(
                        !(line.contains("{:#?}") && line.contains(", model)")),
                        "{}: {line}",
                        path.display()
                    );
                }
            }
        }
    }
}
