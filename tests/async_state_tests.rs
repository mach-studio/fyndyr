mod common;

use common::FaultyFs;
use fyndyr::app::model::*;
use fyndyr::app::settings::*;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::kind::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::file_systems::operations::*;
use fyndyr::hosts::connection::*;
use fyndyr::hosts::drive::*;
use fyndyr::hosts::host::*;
use fyndyr::hosts::network_device::*;
use fyndyr::message_handlers::host::*;
use fyndyr::message_handlers::info::*;
use fyndyr::message_handlers::listing::*;
use fyndyr::message_handlers::network::*;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::services::generation::*;
use fyndyr::services::listing::*;
use fyndyr::services::operations::folder_stats::results::*;
use fyndyr::services::sort::state::*;
use fyndyr::ui::info::overlay::*;
use fyndyr::ui::path::column::directory_column::*;
use fyndyr::ui::path::info::*;
use fyndyr::ui::path::list::sort_column::*;
use fyndyr::ui::sidebar::selection::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn dir_entry(path: &Path, modified: i64) -> FileSystemEntry {
    FileSystemEntry::new(
        path.to_path_buf(),
        Some(PathMetadata {
            is_dir: true,
            modified,
            ..Default::default()
        }),
    )
}

fn file_entry(path: &Path) -> FileSystemEntry {
    FileSystemEntry::new(path.to_path_buf(), Some(PathMetadata::default()))
}

fn names(entries: &[FileSystemEntry]) -> Vec<String> {
    entries.iter().map(|e| e.name().to_string()).collect()
}

fn device(name: &str) -> NetworkDevice {
    NetworkDevice {
        name: name.to_string(),
        ip: "10.0.0.9".to_string(),
        ..Default::default()
    }
}

#[test]
fn test_only_the_latest_generation_is_current() {
    let mut generation = Generation::default();
    let first = generation.advance();
    let second = generation.advance();
    assert_ne!(first, second);
    assert!(!generation.is_current(first));
    assert!(generation.is_current(second));
}

#[test]
fn test_late_drives_do_not_switch_back_to_the_host_view() {
    let mut model = model();
    let host = Host {
        name: "nas".into(),
        ip: "10.0.0.5".into(),
        port: 22,
        ..Default::default()
    };
    model.host_connections.insert(
        host.ip.clone(),
        HostConnection::Disconnected { host: host.clone() },
    );
    let drive = Drive {
        name: "sda1".into(),
        mount_point: "/".into(),
        ..Default::default()
    };

    let stale = model.drives_load.advance();
    let current = model.drives_load.advance();
    model.is_refreshing_host = true;
    model.selected_sidebar = SidebarSelection::Favorite(0);

    let _ = host_drives_loaded(stale, host.ip.clone(), vec![drive.clone()], &mut model);
    let stored = |model: &Fyndyr| model.host_connections[&host.ip].host().drives.clone();
    assert!(stored(&model).is_empty(), "an outdated answer is dropped");
    assert!(model.is_refreshing_host);

    let _ = host_drives_loaded(current, host.ip.clone(), vec![drive.clone()], &mut model);
    assert_eq!(stored(&model), vec![drive]);
    assert!(!model.is_refreshing_host);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
}

#[test]
fn test_drives_go_to_the_host_that_was_asked() {
    let mut model = model();
    let other = Host {
        ip: "10.0.0.6".into(),
        ..Default::default()
    };
    model.host_connections.insert(
        other.ip.clone(),
        HostConnection::Disconnected {
            host: other.clone(),
        },
    );

    let generation = model.drives_load.advance();
    let _ = host_drives_loaded(
        generation,
        other.ip.clone(),
        vec![Drive::default()],
        &mut model,
    );
    assert_eq!(model.host_connections[&other.ip].host().drives.len(), 1);
    assert!(model
        .active_host()
        .is_none_or(|host| host.drives.is_empty()));
}

#[test]
fn test_a_second_network_refresh_does_not_duplicate_devices() {
    let mut model = model();
    let first = model.network_scan.advance();
    let second = model.network_scan.advance();
    model.is_refreshing_network = true;

    let _ = network_device_found(first, device("nas.local."), &mut model);
    let _ = network_device_found(second, device("nas.local."), &mut model);
    let _ = network_device_found(first, device("printer.local."), &mut model);
    assert_eq!(model.devices, vec![device("nas.local.")]);

    let _ = network_discovery_complete(first, &mut model);
    assert!(
        model.is_refreshing_network,
        "the old scan ending changes nothing"
    );
    let _ = network_discovery_complete(second, &mut model);
    assert!(!model.is_refreshing_network);
}

