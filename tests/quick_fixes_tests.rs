use fyndyr::app::settings::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;

#[test]
fn test_create_file_makes_an_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Untitled file");
    FileSystemLocal::new().create_file(&path).unwrap();
    assert!(path.is_file());
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
}

#[test]
fn test_create_file_never_replaces_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "keep me").unwrap();
    assert!(FileSystemLocal::new().create_file(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep me");
}

#[test]
fn test_font_name_is_interned_once() {
    let first = intern_font_name("Inter");
    let second = intern_font_name(&String::from("Inter"));
    assert_eq!(first, "Inter");
    // Same leaked string both times, not a new copy per lookup
    assert!(std::ptr::eq(first, second));
    assert!(!std::ptr::eq(first, intern_font_name("Noto Sans")));
}

#[test]
fn test_default_font_is_the_bundled_inter() {
    use fyndyr::ui::fonts::DEFAULT_FAMILY;
    assert_eq!(DEFAULT_FAMILY, "Inter");
    assert_eq!(Settings::default().font_family_name, DEFAULT_FAMILY);
}

#[test]
fn test_bundled_ui_font_is_inter_under_the_ofl() {
    use fyndyr::ui::fonts::*;
    for font in [DEFAULT_REGULAR, DEFAULT_SEMIBOLD] {
        assert_eq!(&font[..4], &[0, 1, 0, 0]);
        assert!(font.windows(10).any(|w| w == b"\0I\0n\0t\0e\0r"));
    }
    let ofl = include_str!("../assets/fonts/Inter-OFL.txt");
    assert!(ofl.contains("SIL Open Font License, Version 1.1"));
}
