use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::message_handlers::shared::*;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

/// A minimal JPEG: SOI, an APP0/JFIF segment, EOI.
const JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9,
];

/// Loads a thumbnail as a folder does, failing instead of hanging.
fn thumbnail(
    path: &Path,
) -> Result<(PathBuf, fyndyr::ui::path::icon::thumbnail::Thumbnail), String> {
    let (sender, receiver) = mpsc::channel();
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let fs: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
        let _ = sender.send(futures::executor::block_on(get_image_handle(fs, path)));
    });
    receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("the thumbnail load hung")
}

/// Reads a preview on another thread, failing if it hangs.
fn preview(path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = sender.send(FileSystemLocal::new().read_preview(&path, read));
    });
    receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("the preview read hung")
}

fn mkfifo(path: &Path) {
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` is a NUL-terminated C string that outlives the call.
    let made = unsafe { libc::mkfifo(name.as_ptr(), 0o644) };
    assert_eq!(made, 0);
}

#[test]
fn ordinary_images_still_load() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [("photo.jpg", JPEG), ("photo.jpeg", JPEG)] {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        let (loaded, _handle) = thumbnail(&path).unwrap();
        assert_eq!(loaded, path);
        assert_eq!(
            preview(&path, PreviewRead::Whole(MAX_IMAGE_PREVIEW_BYTES)).unwrap(),
            bytes
        );
    }
}

#[test]
fn ordinary_text_still_loads_its_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    fs::write(&path, "x".repeat(10_000)).unwrap();
    assert_eq!(
        preview(&path, PreviewRead::Prefix(2048)).unwrap().len(),
        2048
    );
}

#[test]
fn an_image_named_link_to_dev_zero_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pic.png");
    symlink("/dev/zero", &path).unwrap();
    assert!(thumbnail(&path).is_err());
    for read in [
        PreviewRead::Prefix(2048),
        PreviewRead::Whole(MAX_IMAGE_PREVIEW_BYTES),
    ] {
        assert_eq!(
            preview(&path, read).unwrap_err().kind,
            FsErrorKind::Unsupported
        );
    }
}

#[test]
fn a_link_to_a_real_image_is_refused_too() {
    // Previews never follow links: the target could be swapped for a device
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.jpg");
    fs::write(&real, JPEG).unwrap();
    let link = dir.path().join("link.jpg");
    symlink(&real, &link).unwrap();
    assert!(thumbnail(&real).is_ok());
    assert!(thumbnail(&link).is_err());
}

#[test]
fn devices_are_refused() {
    for read in [
        PreviewRead::Prefix(2048),
        PreviewRead::Whole(MAX_IMAGE_PREVIEW_BYTES),
    ] {
        assert_eq!(
            preview(Path::new("/dev/zero"), read).unwrap_err().kind,
            FsErrorKind::Unsupported
        );
    }
}

#[test]
fn a_named_pipe_named_like_an_image_is_refused_without_hanging() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("evil.png");
    mkfifo(&path);
    // Nothing writes to the pipe: opening it to read would wait forever
    assert!(thumbnail(&path).is_err());
    let text = dir.path().join("evil.txt");
    mkfifo(&text);
    assert_eq!(
        preview(&text, PreviewRead::Prefix(2048)).unwrap_err().kind,
        FsErrorKind::Unsupported
    );
}

#[test]
fn a_folder_named_like_an_image_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("album.png");
    fs::create_dir(&path).unwrap();
    assert!(thumbnail(&path).is_err());
}

#[test]
fn an_image_over_the_cap_is_skipped_unread() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.png");

    let file = fs::File::create(&path).unwrap();
    file.set_len(MAX_IMAGE_PREVIEW_BYTES + 1).unwrap();
    drop(file);
    let error = thumbnail(&path).unwrap_err();
    assert!(error.contains("larger than"), "{error}");

    let at_cap = dir.path().join("big.png");
    let file = fs::File::create(&at_cap).unwrap();
    file.set_len(MAX_IMAGE_PREVIEW_BYTES).unwrap();
    drop(file);
    assert_eq!(
        preview(&at_cap, PreviewRead::Whole(MAX_IMAGE_PREVIEW_BYTES))
            .unwrap()
            .len() as u64,
        MAX_IMAGE_PREVIEW_BYTES
    );
}
