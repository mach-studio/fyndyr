use fyndyr::app::message::*;
use fyndyr::app::model::*;
use fyndyr::app::update::*;
use fyndyr::file_systems::entry::*;
use fyndyr::hosts::connection::*;
use fyndyr::hosts::host::*;
use fyndyr::message_handlers::favorite::*;
use fyndyr::services::persistence::database::schema::*;
use fyndyr::services::persistence::layout::*;
use fyndyr::services::persistence::sidebar::*;
use fyndyr::services::sort::order::*;
use fyndyr::ui::host::sidebar_item::*;
use fyndyr::ui::icons::*;
use fyndyr::ui::path::column::directory_column::*;
use fyndyr::ui::path::icon::size::*;
use fyndyr::ui::path::list::sort_column::*;
use fyndyr::ui::path::path_type::*;
use fyndyr::ui::sidebar::selection::*;
use iced::mouse::Button::Left;
use iced::mouse::Event::{ButtonReleased, CursorMoved};
use iced::Event::Mouse;
use iced::{Point, Size};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Instant;
use tempfile::TempDir;
use uuid::Uuid;

/// Returns a data folder and a home folder with Documents and Pictures.
struct Setup {
    data: TempDir,
    home: TempDir,
}

impl Setup {
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        fs::create_dir(home.path().join("Documents")).unwrap();
        fs::create_dir_all(home.path().join("Pictures/2026")).unwrap();
        Self {
            data: TempDir::new().unwrap(),
            home,
        }
    }

    fn home(&self) -> &Path {
        self.home.path()
    }

    fn db(&self) -> PathBuf {
        self.data.path().join("fyndyr.db")
    }

    /// Returns a new window on this database, as `boot` builds it.
    fn start(&self, folder: Option<PathBuf>) -> Fyndyr {
        static DATA_HOME: Once = Once::new();
        DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
        let mut model = Fyndyr {
            schema: Schema::open(&self.db()).unwrap(),
            ..Default::default()
        };
        model.favorites.clear();
        model.remote_hosts.clear();
        load_sidebar(self.home(), &mut model);
        model.host_connections.insert(
            "127.0.0.1".into(),
            HostConnection::Disconnected {
                host: Host::local(),
            },
        );
        let _ = restore_layout(self.home(), folder, &mut model);
        model
    }

    fn restart(&self) -> Fyndyr {
        self.start(None)
    }
}

fn mouse_to(model: &mut Fyndyr, x: f32) {
    let _ = update(
        model,
        Message::Event {
            event: Mouse(CursorMoved {
                position: Point::new(x, 10.0),
            }),
        },
    );
}

fn mouse_up(model: &mut Fyndyr) {
    let _ = update(
        model,
        Message::Event {
            event: Mouse(ButtonReleased(Left)),
        },
    );
}

fn dir(path: PathBuf) -> FileSystemEntry {
    let metadata = path.metadata().unwrap();
    FileSystemEntry::from_local(path, metadata)
}

fn favorite_index(model: &Fyndyr, label: &str) -> usize {
    model
        .favorites
        .iter()
        .position(|f| f.label == label)
        .unwrap()
}

fn open(model: &mut Fyndyr, index: usize, path: PathBuf) {
    let _ = open_favorite(index, model);
    remember_layout(model);
    let _ = update(model, Message::OpenPath { path });
}

#[test]
fn test_a_new_database_has_the_layout_table_at_the_current_version() {
    let setup = Setup::new();
    let db = Schema::open(&setup.db()).unwrap();
    assert_eq!(db.version().unwrap(), 2);
    assert!(db.get_ui_state().unwrap().is_empty());
}