#[test]
fn test_stats_for_a_closed_info_overlay_are_dropped() {
    let mut model = model();
    let stale = model.info_load.advance();
    let current = model.info_load.advance();
    model.info_overlay = Some(InfoOverlay::Path(PathInfo {
        entry: dir_entry(Path::new("/b"), 0),
        stats: FolderStatsResults::default(),
        trash_details: None,
    }));
    let stats = |files| FolderStatsResults {
        files,
        ..Default::default()
    };
    let shown = |model: &Fyndyr| match &model.info_overlay {
        Some(InfoOverlay::Path(info)) => info.stats.files,
        _ => panic!("the overlay is gone"),
    };

    let _ = info_progress(stale, stats(7), &mut model);
    let _ = info_loaded(stale, Ok(stats(9)), &mut model);
    assert_eq!(shown(&model), 0);

    let _ = info_progress(current, stats(3), &mut model);
    assert_eq!(shown(&model), 3);
    let _ = info_loaded(current, Ok(stats(4)), &mut model);
    assert_eq!(shown(&model), 4);

    model.clear_info_overlays();
    assert!(!model.info_load.is_current(current));
}

#[test]
fn test_an_outdated_folder_listing_is_dropped() {
    let mut model = model();
    model.active_entry = dir_entry(Path::new("/b"), 0);
    let stale = model.folder_load.advance();
    let current = model.folder_load.advance();
    model.is_loading_folder = true;
    assert!(model.is_folder_loading());

    let a = vec![file_entry(Path::new("/a/old.txt"))];
    let _ = folder_listed(stale, PathBuf::from("/a"), Ok(a), &mut model);
    assert!(model.file_system_entries.is_empty());
    assert!(model.is_loading_folder);

    let b = vec![file_entry(Path::new("/b/new.txt"))];
    let _ = folder_listed(current, PathBuf::from("/b"), Ok(b.clone()), &mut model);
    assert_eq!(model.file_system_entries, b);
    assert!(!model.is_folder_loading());
    assert_eq!(model.directory_columns[0].entries, b);
}

#[test]
fn test_leaving_the_folder_view_drops_listings_in_flight() {
    let mut model = model();
    let generation = model.folder_load.advance();
    model.is_loading_folder = true;
    model.stop_folder_loads();
    assert!(!model.is_loading_folder);

    let _ = folder_listed(
        generation,
        PathBuf::from("/"),
        Ok(vec![file_entry(Path::new("/x"))]),
        &mut model,
    );
    assert!(model.file_system_entries.is_empty());
}

#[test]
fn test_a_listing_error_is_shown_not_swallowed() {
    let mut model = model();
    model.file_system_entries = vec![file_entry(Path::new("/gone/a.txt"))];
    let generation = model.folder_load.advance();
    let error = FsError::new(FsErrorKind::PermissionDenied, Path::new("/gone"), "denied");

    let _ = folder_listed(generation, PathBuf::from("/gone"), Err(error), &mut model);
    assert!(model.file_system_entries.is_empty());
    assert_eq!(model.toasts.items().len(), 1);
    assert_eq!(model.toasts.items()[0].title, "Couldn't open the folder");
}

#[test]
fn test_an_outdated_column_listing_is_dropped() {
    let mut model = model();
    model.directory_columns = vec![DirectoryColumn {
        path: PathBuf::from("/a"),
        ..Default::default()
    }];
    let stale = model.column_load.advance();
    let current = model.column_load.advance();
    let entries = vec![file_entry(Path::new("/a/x.txt"))];

    let _ = column_listed(stale, PathBuf::from("/a"), Ok(entries.clone()), &mut model);
    assert!(model.directory_columns[0].entries.is_empty());
    let _ = column_listed(
        current,
        PathBuf::from("/a"),
        Ok(entries.clone()),
        &mut model,
    );
    assert_eq!(model.directory_columns[0].entries, entries);
}

