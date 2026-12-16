//! Checks that what the AUR package installs from the source tree exists and is correct.
use std::path::Path;

fn read(path: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

#[test]
fn test_the_desktop_file_matches_the_app() {
    let desktop = String::from_utf8(read("assets/fyndyr.desktop")).unwrap();
    assert!(desktop.lines().any(|l| l == "Exec=fyndyr -- %F"));
    assert!(desktop.lines().any(|l| l == "MimeType=inode/directory;"));

    assert!(desktop.lines().any(|l| l == "StartupWMClass=fyndyr"));
    assert!(desktop.lines().any(|l| l == "Icon=fyndyr"));
}

#[test]
fn test_the_bundled_font_licenses_are_there() {
    assert!(String::from_utf8(read("assets/fonts/Inter-OFL.txt"))
        .unwrap()
        .contains("SIL Open Font License"));
    assert!(
        String::from_utf8(read("assets/fonts/SymbolsNerdFont-LICENSE.txt"))
            .unwrap()
            .contains("MIT License")
    );
}