#[test]
fn test_a_version_1_database_is_migrated_keeping_its_favorites_and_hosts() {
    let setup = Setup::new();
    {
        let conn = Connection::open(setup.db()).unwrap();
        conn.execute_batch(
            r#"
            create table favorites (
                id integer primary key autoincrement, name text not null,
                path text not null unique, position integer not null default 0,
                host text, created_at integer not null default (strftime('%s', 'now')));
            create table hosts (
                id integer primary key autoincrement, name text not null,
                ip text not null unique, port integer not null default 22,
                position integer not null default 0, last_username text,
                created_at integer not null default (strftime('%s', 'now')));
            create table meta (key text primary key, value text not null);
            insert into favorites (name, path, position) values ('Pic', '/home/me/Pic', 0);
            insert into hosts (name, ip, port) values ('arch-station', '192.0.2.7', 22);
            PRAGMA user_version = 1;
            "#,
        )
        .unwrap();
    }
    let db = Schema::open(&setup.db()).unwrap();
    assert_eq!(db.version().unwrap(), 2);
    assert_eq!(db.get_favorites().unwrap()[0].name, "Pic");
    assert_eq!(db.get_hosts().unwrap()[0].ip, "192.0.2.7");
    db.save_ui_state(&[("view", "icons".into())]).unwrap();
    assert_eq!(db.get_ui_state().unwrap()["view"], "icons");
}

#[test]
fn test_the_view_is_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    assert_eq!(model.path_type, PathType::List);

    let _ = update(
        &mut model,
        Message::TogglePathType {
            mode: PathType::Icon,
        },
    );
    assert_eq!(setup.restart().path_type, PathType::Icon);

    let _ = update(
        &mut model,
        Message::TogglePathType {
            mode: PathType::Column,
        },
    );
    assert_eq!(setup.restart().path_type, PathType::Column);
}

#[test]
fn test_list_column_widths_are_kept_once_the_drag_ends() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let before = model.list_column_widths.width(EntriesSortColumn::Name);

    mouse_to(&mut model, 500.0);
    let _ = update(
        &mut model,
        Message::StartListColumnResize {
            column: EntriesSortColumn::Name,
        },
    );
    mouse_to(&mut model, 400.0);

    assert_eq!(
        setup
            .restart()
            .list_column_widths
            .width(EntriesSortColumn::Name),
        before
    );

    mouse_up(&mut model);
    assert_eq!(
        setup
            .restart()
            .list_column_widths
            .width(EntriesSortColumn::Name),
        before - 100.0
    );
    assert_eq!(
        setup
            .restart()
            .list_column_widths
            .width(EntriesSortColumn::Size),
        model.list_column_widths.width(EntriesSortColumn::Size)
    );
}

#[test]
fn test_the_sidebar_width_is_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    mouse_to(&mut model, 180.0);
    let _ = update(&mut model, Message::StartSidebarResize);
    mouse_to(&mut model, 260.0);
    mouse_up(&mut model);
    assert_eq!(setup.restart().sidebar_width.width(), 260.0);
}

#[test]
fn test_column_view_widths_are_kept_by_position() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let _ = update(
        &mut model,
        Message::TogglePathType {
            mode: PathType::Column,
        },
    );
    let home = setup.home().to_path_buf();
    model.directory_columns = vec![DirectoryColumn {
        path: home.clone(),
        ..Default::default()
    }];
    let _ = update(
        &mut model,
        Message::ColumnEntryPressed {
            index: 0,
            entry: dir(home.join("Documents")),
        },
    );
    assert_eq!(model.directory_columns[1].width, DEFAULT_COLUMN_WIDTH);

    mouse_to(&mut model, 600.0);
    let _ = update(&mut model, Message::StartColumnResize { index: 1 });
    mouse_to(&mut model, 520.0);
    mouse_up(&mut model);
    assert_eq!(model.directory_columns[1].width, 220.0);

    let _ = update(
        &mut model,
        Message::ColumnEntryPressed {
            index: 0,
            entry: dir(home.join("Pictures")),
        },
    );
    assert_eq!(model.directory_columns[1].width, 220.0);
    let next = setup.restart();
    assert_eq!(
        column_width_at(&next.column_view_widths, 0),
        DEFAULT_COLUMN_WIDTH
    );
    assert_eq!(column_width_at(&next.column_view_widths, 1), 220.0);
    assert_eq!(
        column_width_at(&next.column_view_widths, 5),
        DEFAULT_COLUMN_WIDTH
    );
}

