//! settings.toml is never lost: a malformed file is left as is (with a copy kept), and saving replaces it atomically.

use fyndyr::app::settings::*;
use std::fs;

#[test]
fn test_a_broken_settings_file_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let broken = "theme_name = \"Nord\"\nscale_factor = = 2\n";
    fs::write(&path, broken).unwrap();

    let (settings, problem) = Settings::load_from(&path);

    assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    assert_eq!(settings.theme_name, Settings::default().theme_name);
    let problem = problem.expect("the window is told");
    assert!(problem.contains("settings.toml.bad"), "{problem}");
}

#[test]
fn test_a_broken_settings_file_is_copied_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "nonsense [").unwrap();

    Settings::load_from(&path);
    let backup = bad_copy_path(&path);
    assert_eq!(backup, dir.path().join("settings.toml.bad"));
    assert_eq!(fs::read_to_string(&backup).unwrap(), "nonsense [");

    let before = fs::metadata(&backup).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    Settings::load_from(&path);
    assert_eq!(fs::metadata(&backup).unwrap().modified().unwrap(), before);
}

#[test]
fn test_settings_that_are_not_utf8_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, b"theme_name = \"\xff\"\n").unwrap();

    let (_, problem) = Settings::load_from(&path);

    assert!(problem.is_some());
    assert_eq!(fs::read(&path).unwrap(), b"theme_name = \"\xff\"\n");
}

#[test]
fn test_a_missing_settings_file_is_created_with_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fyndyr").join("settings.toml");

    let (settings, problem) = Settings::load_from(&path);

    assert!(problem.is_none());
    let written: Settings = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written.theme_name, settings.theme_name);
}

#[test]
fn test_a_good_settings_file_is_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "theme_name = \"Nord\"\n").unwrap();

    let (settings, problem) = Settings::load_from(&path);

    assert!(problem.is_none());
    assert_eq!(settings.theme_name, "Nord");
    assert!(!bad_copy_path(&path).exists());
}

#[test]
fn test_saving_replaces_the_file_and_leaves_no_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "theme_name = \"Nord\"\n").unwrap();

    let settings = Settings {
        theme_name: "Dracula".into(),
        ..Default::default()
    };
    settings.save_to(&path).unwrap();

    let (loaded, _) = Settings::load_from(&path);
    assert_eq!(loaded.theme_name, "Dracula");
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("settings.toml")]);
}

#[cfg(unix)]
#[test]
fn test_saving_keeps_the_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

    Settings::default().save_to(&path).unwrap();

    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
