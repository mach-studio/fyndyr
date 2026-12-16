//! Checks Compress archives with Info-ZIP's `unzip`: `unzip -t` finds no errors, and extraction restores the input.
//! Skipped where `unzip` isn't installed. Names too long for ZIP fail rather than being cut.
use fyndyr::file_systems::local::*;
use fyndyr::services::file_ops::compress::*;
use fyndyr::services::file_ops::progress::*;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::process::Command;

fn have_unzip() -> bool {
    Command::new("unzip")
        .arg("-v")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Returns bytes that don't compress much (xorshift).
fn noise(len: usize) -> Vec<u8> {
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn make_tree(root: &Path) {
    let project = root.join("project");
    fs::create_dir_all(project.join("src/deep/er")).unwrap();
    fs::create_dir(project.join("empty")).unwrap();
    fs::write(project.join("README.md"), "# hi\n".repeat(1000)).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("src/deep/er/zero"), "").unwrap();
    fs::write(
        project.join("src/deep/er/noise.bin"),
        noise(3 * 1024 * 1024 + 17),
    )
    .unwrap();
    fs::write(project.join("Café ☕.txt"), "unicode").unwrap();
    let tool = project.join("run.sh");
    fs::write(&tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    symlink("src/main.rs", project.join("link")).unwrap();
}

fn compress(root: &Path) -> std::path::PathBuf {
    let report = run_compress(
        &FileSystemLocal::new(),
        &[root.join("project")],
        root,
        &CancelFlag::new(),
        |_| {},
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    report.created[0].clone()
}

#[test]
fn test_unzip_finds_no_errors() {
    if !have_unzip() {
        eprintln!("unzip isn't installed; skipped");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    make_tree(dir.path());
    let archive = compress(dir.path());

    let out = Command::new("unzip")
        .arg("-t")
        .arg(&archive)
        .output()
        .unwrap();

    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("No errors detected"), "{text}");
}

#[test]
fn test_unzip_gives_back_what_went_in() {
    if !have_unzip() {
        eprintln!("unzip isn't installed; skipped");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    make_tree(dir.path());
    let archive = compress(dir.path());
    let out = dir.path().join("out");

    let status = Command::new("unzip")
        .arg("-q")
        .arg(&archive)
        .arg("-d")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());

    let a = dir.path().join("project");
    let b = out.join("project");
    for file in [
        "README.md",
        "src/main.rs",
        "src/deep/er/zero",
        "src/deep/er/noise.bin",
        "Café ☕.txt",
        "run.sh",
    ] {
        assert_eq!(
            fs::read(a.join(file)).unwrap(),
            fs::read(b.join(file)).unwrap(),
            "{file}"
        );
    }
    assert!(b.join("empty").is_dir());
    assert_eq!(
        fs::read_link(b.join("link")).unwrap(),
        Path::new("src/main.rs")
    );
    let mode = fs::metadata(b.join("run.sh")).unwrap().permissions().mode();
    assert_ne!(mode & 0o100, 0, "{mode:o}");
}

#[test]
fn test_names_too_long_for_zip_are_refused() {
    assert_eq!(MAX_ENTRY_NAME_BYTES, 65_535);
    assert!(check_entry_name(&vec![b'a'; 65_535]).is_ok());
    let error = check_entry_name(&vec![b'a'; 65_536]).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);

    let parts: Vec<OsString> = (0..300).map(|_| OsString::from("x".repeat(250))).collect();
    let (name, utf8) = archive_entry_name(&parts, false);
    assert!(utf8);
    assert!(name.len() > MAX_ENTRY_NAME_BYTES);
    assert!(check_entry_name(&name).is_err());
}