#[test]
fn test_the_folder_and_favorite_shown_are_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let pictures = favorite_index(&model, "Pictures");
    let folder = setup.home().join("Pictures/2026");
    open(&mut model, pictures, folder.clone());

    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(pictures));
    assert_eq!(next.active_entry.path, folder);
    assert_eq!(next.host_ip, "127.0.0.1");
}

#[test]
fn test_a_folder_that_is_gone_opens_its_favorite() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let pictures = favorite_index(&model, "Pictures");
    let folder = setup.home().join("Pictures/2026");
    open(&mut model, pictures, folder.clone());
    fs::remove_dir(&folder).unwrap();

    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(pictures));
    assert_eq!(next.active_entry.path, setup.home().join("Pictures"));
}

#[test]
fn test_a_folder_and_favorite_that_are_gone_open_home() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let pictures = favorite_index(&model, "Pictures");
    open(&mut model, pictures, setup.home().join("Pictures/2026"));
    fs::remove_dir_all(setup.home().join("Pictures")).unwrap();

    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(next.active_entry.path, setup.home());
}

#[test]
fn test_a_favorite_index_past_the_end_selects_the_first() {
    let setup = Setup::new();
    let db = Schema::open(&setup.db()).unwrap();
    let docs = setup.home().join("Documents");
    db.save_ui_state(&[
        ("place", "folder".into()),
        ("favorite_index", "99".into()),
        ("host", "127.0.0.1".into()),
        ("path", docs.to_string_lossy().into_owned()),
    ])
    .unwrap();
    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(next.active_entry.path, docs);
}

#[test]
fn test_a_remote_folder_opens_home_and_leaves_the_host_disconnected() {
    let setup = Setup::new();
    let mut model = setup.restart();
    model.remote_hosts.push(HostSidebarItem {
        id: Uuid::new_v4(),
        label: "arch-station".into(),
        icon_unicode: REMOTE_HOST_ICON,
        ip: "192.0.2.7".into(),
    });
    save_remote_hosts(&mut model);

    model.selected_sidebar = SidebarSelection::Favorite(0);
    model.host_ip = "192.0.2.7".into();
    model.active_entry = FileSystemEntry::new(PathBuf::from("sftp://192.0.2.7/home/kenny"), None);
    remember_layout(&mut model);

    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(next.active_entry.path, setup.home());
    assert_eq!(next.host_ip, "127.0.0.1");
    assert!(next.remote_hosts.iter().any(|h| h.ip == "192.0.2.7"));
    assert!(matches!(
        next.host_connections.get("192.0.2.7"),
        Some(HostConnection::Disconnected { .. })
    ));
    assert!(!next.is_refreshing_host);
    assert!(next.login_dialog_state.is_none());
}

#[test]
fn test_a_remote_host_view_opens_home() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let item = HostSidebarItem {
        id: Uuid::new_v4(),
        label: "arch-station".into(),
        icon_unicode: REMOTE_HOST_ICON,
        ip: "192.0.2.7".into(),
    };
    model.remote_hosts.push(item.clone());
    model.selected_sidebar = SidebarSelection::RemoteHost(item.id);
    model.host_ip = item.ip;
    remember_layout(&mut model);
    assert_eq!(model.schema.get_ui_state().unwrap()["host"], "192.0.2.7");

    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(next.active_entry.path, setup.home());
    assert!(!next.is_refreshing_host);
}

#[test]
fn test_this_computers_drives_view_and_the_trash_are_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    model.selected_sidebar = SidebarSelection::Host;
    remember_layout(&mut model);
    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Host);
    assert_eq!(next.host_ip, "127.0.0.1");

    model.selected_sidebar = SidebarSelection::Trash;
    remember_layout(&mut model);
    let next = setup.restart();
    assert_eq!(next.selected_sidebar, SidebarSelection::Trash);
    assert_eq!(next.active_entry.path, next.trash_item.entry.path);
}

#[test]
fn test_a_folder_named_on_the_command_line_wins_but_the_view_is_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let _ = update(
        &mut model,
        Message::TogglePathType {
            mode: PathType::Icon,
        },
    );
    open(&mut model, 0, setup.home().join("Documents"));

    let folder = setup.home().join("Pictures");
    let next = setup.start(Some(folder.clone()));
    assert_eq!(next.active_entry.path, folder);
    assert_eq!(next.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(next.path_type, PathType::Icon);
}