#[test]
fn test_list_tree_lists_expanded_folders_under_their_parent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("b/inner")).unwrap();
    fs::create_dir(root.join("a")).unwrap();
    fs::write(root.join("b/inner/deep.txt"), "x").unwrap();
    fs::write(root.join("b/one.txt"), "x").unwrap();
    fs::write(root.join("z.txt"), "x").unwrap();

    let sort = SortState::<EntriesSortColumn>::default();
    let none = HashSet::new();
    let listed = list_tree(&FileSystemLocal::new(), root, &none, &sort).unwrap();
    assert_eq!(names(&listed), ["a", "b", "z.txt"]);

    let expanded: HashSet<PathBuf> = [root.join("b"), root.join("b/inner")].into();
    let listed = list_tree(&FileSystemLocal::new(), root, &expanded, &sort).unwrap();
    assert_eq!(
        names(&listed),
        ["a", "b", "inner", "deep.txt", "one.txt", "z.txt"]
    );

    let missing = list_tree(&FileSystemLocal::new(), &root.join("nope"), &none, &sort);
    assert_eq!(missing.unwrap_err().kind, FsErrorKind::NotFound);
}

#[test]
fn test_expanded_folders_keep_their_children_after_a_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("open")).unwrap();
    fs::write(root.join("open/child.txt"), "x").unwrap();

    let mut model = model();
    model.active_entry = dir_entry(root, 0);
    model.expanded_entries = HashSet::from([root.join("open")]);

    fs::write(root.join("open/added.txt"), "x").unwrap();

    let expanded = model.expanded_entries.clone();
    let sort = model.sort_entry_state;
    let listed = list_tree(&FileSystemLocal::new(), root, &expanded, &sort).unwrap();
    let generation = model.folder_load.advance();
    let _ = folder_listed(generation, root.to_path_buf(), Ok(listed), &mut model);

    assert_eq!(
        names(&model.file_system_entries),
        ["open", "added.txt", "child.txt"]
    );
    assert!(model.file_system_entries[0].is_expanded(&model));
    assert_eq!(model.expanded_entries.len(), 1);

    assert_eq!(names(&model.directory_columns[0].entries), ["open"]);
}

#[test]
fn test_deleted_expanded_folders_are_forgotten_and_collapsed_ones_remembered() {
    let root = Path::new("/r");
    let mut expanded = HashSet::from([
        PathBuf::from("/r/kept"),
        PathBuf::from("/r/deleted"),
        // Inside a collapsed folder: not listed, but remembered
        PathBuf::from("/r/collapsed/inner"),
        PathBuf::from("/r/kept/gone"),
    ]);
    let listed = vec![
        dir_entry(Path::new("/r/collapsed"), 5),
        dir_entry(Path::new("/r/kept"), 5),
        file_entry(Path::new("/r/kept/file.txt")),
        file_entry(Path::new("/r/deleted")),
    ];
    retain_listed_expansions(&mut expanded, root, &listed);
    assert_eq!(
        expanded,
        HashSet::from([
            PathBuf::from("/r/kept"),
            PathBuf::from("/r/collapsed/inner")
        ])
    );
}

#[test]
fn test_collapsed_folders_drop_their_children_while_the_folder_reloads() {
    let root = Path::new("/r");
    let mut model = model();
    model.active_entry = dir_entry(root, 0);
    model.listed_folder = Some(root.to_path_buf());
    model.file_system_entries = vec![
        dir_entry(Path::new("/r/open"), 0),
        file_entry(Path::new("/r/open/a.txt")),
        dir_entry(Path::new("/r/open/deep"), 0),
        file_entry(Path::new("/r/open/deep/b.txt")),
        dir_entry(Path::new("/r/shut"), 0),
        file_entry(Path::new("/r/shut/c.txt")),
        file_entry(Path::new("/r/top.txt")),
    ];

    model.expanded_entries = HashSet::from([PathBuf::from("/r/open")]);

    let _ = refresh_directory(&mut model);

    assert_eq!(
        names(&model.file_system_entries),
        ["open", "a.txt", "deep", "shut", "top.txt"]
    );
}

#[test]
fn test_reopening_the_folder_shows_no_old_children() {
    let root = Path::new("/r");
    let mut expanded = HashSet::new();
    let mut entries = vec![
        dir_entry(Path::new("/r/open"), 0),
        file_entry(Path::new("/r/open/a.txt")),
    ];
    drop_collapsed_children(&mut entries, root, &expanded);
    assert_eq!(names(&entries), ["open"]);

    expanded.insert(PathBuf::from("/r/open"));
    let mut entries = vec![
        dir_entry(Path::new("/r/open"), 0),
        file_entry(Path::new("/r/open/a.txt")),
    ];
    drop_collapsed_children(&mut entries, root, &expanded);
    assert_eq!(names(&entries), ["open", "a.txt"]);
}

