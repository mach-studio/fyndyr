use fyndyr::app::model::*;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::hosts::connection::*;
use fyndyr::message_handlers::entry::*;
use fyndyr::message_handlers::favorite::*;
use fyndyr::message_handlers::host::*;
use fyndyr::services::persistence::database::favorite::*;
use fyndyr::services::persistence::database::host::*;
use fyndyr::services::persistence::database::schema::*;
use fyndyr::services::persistence::sidebar::*;
use fyndyr::services::rename_target::*;
use fyndyr::ui::drag_and_drop::entry::*;
use fyndyr::ui::favorite::sidebar_item::*;
use fyndyr::ui::host::sidebar_item::*;
use fyndyr::ui::icons::*;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Once;
use tempfile::TempDir;
use uuid::Uuid;

/// Returns a window model with its own database in `dir`.
fn model_in(dir: &Path) -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    let mut model = Fyndyr {
        schema: Schema::open(&dir.join("fyndyr.db")).unwrap(),
        ..Default::default()
    };
    model.favorites.clear();
    model.remote_hosts.clear();
    model
}

/// Returns the next session: a new window on the same database.
fn restart(dir: &Path, home: &Path) -> Fyndyr {
    let mut model = model_in(dir);
    load_sidebar(home, &mut model);
    model
}

fn favorite(label: &str, path: &str) -> FavoriteSidebarItem {
    FavoriteSidebarItem {
        label: label.to_string(),
        icon_unicode: ENTRY_FAVORITE_ICON,
        entry: FileSystemEntry::new(PathBuf::from(path), None),
    }
}

fn stored(name: &str, path: &str) -> Favorite {
    Favorite {
        name: name.into(),
        path: path.into(),
        ..Default::default()
    }
}

fn labels(model: &Fyndyr) -> Vec<String> {
    model.favorites.iter().map(|f| f.label.clone()).collect()
}

fn remote(name: &str, ip: &str) -> HostSidebarItem {
    HostSidebarItem {
        id: Uuid::new_v4(),
        label: name.into(),
        icon_unicode: REMOTE_HOST_ICON,
        ip: ip.into(),
    }
}

#[test]
fn test_favorites_round_trip_in_order_with_their_labels() {
    let db = Schema::in_memory().unwrap();
    db.save_favorites(&[
        stored("Work", "/home/me/work"),
        stored("Pic", "/home/me/Pic"),
        stored("Pic", "/elsewhere/Pic"),
    ])
    .unwrap();
    let back = db.get_favorites().unwrap();
    let got: Vec<_> = back
        .iter()
        .map(|f| (f.name.as_str(), f.path.as_str(), f.position))
        .collect();
    assert_eq!(
        got,
        [
            ("Work", "/home/me/work", 0),
            ("Pic", "/home/me/Pic", 1),
            ("Pic", "/elsewhere/Pic", 2)
        ]
    );
    assert!(back.iter().all(|f| f.host.is_none()));
}

#[test]
fn test_saved_favorites_keep_their_labels_and_a_folder_only_once() {
    let db = Schema::in_memory().unwrap();
    let kept = |name: &str, path: &str| Favorite {
        name: name.into(),
        path: path.into(),
        ..Default::default()
    };
    db.save_favorites(&[
        kept("Projects", "/home/me/Projects"),
        kept("My Notes", "/home/me/Notes"),
        kept("Other", "/home/me/Projects"),
    ])
    .unwrap();
    let names: Vec<_> = db
        .get_favorites()
        .unwrap()
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["Projects", "My Notes"]);
}

#[test]
fn test_hosts_round_trip_with_port_order_and_user_name() {
    let db = Schema::in_memory().unwrap();
    let nas = Host {
        name: "arch-station".into(),
        ip: "10.0.0.5".into(),
        port: 22,
        last_username: Some("kenny".into()),
        ..Default::default()
    };
    let pi = Host {
        name: "pi".into(),
        ip: "10.0.0.7".into(),
        port: 2222,
        ..Default::default()
    };
    db.save_hosts(&[nas, pi.clone()]).unwrap();

    let hosts = db.get_hosts().unwrap();
    let got: Vec<_> = hosts
        .iter()
        .map(|h| {
            (
                h.name.as_str(),
                h.ip.as_str(),
                h.port,
                h.last_username.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("arch-station", "10.0.0.5", 22, Some("kenny")),
            ("pi", "10.0.0.7", 2222, None)
        ]
    );

    db.save_hosts(&[pi]).unwrap();
    assert_eq!(db.get_hosts().unwrap().len(), 1);
}

#[test]
fn test_no_password_is_ever_stored() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("fyndyr.db");
    drop(Schema::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_table_info('hosts')")
        .unwrap();
    let columns: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|c| c.unwrap())
        .collect();
    assert!(columns.contains(&"last_username".to_string()));
    assert!(!columns.iter().any(|c| c.contains("pass")), "{columns:?}");
}

#[test]
fn test_a_first_version_database_is_migrated_keeping_its_favorites() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("fyndyr.db");
    {
        // The original table, where labels had to be unique
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            r#"
            create table favorites (
                id           integer primary key autoincrement,
                name         text not null unique,
                path         text not null unique,
                position     integer not null default 0,
                host         text,
                created_at   integer not null default (strftime('%s', 'now'))
            );
            create index idx_favorites_position on favorites(position);
            insert into favorites (name, path, position) values ('Pic', '/home/me/Pic', 0);
            "#,
        )
        .unwrap();
    }

    let db = Schema::open(&path).unwrap();
    assert_eq!(db.version().unwrap(), 2);

    let mut favorites = db.get_favorites().unwrap();
    favorites.push(Favorite {
        name: "Pic".into(),
        path: "/elsewhere/Pic".into(),
        ..Default::default()
    });
    db.save_favorites(&favorites).unwrap();
    let paths: Vec<_> = db
        .get_favorites()
        .unwrap()
        .into_iter()
        .map(|f| f.path)
        .collect();
    assert_eq!(paths, ["/home/me/Pic", "/elsewhere/Pic"]);
    drop(db);

    let db = Schema::open(&path).unwrap();
    assert_eq!(db.get_favorites().unwrap().len(), 2);
}

