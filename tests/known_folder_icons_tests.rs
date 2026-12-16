//! Which sidebar glyph and picture the known folders get, checking the choice, not the image bytes.
use fyndyr::services::persistence::sidebar::favorite_icon;
use fyndyr::ui::icons::{
    folder_kind, FolderKind, KnownFolders, DESKTOP_ICON, DOCUMENTS_ICON, DOWNLOADS_ICON,
    ENTRY_FAVORITE_ICON, HOME_ICON, MOVIES_ICON, MUSIC_ICON, PICTURES_ICON, PROJECTS_ICON,
};
use std::path::{Path, PathBuf};

const HOME: &str = "/home/kenny";

/// Returns the folders under Home that have both a sidebar glyph and a picture.
const HOME_FOLDERS: [(&str, char, FolderKind); 7] = [
    ("Desktop", DESKTOP_ICON, FolderKind::Desktop),
    ("Documents", DOCUMENTS_ICON, FolderKind::Documents),
    ("Downloads", DOWNLOADS_ICON, FolderKind::Downloads),
    ("Movies", MOVIES_ICON, FolderKind::Movies),
    ("Music", MUSIC_ICON, FolderKind::Music),
    ("Pictures", PICTURES_ICON, FolderKind::Pictures),
    ("Projects", PROJECTS_ICON, FolderKind::Projects),
];

fn home() -> PathBuf {
    PathBuf::from(HOME)
}

/// Returns known folders with no special folders and the Trash at a fixed place, so only names decide.
fn by_name_only() -> KnownFolders {
    KnownFolders {
        special: Vec::new(),
        trash: PathBuf::from("/home/kenny/.Trash"),
    }
}

fn kind(path: &str) -> FolderKind {
    folder_kind(Path::new(path), &by_name_only(), false)
}

#[test]
fn test_home_has_the_home_icon() {
    assert_eq!(favorite_icon(&home(), &home()), HOME_ICON);
}

#[test]
fn test_home_folders_have_their_own_icon() {
    for (name, glyph, _) in HOME_FOLDERS {
        assert_eq!(favorite_icon(&home().join(name), &home()), glyph, "{name}");
    }
}

#[test]
fn test_other_folders_have_the_favorite_icon() {
    for path in [
        "/Docs",
        "/Pics",
        "/home/kenny/Music/Music",
        "/home/kenny/Projects/fyndyr",
        "/Volumes/Backup/Documents",
        "/home/kenny/music",
        "/home/kenny/Library",
        "/home/other",
    ] {
        assert_eq!(
            favorite_icon(Path::new(path), &home()),
            ENTRY_FAVORITE_ICON,
            "{path}"
        );
    }
}

#[test]
fn test_home_folder_icons_are_all_different() {
    let mut glyphs: Vec<char> = HOME_FOLDERS.iter().map(|(_, glyph, _)| *glyph).collect();
    glyphs.extend([HOME_ICON, ENTRY_FAVORITE_ICON]);
    let count = glyphs.len();
    glyphs.sort_unstable();
    glyphs.dedup();
    assert_eq!(glyphs.len(), count);
}

#[test]
fn test_home_folders_have_their_own_picture() {
    for (name, _, picture) in HOME_FOLDERS {
        assert_eq!(kind(&format!("{HOME}/{name}")), picture, "{name}");
    }
}

#[test]
fn test_named_folders_match_in_any_case_anywhere() {
    for (path, picture) in [
        ("/home/kenny/desktop", FolderKind::Desktop),
        ("/Volumes/Backup/DOCUMENTS", FolderKind::Documents),
        ("/mnt/share/Downloads", FolderKind::Downloads),
        ("/home/kenny/Projects/fyndyr/projects", FolderKind::Projects),
        ("/home/kenny/PROJECTS", FolderKind::Projects),
        ("/Library", FolderKind::Library),
        ("/Users/Shared/Public", FolderKind::Public),
        ("/Users/kenny/movies", FolderKind::Movies),
        ("/Users/kenny/Music/Music", FolderKind::Music),
        ("/srv/pictures", FolderKind::Pictures),
    ] {
        assert_eq!(kind(path), picture, "{path}");
    }
}

#[test]
fn test_other_folders_have_the_plain_picture() {
    for path in [
        "/",
        "/Docs",
        "/home/kenny/Projects/fyndyr",
        "/home/kenny/Documents2",
        "/home/kenny/My Music",
        "/home/kenny/project",
        "/home/kenny/.Trash/Documents-old",
    ] {
        assert_eq!(kind(path), FolderKind::PlainFolder, "{path}");
    }
}

#[test]
fn test_trash_is_full_or_empty() {
    let known = by_name_only();
    assert_eq!(
        folder_kind(&known.trash, &known, true),
        FolderKind::TrashEmpty
    );
    assert_eq!(folder_kind(&known.trash, &known, false), FolderKind::Trash);

    let inside = known.trash.join("old");
    assert_eq!(folder_kind(&inside, &known, true), FolderKind::PlainFolder);
}

#[test]
fn test_special_folders_go_by_exact_path() {
    let known = KnownFolders {
        special: vec![
            (home(), FolderKind::Home),
            (home().join("Bilder"), FolderKind::Pictures),
        ],
        trash: home().join(".Trash"),
    };
    assert_eq!(folder_kind(&home(), &known, false), FolderKind::Home);
    assert_eq!(
        folder_kind(&home().join("Bilder"), &known, false),
        FolderKind::Pictures
    );

    assert_eq!(
        folder_kind(Path::new("/tmp/Bilder"), &known, false),
        FolderKind::PlainFolder
    );
    assert_eq!(
        folder_kind(Path::new("/srv/kenny"), &known, false),
        FolderKind::PlainFolder
    );
}

#[test]
fn test_a_special_folder_wins_over_its_name() {
    // Downloads set to ~/Desktop: the special folder's picture, not the name's
    let known = KnownFolders {
        special: vec![(home().join("Desktop"), FolderKind::Downloads)],
        trash: home().join(".Trash"),
    };
    let desktop = home().join("Desktop");
    assert_eq!(folder_kind(&desktop, &known, false), FolderKind::Downloads);
}

#[test]
fn test_os_folders_include_home() {
    let known = KnownFolders::from_os();
    if let Some(home) = dirs::home_dir() {
        assert_eq!(folder_kind(&home, &known, false), FolderKind::Home);
    }
    assert_eq!(
        folder_kind(&known.trash, &known, true),
        FolderKind::TrashEmpty
    );
}

/// Every SVG asset in `assets/icons` is a real SVG.
#[test]
fn test_every_icon_svg_is_an_svg() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let icons_dir = root.join("assets/icons");
    let mut svg_count = 0;

    for entry in std::fs::read_dir(&icons_dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();

        if path.extension().and_then(|ext| ext.to_str()) != Some("svg") {
            continue;
        }

        svg_count += 1;
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let mut text = text.trim_start_matches('\u{feff}').trim_start();

        loop {
            if let Some(rest) = text.strip_prefix("<?xml") {
                if let Some(end) = rest.find("?>") {
                    text = rest[end + 2..].trim_start();
                    continue;
                }
            }

            if let Some(rest) = text.strip_prefix("<!--") {
                if let Some(end) = rest.find("-->") {
                    text = rest[end + 3..].trim_start();
                    continue;
                }
            }

            break;
        }

        assert!(
            text.starts_with("<svg")
                && text[4..].starts_with(|c: char| c.is_whitespace() || c == '>'),
            "{} doesn't start with an SVG element",
            path.display()
        );
    }

    assert!(
        svg_count > 0,
        "no SVG icon assets were found in assets/icons"
    );
}