#[test]
fn test_remote_folders_are_folders_without_looking_on_disk() {
    let folder = dir_entry(Path::new("/no/such/remote/Photos"), 0);
    assert_eq!(folder.kind(), Kind::Folder);
    let file = file_entry(Path::new("/no/such/remote/notes.txt"));
    assert_eq!(file.kind(), Kind::Text);
    assert_eq!(file_entry(Path::new("/no/such/README")).kind(), Kind::File);
}

#[test]
fn test_download_cache_is_keyed_by_host_and_path() {
    let root = Path::new("/cache");
    let path = |host, remote| download_cache_path(root, host, Path::new(remote)).unwrap();

    // root / host / hash of the remote path / name: always three levels down
    let copy = path("10.0.0.5:22", "/home/me/notes.txt");
    assert_eq!(copy.file_name().unwrap(), "notes.txt");
    assert_eq!(
        copy.parent().unwrap().parent().unwrap(),
        Path::new("/cache/10.0.0.5_22")
    );
    let hash = copy
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(hash.len(), 16);
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));

    assert_eq!(copy, path("10.0.0.5:22", "/home/me/notes.txt"));
    assert_eq!(copy, path("10.0.0.5:22", "/home/./me/notes.txt"));

    assert_ne!(path("h:22", "/a/notes.txt"), path("h:22", "/b/notes.txt"));
    assert_ne!(path("h:22", "/a/notes.txt"), path("h:2222", "/a/notes.txt"));
    assert_ne!(path("h1:22", "/a/notes.txt"), path("h2:22", "/a/notes.txt"));

    assert_eq!(path("h:22", "/a/b").components().count(), 5);
    assert_eq!(path("h:22", "/a/b/c/d").components().count(), 5);
}

#[test]
fn test_download_cache_paths_stay_in_the_cache() {
    let root = Path::new("/cache");
    let path = |host: &str, remote: &str| download_cache_path(root, host, Path::new(remote));
    assert_eq!(path("h", "/a/../../etc/passwd"), None);
    assert_eq!(path("h", "/"), None);
    assert_eq!(path("..", "/a.txt"), None);
    let under = |host: &str, remote: &str, folder: &str| {
        let copy = path(host, remote).unwrap();
        assert_eq!(copy.parent().unwrap().parent().unwrap(), Path::new(folder));
        assert_eq!(copy.file_name().unwrap(), "a.txt");
    };
    under("../../h", "/a.txt", "/cache/.._.._h");
    under("h/x", "./a.txt", "/cache/h_x");
}

#[test]
fn test_download_replaces_the_old_copy_when_complete() {
    let remote_dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let source = remote_dir.path().join("notes.txt");
    fs::write(&source, "new contents").unwrap();
    let to = cache.path().join("host/notes.txt");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    let cache = cache.path();
    fs::write(&to, "old").unwrap();

    let mut updates = Vec::new();
    let report = run_download(
        &FaultyFs::remote(),
        &source,
        cache,
        &to,
        &CancelFlag::new(),
        |progress| updates.push(progress.clone()),
    );
    assert_eq!(report.created, vec![to.clone()]);
    assert!(report.errors.is_empty());
    assert_eq!(fs::read_to_string(&to).unwrap(), "new contents");
    let last = updates.last().unwrap();
    assert_eq!(last.bytes_done, 12);
    assert_eq!(last.bytes_total, 12);
    assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn test_a_cancelled_download_leaves_no_partial_file() {
    let remote_dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let source = remote_dir.path().join("big.bin");
    fs::write(&source, vec![7u8; 3 * 256 * 1024]).unwrap();
    let to = cache.path().join("host/big.bin");

    let cancel = CancelFlag::new();
    let report = run_download(
        &FaultyFs::remote(),
        &source,
        cache.path(),
        &to,
        &cancel,
        |progress| {
            if progress.bytes_done > 0 {
                cancel.cancel();
            }
        },
    );
    assert!(report.cancelled);
    assert!(report.created.is_empty());
    assert!(!to.exists());
    assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 0);
}

