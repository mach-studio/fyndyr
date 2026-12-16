use fyndyr::app::model::*;
use fyndyr::app::settings::*;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::search::query::*;
use fyndyr::ui::path::icon::size::*;
use fyndyr::ui::search::state::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

#[test]
fn test_search_defaults_to_the_current_folder() {
    let settings = Settings::default();
    assert_eq!(settings.search_scope, SearchScope::Folder);

    let old: Settings = toml::from_str("theme_name = \"Nord\"\n").unwrap();
    assert_eq!(old.search_scope, SearchScope::Folder);
}

#[test]
fn test_the_search_scope_is_read_from_settings_toml() {
    let settings: Settings = toml::from_str("search_scope = \"this_computer\"\n").unwrap();
    assert_eq!(settings.search_scope, SearchScope::Computer);

    let saved = toml::to_string(&settings).unwrap();
    assert!(
        saved.contains("search_scope = \"this_computer\""),
        "{saved}"
    );
}

#[test]
fn test_a_misspelt_setting_falls_back_without_losing_the_others() {
    let settings: Settings = toml::from_str(
        "theme_name = \"Nord\"\nsearch_scope = 3\n\
         download_cache_max_mib = -5\nclear_download_cache_on_quit = \"yes\"\n",
    )
    .unwrap();
    assert_eq!(settings.theme_name, "Nord");
    assert_eq!(settings.search_scope, SearchScope::Folder);
    assert_eq!(
        settings.download_cache_max_mib,
        DEFAULT_DOWNLOAD_CACHE_MAX_MIB
    );
    assert!(!settings.clear_download_cache_on_quit);
}

/// A settings.toml that still has the removed `search_mode` key loads, keeps its other settings,
/// and keeps the old line when saved.
#[test]
fn test_a_settings_file_with_the_old_search_mode_still_loads() {
    let dir = TempDir::new().unwrap();
    for value in ["\"contents\"", "\"filenames\"", "\"content\"", "3"] {
        let path = dir.path().join("settings.toml");
        let text = format!(
            "theme_name = \"Nord\"\nsearch_mode = {value}\nsearch_scope = \"this_computer\"\n"
        );
        fs::write(&path, &text).unwrap();

        let (mut settings, problem) = Settings::load_from(&path);
        assert_eq!(problem, None, "search_mode = {value}");
        assert_eq!(settings.theme_name, "Nord");
        assert_eq!(settings.search_scope, SearchScope::Computer);
        assert!(!bad_copy_path(&path).exists());

        settings.show_hidden_files = true;
        settings
            .save_keys_to(&path, &["show_hidden_files"])
            .unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("show_hidden_files = true"), "{saved}");
        assert!(saved.contains(&format!("search_mode = {value}")), "{saved}");
        assert_eq!(Settings::load_from(&path).1, None);
    }
}

#[test]
fn test_new_settings_files_have_no_search_mode() {
    let saved = toml::to_string(&Settings::default()).unwrap();
    assert!(!saved.contains("search_mode"), "{saved}");
    let factory = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings.toml"),
    )
    .unwrap();
    assert!(!factory.contains("search_mode"), "{factory}");
    toml::from_str::<Settings>(&factory).unwrap();
}

#[test]
fn test_a_new_window_starts_with_the_search_scope_and_filenames() {
    let settings = Settings {
        search_scope: SearchScope::Computer,
        ..Settings::default()
    };
    let model = Fyndyr::new(&settings);
    assert_eq!(model.search.mode, SearchMode::Name);
    assert_eq!(model.search.scope, SearchScope::Computer);
}

#[test]
fn test_closing_a_search_returns_to_filenames_and_keeps_the_scope() {
    let mut search = SearchState::new(SearchScope::Computer);
    search.edit("beach".to_string());
    search.choose(SearchMode::Contents);
    search.contents_opt_in = true;
    search.scope = SearchScope::Folder;
    search.close();
    assert_eq!(search.mode, SearchMode::Name);
    assert!(!search.contents_opt_in);

    assert_eq!(search.scope, SearchScope::Folder);
}

#[test]
fn test_icon_sizes_step_through_finder_like_sizes() {
    assert_eq!(IconSize::default(), IconSize::Medium);
    let pixels: Vec<u32> = IconSize::ALL.iter().map(|s| s.pixels()).collect();
    assert_eq!(pixels, [32, 48, 64, 96, 128]);
    assert_eq!(IconSize::Medium.bigger(), Some(IconSize::Large));
    assert_eq!(IconSize::Medium.smaller(), Some(IconSize::Small));
    assert_eq!(IconSize::ExtraLarge.bigger(), None);
    assert_eq!(IconSize::ExtraSmall.smaller(), None);
    assert_eq!(IconSize::nearest(70.0), IconSize::Medium);
    assert_eq!(IconSize::nearest(f32::NAN), IconSize::Medium);
}

#[test]
fn test_every_part_of_a_tile_grows_with_the_icon_size() {
    for pair in IconSize::ALL.windows(2) {
        let (small, big) = (pair[0].tile(), pair[1].tile());
        assert!(big.folder_icon > small.folder_icon);
        assert!(big.thumb_width > small.thumb_width);
        assert!(big.thumb_height > small.thumb_height);
        assert!(big.item_height > small.item_height);
        assert!(big.min_item_width >= small.min_item_width);
    }

    assert!(IconSize::ExtraSmall.tile().min_item_width >= 120.0);
}