#[test]
fn test_expanded_folders_and_the_selection_are_not_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let docs = setup.home().join("Documents");
    model.expanded_entries.insert(docs.clone());
    model
        .selected_entries
        .insert(FileSystemEntry::new(docs, None));
    let _ = update(
        &mut model,
        Message::TogglePathType {
            mode: PathType::Icon,
        },
    );

    let keys: Vec<String> = model.schema.get_ui_state().unwrap().into_keys().collect();
    assert!(
        !keys
            .iter()
            .any(|k| k.contains("expand") || k.contains("select")),
        "{keys:?}"
    );
    let next = setup.restart();
    assert!(next.expanded_entries.is_empty());
    assert!(next.selected_entries.is_empty());
}

#[test]
fn test_values_that_make_no_sense_are_ignored() {
    let setup = Setup::new();
    let db = Schema::open(&setup.db()).unwrap();
    db.save_ui_state(&[
        ("view", "cards".into()),
        ("list_column_widths", "NaN,abc".into()),
        ("sidebar_width", "99999".into()),
        ("column_view_widths", "5,inf".into()),
        ("place", "somewhere".into()),
    ])
    .unwrap();
    let next = setup.restart();
    assert_eq!(next.path_type, PathType::List);
    let defaults = Fyndyr::default();
    assert_eq!(
        next.list_column_widths.widths(),
        defaults.list_column_widths.widths()
    );

    assert_eq!(next.sidebar_width.width(), 400.0);

    assert_eq!(
        column_width_at(&next.column_view_widths, 0),
        MIN_COLUMN_WIDTH
    );
    assert_eq!(
        column_width_at(&next.column_view_widths, 1),
        DEFAULT_COLUMN_WIDTH
    );
    assert_eq!(next.active_entry.path, setup.home());
}

#[test]
fn test_nothing_is_written_when_nothing_changed() {
    let setup = Setup::new();
    let mut model = setup.restart();
    let _ = update(
        &mut model,
        Message::TogglePathType {
            mode: PathType::Icon,
        },
    );
    // An unchanged layout isn't written again
    model
        .schema
        .save_ui_state(&[("view", "list".into())])
        .unwrap();
    mouse_to(&mut model, 10.0);
    assert_eq!(model.schema.get_ui_state().unwrap()["view"], "list");
}

#[test]
fn test_the_sort_is_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    assert_eq!(model.sort_entry_state.column, EntriesSortColumn::Name);
    assert_eq!(model.sort_entry_state.order, SortOrder::Ascending);

    let _ = update(
        &mut model,
        Message::SortEntries {
            column: EntriesSortColumn::Size,
        },
    );
    let next = setup.restart();
    assert_eq!(next.sort_entry_state.column, EntriesSortColumn::Size);
    assert_eq!(next.sort_entry_state.order, SortOrder::Descending);
    let _ = update(
        &mut model,
        Message::SortEntries {
            column: EntriesSortColumn::Size,
        },
    );
    assert_eq!(setup.restart().sort_entry_state.order, SortOrder::Ascending);

    let _ = update(
        &mut model,
        Message::SortEntriesBy {
            column: EntriesSortColumn::Kind,
        },
    );
    let next = setup.restart();
    assert_eq!(next.sort_entry_state.column, EntriesSortColumn::Kind);
    assert_eq!(next.sort_entry_state.order, SortOrder::Ascending);
}

#[test]
fn test_a_sort_that_makes_no_sense_is_ignored() {
    let setup = Setup::new();
    let db = Schema::open(&setup.db()).unwrap();
    db.save_ui_state(&[
        ("sort_column", "colour".into()),
        ("sort_order", "descending".into()),
    ])
    .unwrap();
    let next = setup.restart();
    assert_eq!(next.sort_entry_state.column, EntriesSortColumn::Name);
    assert_eq!(next.sort_entry_state.order, SortOrder::Ascending);

    db.save_ui_state(&[
        ("sort_column", "date_modified".into()),
        ("sort_order", "sideways".into()),
    ])
    .unwrap();
    let next = setup.restart();
    assert_eq!(
        next.sort_entry_state.column,
        EntriesSortColumn::DateModified
    );
    assert_eq!(next.sort_entry_state.order, SortOrder::Descending);
}