#[test]
fn test_a_failed_download_is_reported() {
    let remote_dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let source = remote_dir.path().join("secret.txt");
    fs::write(&source, "x").unwrap();
    let to = cache.path().join("host/secret.txt");
    let remote = FaultyFs {
        fail_copies: vec!["secret.txt"],
        ..FaultyFs::remote()
    };

    let report = run_download(
        &remote,
        &source,
        cache.path(),
        &to,
        &CancelFlag::new(),
        |_| {},
    );
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].kind, FsErrorKind::PermissionDenied);
    assert!(!to.exists());
    assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 0);
}

#[test]
fn test_startup_uses_the_configured_home_folder() {
    let home = tempfile::tempdir().unwrap();
    let (path, problem) = resolve_home_dir(home.path(), None);
    assert_eq!(path, home.path());
    assert_eq!(problem, None);
}

#[test]
fn test_startup_falls_back_when_the_home_folder_is_missing() {
    let system_home = tempfile::tempdir().unwrap();
    let missing = system_home.path().join("not-here");

    let (path, problem) = resolve_home_dir(&missing, Some(system_home.path()));
    assert_eq!(path, system_home.path());
    let problem = problem.unwrap();
    assert!(problem.contains("not-here"), "{problem}");
    assert!(problem.contains("settings.toml"), "{problem}");

    let (path, problem) = resolve_home_dir(&missing, Some(&missing));
    assert_eq!(path, Path::new("/"));
    assert!(problem.is_some());
    assert_eq!(resolve_home_dir(&missing, None).0, Path::new("/"));
}

fn remote_item(ip: &str) -> fyndyr::ui::host::sidebar_item::HostSidebarItem {
    fyndyr::ui::host::sidebar_item::HostSidebarItem {
        id: uuid::Uuid::new_v4(),
        label: "nas".to_string(),
        icon_unicode: ' ',
        ip: ip.to_string(),
    }
}

#[test]
fn test_sidebar_items_show_the_host_of_their_connection() {
    let mut model = model();
    let host = Host {
        name: "nas".to_string(),
        ip: "10.0.0.9".to_string(),
        port: 2222,
        ..Default::default()
    };
    model
        .host_connections
        .insert(host.ip.clone(), HostConnection::Disconnected { host });
    let item = remote_item("10.0.0.9");

    // Drives loaded later show through the item: one host, not a copy
    model
        .host_connections
        .get_mut("10.0.0.9")
        .unwrap()
        .host_mut()
        .drives = vec![Drive::default()];
    let shown = model.sidebar_host(&item);
    assert_eq!((shown.port, shown.drives.len()), (2222, 1));

    assert!(model.local_host().is_local());
}

#[test]
fn test_a_remote_host_is_added_to_the_sidebar_once() {
    let mut model = model();
    let _ = add_remote_host(remote_item("10.0.0.9"), &mut model);
    let _ = add_remote_host(remote_item("10.0.0.9"), &mut model);
    assert_eq!(model.remote_hosts.len(), 1);
    assert_eq!(model.host_ip, "10.0.0.9");
}

#[test]
fn test_folders_stay_expanded_by_path_when_listed_again() {
    let mut model = model();
    let open = Path::new("/r/open");
    let _ = fyndyr::message_handlers::entry::toggle_expanded(dir_entry(open, 1), &mut model);
    assert_eq!(model.expanded_entries, HashSet::from([open.to_path_buf()]));

    assert!(dir_entry(open, 2).is_expanded(&model));
    let _ = fyndyr::message_handlers::entry::toggle_expanded(dir_entry(open, 2), &mut model);
    assert!(model.expanded_entries.is_empty());

    let file = file_entry(Path::new("/r/a.txt"));
    let _ = fyndyr::message_handlers::entry::toggle_expanded(file, &mut model);
    assert!(model.expanded_entries.is_empty());
}

#[test]
fn test_remote_items_have_no_creation_date() {
    let stat = ssh2::FileStat {
        size: Some(1),
        uid: None,
        gid: None,
        perm: Some(0o100644),
        atime: Some(5),
        mtime: Some(9),
    };
    let metadata = PathMetadata::from_remote(stat, None);
    assert_eq!((metadata.created, metadata.modified), (None, 9));
    assert_eq!(fyndyr::utils::format_known_date_long(None), "--");
    assert_ne!(fyndyr::utils::format_known_date_long(Some(0)), "--");
}
