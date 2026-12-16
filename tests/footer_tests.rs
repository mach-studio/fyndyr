use fyndyr::ui::footer::format::*;
use std::path::{Path, PathBuf};

fn labels(components: &[PathComponent]) -> Vec<&str> {
    components.iter().map(|c| c.label.as_str()).collect()
}

fn paths(components: &[PathComponent]) -> Vec<PathBuf> {
    components.iter().map(|c| c.path.clone()).collect()
}

#[test]
fn test_breadcrumb_local() {
    let crumbs = breadcrumb(Path::new("/Users/kenny/Projects"), "mac-studio");
    assert_eq!(
        labels(&crumbs),
        ["mac-studio", "Users", "kenny", "Projects"]
    );
    assert_eq!(
        paths(&crumbs),
        ["/", "/Users", "/Users/kenny", "/Users/kenny/Projects"].map(PathBuf::from)
    );
}

#[test]
fn test_breadcrumb_root_and_trailing_slash() {
    let root = breadcrumb(Path::new("/"), "host");
    assert_eq!(labels(&root), ["host"]);
    assert_eq!(paths(&root), [PathBuf::from("/")]);
    let trailing = breadcrumb(Path::new("/tmp/"), "host");
    assert_eq!(labels(&trailing), ["host", "tmp"]);
}

#[test]
fn test_breadcrumb_sftp_keeps_host_in_paths() {
    let crumbs = breadcrumb(Path::new("sftp://192.168.1.5/home/pi"), "raspberrypi");
    assert_eq!(labels(&crumbs), ["raspberrypi", "home", "pi"]);
    assert_eq!(
        paths(&crumbs),
        [
            "sftp://192.168.1.5/",
            "sftp://192.168.1.5/home",
            "sftp://192.168.1.5/home/pi"
        ]
        .map(PathBuf::from)
    );
    let root = breadcrumb(Path::new("sftp://192.168.1.5"), "raspberrypi");
    assert_eq!(paths(&root), [PathBuf::from("sftp://192.168.1.5/")]);
}

#[test]
fn test_elide_leaves_short_paths_alone() {
    let crumbs = breadcrumb(Path::new("/Users/kenny"), "mac");
    assert_eq!(elide(crumbs.clone(), 200), crumbs);
}

#[test]
fn test_elide_collapses_middle_first() {
    let crumbs = breadcrumb(Path::new("/aaaaaaaa/bbbbbbbb/cccccccc/Projects"), "mac");

    let full = 3 + 4 * 8 + 5 * CRUMB_OVERHEAD_CHARS;
    let elided = elide(crumbs.clone(), full - 1);
    assert_eq!(
        labels(&elided),
        ["mac", ELLIPSIS, "bbbbbbbb", "cccccccc", "Projects"]
    );
    let elided = elide(crumbs.clone(), 40);
    assert_eq!(
        labels(&elided),
        ["mac", ELLIPSIS, ELLIPSIS, ELLIPSIS, "Projects"]
    );

    assert_eq!(paths(&elided), paths(&crumbs));
}

#[test]
fn test_elide_shortens_last_name_when_still_too_long() {
    let crumbs = breadcrumb(Path::new("/a/A very long folder name"), "mac");
    let elided = elide(crumbs, 30);
    let last = &elided.last().unwrap().label;
    assert!(last.ends_with(ELLIPSIS), "{last}");
    assert!(last.starts_with("A very"), "{last}");
    assert_eq!(elided[0].label, "mac");
    assert_eq!(elided[1].label, ELLIPSIS);
}

#[test]
fn test_status_text() {
    assert_eq!(
        status_text(18, Some(242_160_000_000)),
        "18 items, 242.16 GB available"
    );
    assert_eq!(status_text(1, None), "1 item");
}
