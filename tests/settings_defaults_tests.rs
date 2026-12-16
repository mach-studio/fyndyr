//! Checks that tests/fixtures/settings.toml only uses real settings and agrees with the built-in ones.
use fyndyr::app::settings::Settings;
use std::path::Path;

fn factory_defaults() -> toml::Table {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings.toml");
    toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn built_in_defaults() -> toml::Table {
    toml::Table::try_from(Settings::default()).unwrap()
}

#[test]
fn test_every_factory_default_is_a_real_setting() {
    let built_in = built_in_defaults();
    for key in factory_defaults().keys() {
        assert!(
            built_in.contains_key(key),
            "{key} isn't a setting in settings.rs"
        );
    }
}

#[test]
fn test_the_factory_defaults_match_the_built_in_ones() {
    let built_in = built_in_defaults();
    for (key, value) in factory_defaults() {
        assert_eq!(
            Some(&value),
            built_in.get(&key),
            "{key} differs from Settings::default()"
        );
    }
}

#[test]
fn test_only_home_dir_is_left_out() {
    // home_dir is per user, so it defaults to their own home
    let factory = factory_defaults();
    let missing: Vec<_> = built_in_defaults()
        .keys()
        .filter(|k| !factory.contains_key(*k))
        .cloned()
        .collect();
    assert_eq!(missing, ["home_dir"]);
}
