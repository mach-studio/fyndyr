use crate::services::persistence::database::favorite::Favorite;
use crate::services::persistence::database::host::Host;
use crate::services::private_files::{create_private_dir_all, make_file_private};
use rusqlite::{Connection, OptionalExtension, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long to wait for another Fyndyr window's write to finish.
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// fyndyr.db: the sidebar's favorites and remote hosts, and the window layout, kept between sessions.
/// Theme, font and scale stay in settings.toml.
#[derive(Debug)]
pub struct Schema {
    connection: Connection,
}

/// fyndyr.db and SQLite's journal files beside it, set to 0600.
fn make_database_private(path: &Path) -> std::io::Result<()> {
    make_file_private(path)?;
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        make_file_private(Path::new(&name))?;
    }
    Ok(())
}

impl Schema {
    /// Opens, creating if needed, fyndyr.db in the user's data folder.
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Self::open(&Self::db_path()?)
    }

    /// Opens persistent storage if possible; a broken or read-only data folder falls back to memory.
    pub fn open_user_or_memory() -> Self {
        Self::new().unwrap_or_else(|e| {
            tracing::error!("Couldn't open fyndyr.db, favorites and hosts won't be kept: {e}");
            Self::in_memory().expect("Failed to open an in-memory database")
        })
    }

    /// Opens, creating if needed, the database at `path`.
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        // Stores hosts and user names, so the folder is 0700 and the database and journals 0600
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_private_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        make_database_private(path)?;
        Self::with_connection(connection)
    }

    /// Opens an in-memory database, for tests or when fyndyr.db can't be opened.
    pub fn in_memory() -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_connection(Connection::open_in_memory()?)
    }

    fn with_connection(connection: Connection) -> Result<Self, Box<dyn std::error::Error>> {
        connection.busy_timeout(BUSY_TIMEOUT)?;
        let db = Self { connection };
        db.init_schema()?;
        Ok(db)
    }

    pub fn db_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
        let mut path = dirs::data_dir().ok_or("Could not find application data directory")?;
        path.push("fyndyr");
        path.push("fyndyr.db");
        Ok(path)
    }

    pub fn version(&self) -> Result<i64, Box<dyn std::error::Error>> {
        Ok(self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    fn init_schema(&self) -> Result<(), Box<dyn std::error::Error>> {
        tracing::trace!("initializing schema...");

        self.connection.execute_batch(
            r#"
            create table if not exists favorites (
                id           integer primary key autoincrement,
                name         text not null,
                path         text not null unique,
                position     integer not null default 0,
                host         text,
                created_at   integer not null default (strftime('%s', 'now'))
            );
            create table if not exists hosts (
                id             integer primary key autoincrement,
                name           text not null,
                ip             text not null unique,
                port           integer not null default 22,
                position       integer not null default 0,
                last_username  text,
                created_at     integer not null default (strftime('%s', 'now'))
            );
            create table if not exists meta (
                key    text primary key,
                value  text not null
            );
            "#,
        )?;

        if self.version()? < 1 {
            self.migrate_to_1()?;
        }
        if self.version()? < 2 {
            self.migrate_to_2()?;
        }

        self.connection.execute_batch(
            "create index if not exists idx_favorites_position on favorites(position);
             create index if not exists idx_hosts_position on hosts(position);",
        )?;

        Ok(())
    }

    /// Migrates to version 1: favorite labels need not be unique. The first table had `name ... unique`,
    /// which SQLite can only drop by rebuilding it.
    fn migrate_to_1(&self) -> Result<(), Box<dyn std::error::Error>> {
        let sql: Option<String> = self
            .connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'favorites'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let name_is_unique = sql.is_some_and(|sql| {
            sql.lines()
                .any(|line| line.trim_start().starts_with("name") && line.contains("unique"))
        });

        let tx = self.connection.unchecked_transaction()?;
        if name_is_unique {
            tracing::info!("migrating fyndyr.db favorites: labels need not be unique");
            tx.execute_batch(
                r#"
                drop index if exists idx_favorites_position;
                alter table favorites rename to favorites_v0;
                create table favorites (
                    id           integer primary key autoincrement,
                    name         text not null,
                    path         text not null unique,
                    position     integer not null default 0,
                    host         text,
                    created_at   integer not null default (strftime('%s', 'now'))
                );
                insert into favorites (id, name, path, position, host, created_at)
                    select id, name, path, position, host, created_at from favorites_v0;
                drop table favorites_v0;
                "#,
            )?;
        }
        tx.execute_batch("PRAGMA user_version = 1")?;
        tx.commit()?;
        Ok(())
    }

    /// Migrates to version 2: a `ui_state` key/value table for the window layout, so new settings are new keys.
    fn migrate_to_2(&self) -> Result<(), Box<dyn std::error::Error>> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute_batch(
            r#"
            create table if not exists ui_state (
                key    text primary key,
                value  text not null
            );
            PRAGMA user_version = 2;
            "#,
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_favorites(&self) -> Result<Vec<Favorite>, Box<dyn std::error::Error>> {
        tracing::trace!("getting favorites...");

        let mut stmt = self.connection.prepare(
            r#"
            SELECT id, name, path, position, host
            FROM favorites
            ORDER BY position ASC, id ASC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(Favorite {
                id: row.get(0)?,
                name: row.get(1)?,
                path: row.get(2)?,
                position: row.get(3)?,
                host: row.get(4)?,
            })
        })?;

        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Replaces the stored favorites with `favorites`, in order, in one transaction. Ids and positions are reassigned.
    pub fn save_favorites(&self, favorites: &[Favorite]) -> Result<(), Box<dyn std::error::Error>> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute("DELETE FROM favorites", [])?;
        {
            let mut insert = tx.prepare(
                "INSERT OR IGNORE INTO favorites (name, path, position, host) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (position, favorite) in favorites.iter().enumerate() {
                insert.execute((
                    &favorite.name,
                    &favorite.path,
                    position as i64,
                    &favorite.host,
                ))?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_hosts(&self) -> Result<Vec<Host>, Box<dyn std::error::Error>> {
        let mut stmt = self.connection.prepare(
            r#"
            SELECT id, name, ip, port, position, last_username
            FROM hosts
            ORDER BY position ASC, id ASC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(Host {
                id: row.get(0)?,
                name: row.get(1)?,
                ip: row.get(2)?,
                port: row.get(3)?,
                position: row.get(4)?,
                last_username: row.get(5)?,
            })
        })?;

        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Replaces the stored hosts with `hosts`, in order, in one transaction.
    pub fn save_hosts(&self, hosts: &[Host]) -> Result<(), Box<dyn std::error::Error>> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute("DELETE FROM hosts", [])?;
        {
            let mut insert = tx.prepare(
                "INSERT OR IGNORE INTO hosts (name, ip, port, position, last_username) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (position, host) in hosts.iter().enumerate() {
                insert.execute((
                    &host.name,
                    &host.ip,
                    host.port,
                    position as i64,
                    &host.last_username,
                ))?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
        Ok(self
            .connection
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), Box<dyn std::error::Error>> {
        self.connection.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )?;
        Ok(())
    }

    /// Returns every stored layout value, by key.
    pub fn get_ui_state(&self) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
        let mut stmt = self.connection.prepare("SELECT key, value FROM ui_state")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<HashMap<_, _>, _>>()?)
    }

    /// Sets these layout values in one transaction, leaving others unchanged.
    pub fn save_ui_state(
        &self,
        values: &[(&str, String)],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut upsert = tx.prepare(
                "INSERT INTO ui_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            for (key, value) in values {
                upsert.execute((key, value))?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

impl Default for Schema {
    /// Opens an isolated in-memory database, so `Fyndyr::default()` is safe in tests.
    /// App startup calls `open_user_or_memory` instead.
    fn default() -> Self {
        Self::in_memory().expect("Failed to open an in-memory database")
    }
}

#[cfg(test)]
mod isolation_tests {
    use super::Schema;
    use crate::app::model::Fyndyr;
    use crate::app::settings::Settings;
    use crate::services::persistence::database::favorite::Favorite;
    use crate::services::persistence::database::host::Host;

    fn main_filename(schema: &Schema) -> String {
        schema
            .connection
            .query_row(
                "SELECT file FROM pragma_database_list WHERE name = 'main'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn assert_memory(schema: &Schema) {
        // Checks before writing fixtures, so a regression never saves dummy entries to a real database
        assert_eq!(
            main_filename(schema),
            "",
            "default database must live only in memory"
        );
    }

    fn fixture_favorites() -> Vec<Favorite> {
        ["Docs", "Pics"]
            .into_iter()
            .map(|name| Favorite {
                name: name.into(),
                path: format!("/{name}"),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn all_default_model_constructors_use_memory() {
        assert_memory(&Schema::default());
        assert_memory(&Fyndyr::default().schema);
        assert_memory(&Fyndyr::new(&Settings::default()).schema);
    }

    #[test]
    fn default_models_cannot_share_sidebar_or_layout_fixtures() {
        let first = Fyndyr::default();
        let second = Fyndyr::default();
        assert_memory(&first.schema);
        assert_memory(&second.schema);
        first.schema.save_favorites(&fixture_favorites()).unwrap();
        first
            .schema
            .save_hosts(&[Host {
                name: "nas".into(),
                ip: "192.0.2.10".into(),
                port: 22,
                ..Default::default()
            }])
            .unwrap();
        first
            .schema
            .save_ui_state(&[("last_path", "/Pics".into())])
            .unwrap();
        first.schema.set_meta("favorites_seeded", "1").unwrap();
        assert_eq!(first.schema.get_favorites().unwrap().len(), 2);
        assert!(second.schema.get_favorites().unwrap().is_empty());
        assert!(second.schema.get_hosts().unwrap().is_empty());
        assert!(second.schema.get_ui_state().unwrap().is_empty());
        assert_eq!(second.schema.get_meta("favorites_seeded").unwrap(), None);
        drop(first);
        assert!(Schema::default().get_favorites().unwrap().is_empty());
    }

    #[test]
    fn explicit_file_backed_models_still_persist_across_sessions() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("fyndyr.db");
        {
            let model = Fyndyr {
                schema: Schema::open(&path).unwrap(),
                ..Default::default()
            };
            assert!(!main_filename(&model.schema).is_empty());
            model.schema.save_favorites(&fixture_favorites()).unwrap();
            model
                .schema
                .save_ui_state(&[("last_path", "/Docs".into())])
                .unwrap();
        }
        let schema = Schema::open(&path).unwrap();
        assert_eq!(
            schema
                .get_favorites()
                .unwrap()
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["Docs", "Pics"]
        );
        assert_eq!(
            schema
                .get_ui_state()
                .unwrap()
                .get("last_path")
                .map(String::as_str),
            Some("/Docs")
        );
        assert!(Fyndyr::default().schema.get_favorites().unwrap().is_empty());
    }
}