#[test]
fn test_the_first_run_shows_home_and_its_usual_folders_and_keeps_them() {
    let dir = TempDir::new().unwrap();
    let home = Path::new("/home/me");
    let model = restart(dir.path(), home);
    assert_eq!(
        labels(&model),
        [
            "Home",
            "Documents",
            "Downloads",
            "Movies",
            "Music",
            "Pictures"
        ]
    );
    assert_eq!(model.favorites[0].icon_unicode, HOME_ICON);
    assert_eq!(model.favorites[5].icon_unicode, PICTURES_ICON);
    assert_eq!(model.schema.get_favorites().unwrap().len(), 6);
}

#[test]
fn test_removing_every_favorite_is_remembered() {
    let dir = TempDir::new().unwrap();
    let home = Path::new("/home/me");
    let mut model = restart(dir.path(), home);
    for item in model.favorites.clone() {
        let _ = remove_favorite(item, &mut model);
    }
    drop(model);
    assert!(restart(dir.path(), home).favorites.is_empty());
}

#[test]
fn test_added_renamed_and_removed_favorites_are_there_next_time() {
    let dir = TempDir::new().unwrap();
    let home = Path::new("/home/me");
    let mut model = restart(dir.path(), home);

    let work = FileSystemEntry::new(
        PathBuf::from("/home/me/Work"),
        Some(PathMetadata {
            is_dir: true,
            ..Default::default()
        }),
    );
    let _ = add_entries_to_sidebar(vec![work], &mut model);
    let _ = remove_favorite(favorite("Movies", "/home/me/Movies"), &mut model);
    let work = model.favorites.last().unwrap().clone();
    let _ = start_rename(RenameTarget::FavoriteSidebarItem(work), &mut model);
    let _ = rename_changed("Code".into(), &mut model);
    let _ = commit_rename(&mut model);
    drop(model);

    let model = restart(dir.path(), home);
    assert_eq!(
        labels(&model),
        [
            "Home",
            "Documents",
            "Downloads",
            "Music",
            "Pictures",
            "Code"
        ]
    );

    assert_eq!(model.favorites[5].icon_unicode, ENTRY_FAVORITE_ICON);
    assert_eq!(model.favorites[3].icon_unicode, MUSIC_ICON);
}

#[test]
fn test_folders_dropped_into_the_favorites_keep_their_place() {
    let dir = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let folder = home.path().join("Work");
    std::fs::create_dir(&folder).unwrap();
    let metadata = folder.metadata().unwrap();

    let mut model = restart(dir.path(), home.path());
    model.favorite_drop_index = Some(1);
    let _ = add_entries_to_sidebar(
        vec![FileSystemEntry::from_local(folder, metadata)],
        &mut model,
    );
    drop(model);

    let model = restart(dir.path(), home.path());
    assert_eq!(labels(&model)[..3], ["Home", "Work", "Documents"]);
}

#[test]
fn test_remote_hosts_come_back_disconnected_with_port_and_user_name() {
    let dir = TempDir::new().unwrap();
    let home = Path::new("/home/me");
    {
        let mut model = restart(dir.path(), home);
        let _ = add_remote_host(remote("arch-station", "10.0.0.5"), &mut model);
        let _ = add_remote_host(remote("pi", "10.0.0.7"), &mut model);

        model
            .last_usernames
            .insert("10.0.0.5".into(), "kenny".into());
        model.host_connections.insert(
            "10.0.0.7".into(),
            HostConnection::Disconnected {
                host: fyndyr::hosts::host::Host {
                    name: "pi".into(),
                    ip: "10.0.0.7".into(),
                    port: 2222,
                    ..Default::default()
                },
            },
        );
        save_remote_hosts(&mut model);
    }

    let model = restart(dir.path(), home);
    let names: Vec<_> = model
        .remote_hosts
        .iter()
        .map(|h| h.label.as_str())
        .collect();
    assert_eq!(names, ["arch-station", "pi"]);
    assert_eq!(
        model.last_usernames.get("10.0.0.5").map(String::as_str),
        Some("kenny")
    );
    match model.host_connections.get("10.0.0.7") {
        Some(HostConnection::Disconnected { host }) => {
            assert_eq!(host.name, "pi");
            assert_eq!(host.port, 2222);
        }
        other => panic!("expected a disconnected host, got {other:?}"),
    }
}

#[test]
fn test_a_removed_remote_host_stays_removed() {
    let dir = TempDir::new().unwrap();
    let home = Path::new("/home/me");
    {
        let mut model = restart(dir.path(), home);
        let _ = add_remote_host(remote("nas", "10.0.0.5"), &mut model);
        let _ = add_remote_host(remote("nas", "10.0.0.6"), &mut model);
        let _ = remove_remote_host(remote("nas", "10.0.0.5"), &mut model);

        assert_eq!(model.remote_hosts.len(), 1);
    }
    let model = restart(dir.path(), home);
    let ips: Vec<_> = model.remote_hosts.iter().map(|h| h.ip.as_str()).collect();
    assert_eq!(ips, ["10.0.0.6"]);
}