/// Creates a copy of `bytes` bytes downloaded `age` ago, in `root/<host>/<hash>/`.
fn cached(root: &Path, host: &str, hash: &str, bytes: usize, age: Duration) -> PathBuf {
    let folder = root.join(host).join(hash);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("file.bin"), vec![0u8; bytes]).unwrap();
    set_age(&folder, age);
    folder
}

fn set_age(path: &Path, age: Duration) {
    let when = SystemTime::now() - age;
    fs::File::open(path).unwrap().set_modified(when).unwrap();
}

const HOUR: Duration = Duration::from_secs(3600);

#[test]
fn test_download_cache_defaults_are_a_2_gib_cap_kept_on_quit() {
    let settings = Settings::default();
    assert_eq!(settings.download_cache_max_mib, 2048);
    assert_eq!(settings.download_cache_max_bytes(), Some(2 << 30));
    assert!(!settings.clear_download_cache_on_quit);

    let unlimited: Settings = toml::from_str("download_cache_max_mib = 0\n").unwrap();
    assert_eq!(unlimited.download_cache_max_bytes(), None);
}

#[test]
fn test_trimming_removes_the_oldest_copies_until_under_the_cap() {
    let cache = TempDir::new().unwrap();
    let root = cache.path();
    let oldest = cached(root, "nas_22", "a", 400, 3 * HOUR);
    let older = cached(root, "pi_22", "b", 400, 2 * HOUR);
    let newest = cached(root, "nas_22", "c", 400, HOUR);

    let trim = trim_download_cache(root, 1000, &[]);
    assert_eq!(trim.removed, vec![oldest.clone()]);
    assert_eq!(trim.bytes, 800);
    assert!(!oldest.exists() && older.exists() && newest.exists());

    assert!(trim_download_cache(root, 1000, &[]).removed.is_empty());

    let trim = trim_download_cache(root, 500, &[]);
    assert_eq!(trim.removed, vec![older]);
    assert!(!root.join("pi_22").exists());
    assert!(newest.exists());
}

#[test]
fn test_trimming_never_removes_the_copy_just_opened_or_one_downloading() {
    let cache = TempDir::new().unwrap();
    let root = cache.path();
    let opened = cached(root, "nas_22", "a", 600, 3 * HOUR);
    let downloading = cached(root, "nas_22", "b", 600, 2 * HOUR);
    fs::write(
        downloading.join(".big.iso.0123456789abcdef0123456789abcdef.part"),
        b"half",
    )
    .unwrap();
    set_age(&downloading, 2 * HOUR);
    let other = cached(root, "nas_22", "c", 600, HOUR);

    let trim = trim_download_cache(root, 100, std::slice::from_ref(&opened));
    assert_eq!(trim.removed, vec![other]);
    assert!(opened.exists() && downloading.exists());
    // Recent copies are never removed to get under the cap
    assert!(trim.bytes > 100);
}

#[test]
fn test_a_partial_left_by_a_download_that_never_finished_doesnt_keep_its_copy() {
    let cache = TempDir::new().unwrap();
    let root = cache.path();
    let abandoned = cached(root, "nas_22", "a", 600, 3 * HOUR);
    let partial = abandoned.join(".big.iso.0123456789abcdef0123456789abcdef.part");
    fs::write(&partial, b"half").unwrap();
    set_age(&partial, STALE_PARTIAL + HOUR);
    set_age(&abandoned, 3 * HOUR);

    assert_eq!(trim_download_cache(root, 100, &[]).removed, vec![abandoned]);
}

#[cfg(unix)]
#[test]
fn test_trimming_and_clearing_never_follow_a_link_out_of_the_cache() {
    let cache = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let precious = outside.path().join("precious.txt");
    fs::write(&precious, vec![1u8; 5000]).unwrap();
    let root = cache.path();

    std::os::unix::fs::symlink(outside.path(), root.join("evil_22")).unwrap();
    let copy = cached(root, "nas_22", "a", 100, HOUR);
    std::os::unix::fs::symlink(outside.path(), copy.join("link")).unwrap();

    let trim = trim_download_cache(root, 0, &[]);
    assert_eq!(trim.removed, vec![copy]);
    assert!(precious.exists());

    clear_download_cache(root).unwrap();
    assert!(precious.exists());
    assert!(root.exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn test_clearing_empties_the_cache_and_a_missing_one_is_fine() {
    let cache = TempDir::new().unwrap();
    let root = cache.path().join("remote");
    clear_download_cache(&root).unwrap();
    assert!(trim_download_cache(&root, 0, &[]).removed.is_empty());

    cached(&root, "nas_22", "a", 10, HOUR);
    cached(&root, "pi_22", "b", 10, HOUR);
    clear_download_cache(&root).unwrap();
    assert!(root.is_dir());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
}

#[test]
fn test_a_downloads_cache_folder_is_its_copys_parent() {
    let root = Path::new("/cache");
    let to = download_cache_path(root, "nas:22", Path::new("/srv/a.txt")).unwrap();
    let folder = cached_download_folder(&to).unwrap();
    assert_eq!(folder.parent().unwrap(), root.join("nas_22"));
    assert_eq!(to.parent().unwrap(), folder);
}