#[test]
fn test_the_window_size_is_kept_once_it_settles() {
    let setup = Setup::new();
    let mut model = setup.restart();
    assert_eq!(model.window_size, DEFAULT_WINDOW_SIZE);

    let _ = update(
        &mut model,
        Message::WindowResized {
            size: Size::new(1000.4, 700.6),
        },
    );

    assert_eq!(saved_window_size(&model.schema), DEFAULT_WINDOW_SIZE);

    model.window_resized_at = Some(Instant::now() - WINDOW_SIZE_SETTLE);
    mouse_to(&mut model, 10.0);
    assert_eq!(saved_window_size(&model.schema), Size::new(1000.0, 701.0));
    assert_eq!(setup.restart().window_size, Size::new(1000.0, 701.0));
}

#[test]
fn test_a_window_size_too_small_or_too_large_is_held_to_limits() {
    assert_eq!(window_size_from_text("10,5"), Some(MIN_WINDOW_SIZE));
    assert_eq!(window_size_from_text("99999,99999"), Some(MAX_WINDOW_SIZE));
    assert_eq!(
        window_size_from_text("1280, 800"),
        Some(Size::new(1280.0, 800.0))
    );
    assert_eq!(window_size_from_text("NaN,800"), None);
    assert_eq!(window_size_from_text("1280"), None);
    assert_eq!(window_size_from_text(""), None);

    let setup = Setup::new();
    let db = Schema::open(&setup.db()).unwrap();
    db.save_ui_state(&[("window_size", "wide,tall".into())])
        .unwrap();
    assert_eq!(saved_window_size(&db), DEFAULT_WINDOW_SIZE);
    assert_eq!(setup.restart().window_size, DEFAULT_WINDOW_SIZE);
}

#[test]
fn test_the_icon_size_is_kept() {
    let setup = Setup::new();
    let mut model = setup.restart();
    assert_eq!(model.icon_size, IconSize::Medium);

    let _ = update(
        &mut model,
        Message::SetIconSize {
            size: IconSize::Large,
        },
    );
    assert_eq!(model.schema.get_ui_state().unwrap()["icon_size"], "96");
    assert_eq!(setup.restart().icon_size, IconSize::Large);

    model.path_type = PathType::List;
    let _ = update(&mut model, Message::StepIconSize { bigger: false });
    assert_eq!(setup.restart().icon_size, IconSize::Large);
    model.path_type = PathType::Icon;
    let _ = update(&mut model, Message::StepIconSize { bigger: false });
    assert_eq!(setup.restart().icon_size, IconSize::Medium);
}

#[test]
fn test_ctrl_plus_and_minus_stop_at_the_largest_and_smallest_icons() {
    let setup = Setup::new();
    let mut model = setup.restart();
    model.path_type = PathType::Icon;
    for _ in 0..10 {
        let _ = update(&mut model, Message::StepIconSize { bigger: true });
    }
    assert_eq!(model.icon_size, IconSize::ExtraLarge);
    for _ in 0..10 {
        let _ = update(&mut model, Message::StepIconSize { bigger: false });
    }
    assert_eq!(model.icon_size, IconSize::ExtraSmall);
    assert_eq!(setup.restart().icon_size, IconSize::ExtraSmall);
}

#[test]
fn test_an_icon_size_that_isnt_a_step_lands_on_the_nearest() {
    let setup = Setup::new();
    let db = Schema::open(&setup.db()).unwrap();
    db.save_ui_state(&[("icon_size", "100".into())]).unwrap();
    assert_eq!(setup.restart().icon_size, IconSize::Large);
    db.save_ui_state(&[("icon_size", "9000".into())]).unwrap();
    assert_eq!(setup.restart().icon_size, IconSize::ExtraLarge);
    db.save_ui_state(&[("icon_size", "huge".into())]).unwrap();
    assert_eq!(setup.restart().icon_size, IconSize::Medium);
}
