use fyndyr::services::file_ops::names::*;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};

fn copy(name: &str, is_dir: bool, n: usize) -> OsString {
    copy_name(OsStr::new(name), is_dir, n)
}

fn taken<'a>(names: &'a [&str]) -> impl FnMut(&OsStr) -> bool + 'a {
    let set: HashSet<&OsStr> = names.iter().map(OsStr::new).collect();
    move |name| set.contains(name)
}

#[test]
fn test_copy_names_are_finder_style() {
    assert_eq!(copy("a.txt", false, 1), "a copy.txt");
    assert_eq!(copy("a.txt", false, 2), "a copy 2.txt");
    assert_eq!(copy("Folder", true, 1), "Folder copy");
    assert_eq!(copy("Folder", true, 3), "Folder copy 3");
    assert_eq!(copy("README", false, 1), "README copy");
}

#[test]
fn test_dot_files_and_extensions() {
    assert_eq!(copy(".bashrc", false, 1), ".bashrc copy");
    assert_eq!(copy(".config.toml", false, 1), ".config copy.toml");
    assert_eq!(copy("a.tar.gz", false, 1), "a.tar copy.gz");
    assert_eq!(copy("trailing.", false, 1), "trailing. copy");

    assert_eq!(copy("v1.2", true, 1), "v1.2 copy");
}

#[test]
fn test_copies_of_copies_count_up() {
    assert_eq!(copy("a copy.txt", false, 2), "a copy 2.txt");
    assert_eq!(copy("a copy 2.txt", false, 3), "a copy 3.txt");

    assert_eq!(copy("my copy x.txt", false, 1), "my copy x copy.txt");
    assert_eq!(copy(" copy", false, 1), " copy copy");
}

#[test]
fn test_duplicate_name_skips_taken() {
    assert_eq!(
        duplicate_name(OsStr::new("a.txt"), false, taken(&[])).unwrap(),
        "a copy.txt"
    );
    assert_eq!(
        duplicate_name(OsStr::new("a.txt"), false, taken(&["a copy.txt"])).unwrap(),
        "a copy 2.txt"
    );
    assert_eq!(
        duplicate_name(
            OsStr::new("a copy.txt"),
            false,
            taken(&["a copy.txt", "a copy 2.txt"])
        )
        .unwrap(),
        "a copy 3.txt"
    );
}

#[test]
fn test_available_name_keeps_a_free_name() {
    assert_eq!(
        available_name(OsStr::new("a.txt"), false, taken(&[])).unwrap(),
        "a.txt"
    );
    assert_eq!(
        available_name(OsStr::new("a.txt"), false, taken(&["a.txt"])).unwrap(),
        "a copy.txt"
    );
}

#[test]
fn test_gives_up_when_everything_is_taken() {
    assert_eq!(duplicate_name(OsStr::new("a"), false, |_| true), None);
    assert_eq!(untitled_name("Untitled folder", |_| true), None);
}

#[test]
fn test_untitled_names() {
    assert_eq!(
        untitled_name("Untitled folder", taken(&[])).unwrap(),
        "Untitled folder"
    );
    assert_eq!(
        untitled_name(
            "Untitled folder",
            taken(&["Untitled folder", "Untitled folder 2"])
        )
        .unwrap(),
        "Untitled folder 3"
    );
}

#[cfg(unix)]
#[test]
fn test_non_utf8_names_are_kept() {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let name = OsStr::from_bytes(b"caf\xe9.txt");
    let copy = copy_name(name, false, 1).into_vec();
    assert_eq!(copy, b"caf\xe9 copy.txt");
}

#[test]
fn test_validate_file_name() {
    assert_eq!(validate_file_name("notes.txt"), Ok("notes.txt"));
    assert_eq!(validate_file_name(" spaced "), Ok(" spaced "));
    assert_eq!(validate_file_name(""), Err(NameError::Empty));
    assert_eq!(validate_file_name("   "), Err(NameError::Empty));
    assert_eq!(validate_file_name("."), Err(NameError::Reserved));
    assert_eq!(validate_file_name(".."), Err(NameError::Reserved));
    assert_eq!(validate_file_name("a/b"), Err(NameError::ContainsSlash));
    assert_eq!(validate_file_name("a\0b"), Err(NameError::ContainsNul));
    assert_eq!(
        validate_file_name(&"x".repeat(256)),
        Err(NameError::TooLong)
    );
    assert!(validate_file_name(&"x".repeat(255)).is_ok());
}
