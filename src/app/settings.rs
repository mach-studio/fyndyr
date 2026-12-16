use crate::services::search::query::SearchScope;
use crate::ui::colors::FyndyrColor;
use crate::ui::fonts::DEFAULT_FAMILY;
use iced::theme::palette::Seed;
use iced::Theme;
use iced::Theme::*;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::{fs, io};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme_name: String,
    pub font_family_name: String,
    pub scale_factor: f32,
    pub home_dir: PathBuf,
    pub show_hidden_files: bool,
    pub show_readonly_files: bool,
    pub confirm_empty_trash: bool,

    #[serde(deserialize_with = "or_default")]
    pub search_scope: SearchScope,

    #[serde(deserialize_with = "cache_max_or_default")]
    pub download_cache_max_mib: u64,

    #[serde(deserialize_with = "or_default")]
    pub clear_download_cache_on_quit: bool,
}

// The download cache's size limit when settings.toml doesn't give one: 2 GiB
pub const DEFAULT_DOWNLOAD_CACHE_MAX_MIB: u64 = 2048;

/// Falls back to the default for a setting that can't be read, so the rest of settings.toml is still used.
fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    or_else(deserializer, T::default)
}

/// Falls back to the 2 GiB limit for an unreadable `download_cache_max_mib` (not 0, which means no limit).
fn cache_max_or_default<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    or_else(deserializer, || DEFAULT_DOWNLOAD_CACHE_MAX_MIB)
}

fn or_else<'de, D, T>(deserializer: D, fallback: impl FnOnce() -> T) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let value = toml::Value::deserialize(deserializer)?;
    Ok(value.clone().try_into().unwrap_or_else(|_| {
        tracing::warn!("Couldn't use {value} from settings.toml; using the default");
        fallback()
    }))
}

impl Settings {
    /// Loads settings.toml, using defaults if it is missing or unusable, and returns any problem to show the user.
    pub fn load() -> (Self, Option<String>) {
        match Self::config_path() {
            Some(path) => Self::load_from(&path),
            None => {
                tracing::warn!("No config folder (is HOME set?); using the default settings");
                (Settings::default(), None)
            }
        }
    }

    /// Loads `path`, creating it with the defaults if missing.
    /// A file that can't be read or parsed is never overwritten: it is copied to `settings.toml.bad`,
    /// the defaults are used for this run only, and the reason is returned for the window to show.
    pub fn load_from(path: &Path) -> (Self, Option<String>) {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                tracing::warn!("No config found at {} — creating defaults.", path.display());
                let defaults = Settings::default();
                if let Err(e) = defaults.save_to(path) {
                    tracing::error!("Could not save default settings: {e}");
                }
                return (defaults, None);
            }
            Err(e) => {
                tracing::error!("Couldn't read {}: {e} — using defaults", path.display());
                let problem = format!(
                    "\u{201c}{}\u{201d} couldn\u{2019}t be read ({e}), so the default settings are used until Fyndyr is restarted.",
                    path.display()
                );
                return (Settings::default(), Some(problem));
            }
        };

        let parsed = std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|text| toml::from_str::<Settings>(text).map_err(|e| e.to_string()));
        match parsed {
            Ok(settings) => (settings, None),
            Err(reason) => {
                tracing::error!(
                    "Failed to parse {}: {reason} — using defaults",
                    path.display()
                );
                let backup = bad_copy_path(path);
                let kept = keep_bad_copy(&bytes, &backup);
                if let Err(e) = &kept {
                    tracing::error!("Couldn't keep a copy at {}: {e}", backup.display());
                }
                let mut problem = format!(
                    "\u{201c}{}\u{201d} has a mistake in it, so the default settings are used until it is fixed. The file was left as it is.",
                    path.display()
                );
                if kept.is_ok() {
                    problem.push_str(&format!(
                        " A copy is in \u{201c}{}\u{201d}.",
                        backup.display()
                    ));
                }
                (Settings::default(), Some(problem))
            }
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::config_path().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no config folder (is HOME set?)")
        })?;
        self.save_to(&path)
    }

    /// Writes settings.toml atomically: a temporary file beside it is written, synced, then renamed over it.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let toml_content = toml::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        write_atomically(path, toml_content.as_bytes())
    }

    /// Writes only the settings named in `keys` to `path`, keeping the rest of the file
    /// (comments, and hand edits made meanwhile). The write is atomic (see `write_atomically`).
    /// A missing file is written whole; an unreadable or unparsable file is never overwritten, as in `load_from`.
    pub fn save_keys_to(&self, path: &Path, keys: &[&str]) -> io::Result<()> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return self.save_to(path),
            Err(e) => return Err(e),
        };
        let invalid = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
        let on_disk: toml::Table = toml::from_str(&text).map_err(|e| invalid(e.to_string()))?;
        toml::from_str::<Settings>(&text).map_err(|e| invalid(e.to_string()))?;
        let toml::Value::Table(ours) =
            toml::Value::try_from(self).map_err(|e| invalid(e.to_string()))?
        else {
            return Err(invalid("settings aren't a table".to_string()));
        };

        let mut updated = text;
        for key in keys {
            let value = ours
                .get(*key)
                .ok_or_else(|| invalid(format!("no setting called {key}")))?;
            updated = set_top_level_key(&updated, key, &value.to_string());
        }

        // If the edited text doesn't read back as intended, rewrite the file with these settings changed
        let written = toml::from_str::<toml::Table>(&updated).is_ok_and(|table| {
            keys.iter().all(|key| table.get(*key) == ours.get(*key))
                && on_disk.iter().all(|(key, value)| {
                    keys.contains(&key.as_str()) || table.get(key) == Some(value)
                })
        });
        if !written {
            let mut merged = on_disk;
            for key in keys {
                if let Some(value) = ours.get(*key) {
                    merged.insert((*key).to_string(), value.clone());
                }
            }
            updated = toml::to_string_pretty(&merged).map_err(|e| invalid(e.to_string()))?;
        }
        write_atomically(path, updated.as_bytes())
    }

    /// Returns the download cache's size limit in bytes, or `None` for no limit.
    pub fn download_cache_max_bytes(&self) -> Option<u64> {
        (self.download_cache_max_mib > 0)
            .then(|| self.download_cache_max_mib.saturating_mul(1024 * 1024))
    }

    /// Returns `~/.config/fyndyr/settings.toml`, or `None` when there is no config folder.
    pub fn config_path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("fyndyr").join("settings.toml"))
    }

    /// Returns the current iced theme.
    pub fn theme(&self) -> Theme {
        match self.theme_name.as_str() {
            "FyndyrDark" => self.fyndyr_dark(),
            "FyndyrLight" => self.fyndyr_light(),
            "Dark" => Dark,
            "Light" => Light,
            "Dracula" => Dracula,
            "Nord" => Nord,
            "Moonfly" => Moonfly,
            "Nightfly" => Nightfly,
            "Oxocarbon" => Oxocarbon,
            "Ferra" => Ferra,
            "CatppuccinLatte" => CatppuccinLatte,
            "CatppuccinFrappe" => CatppuccinFrappe,
            "CatppuccinMacchiato" => CatppuccinMacchiato,
            "CatppuccinMocha" => CatppuccinMocha,
            "GruvboxLight" => GruvboxLight,
            "GruvboxDark" => GruvboxDark,
            "KanagawaDragon" => KanagawaDragon,
            "KanagawaLotus" => KanagawaLotus,
            "KanagawaWave" => KanagawaWave,
            "SolarizedLight" => SolarizedLight,
            "SolarizedDark" => SolarizedDark,
            "TokyoNight" => TokyoNight,
            "TokyoNightStorm" => TokyoNightStorm,
            "TokyoNightLight" => TokyoNightLight,
            _ => self.fyndyr_dark(),
        }
    }

    /// Builds the custom theme once, since its whole palette is computed on creation and it is requested many times a frame.
    fn fyndyr_dark(&self) -> Theme {
        static FYNDYR_DARK: LazyLock<Theme> = LazyLock::new(|| {
            Theme::custom(
                "Fyndyr Dark",
                Seed {
                    background: FyndyrColor::DARK_GRAY,
                    text: FyndyrColor::PLATINUM,
                    primary: FyndyrColor::FYNDYR_BLUE,
                    success: FyndyrColor::GREEN,
                    warning: FyndyrColor::YELLOW,
                    danger: FyndyrColor::RED,
                },
            )
        });
        FYNDYR_DARK.clone()
    }
    fn fyndyr_light(&self) -> Theme {
        static FYNDYR_LIGHT: LazyLock<Theme> = LazyLock::new(|| {
            Theme::custom(
                "Fyndyr Light",
                Seed {
                    background: FyndyrColor::OFF_WHITE,
                    text: FyndyrColor::CHARCOAL,
                    primary: FyndyrColor::FYNDYR_BLUE,
                    success: FyndyrColor::DARK_GREEN,
                    warning: FyndyrColor::AMBER,
                    danger: FyndyrColor::DARK_RED,
                },
            )
        });
        FYNDYR_LIGHT.clone()
    }
}

/// Returns `text` with the top-level `key` set to `value`: replaces the line in place
/// (dropping a trailing comment), or adds it before the first table.
fn set_top_level_key(text: &str, key: &str, value: &str) -> String {
    let line_for_key = format!("{key} = {value}");
    let is_key_line = |line: &str| {
        line.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let mut lines: Vec<String> = Vec::new();
    let mut done = false;
    let mut in_table = false;
    for line in text.lines() {
        if line.trim_start().starts_with('[') {
            if !done {
                lines.push(line_for_key.clone());
                done = true;
            }
            in_table = true;
        }
        if !in_table && !done && is_key_line(line) {
            lines.push(line_for_key.clone());
            done = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !done {
        lines.push(line_for_key);
    }
    let mut updated = lines.join("\n");
    updated.push('\n');
    updated
}

/// Returns the path of `settings.toml.bad` beside an unreadable settings.toml.
pub fn bad_copy_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bad");
    path.with_file_name(name)
}

/// Writes the bad file's contents unless the existing copy already holds the same bytes.
fn keep_bad_copy(bytes: &[u8], backup: &Path) -> io::Result<()> {
    if fs::read(backup).is_ok_and(|existing| existing == bytes) {
        return Ok(());
    }
    write_atomically(backup, bytes)
}

/// Writes `contents` to a synced temporary file in `path`'s folder and renames it into place,
/// so a crash or full disk never leaves `path` half written. Creates the folder if needed.
pub fn write_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    use std::io::Write;

    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = parent.join(format!(".{name}.{}.tmp", std::process::id()));

    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        // Keeps the old file's permissions
        if let Ok(meta) = fs::metadata(path) {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        // Syncs the folder so the rename is durable
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Returns a font family name as the `&'static str` iced needs; each distinct name is leaked once and reused.
pub fn intern_font_name(name: &str) -> &'static str {
    static NAMES: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);

    // A poisoned cache starts afresh; names already handed out stay valid
    let mut names = NAMES.lock().unwrap_or_else(|poisoned| {
        let mut names = poisoned.into_inner();
        names.clear();
        NAMES.clear_poison();
        names
    });
    if let Some(interned) = names.get(name) {
        return interned;
    }
    let interned: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(interned);
    interned
}

/// Returns the folder to start in: the configured home folder if it exists, else the user's home folder, else "/".
/// Also returns why the configured folder wasn't used, for the window to show.
pub fn resolve_home_dir(
    configured: &Path,
    system_home: Option<&Path>,
) -> (PathBuf, Option<String>) {
    if configured.is_dir() {
        return (configured.to_path_buf(), None);
    }
    let fallback = system_home
        .filter(|home| home.is_dir())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/"));
    let problem = format!(
        "\u{201c}{}\u{201d} (home_dir in settings.toml) isn\u{2019}t a folder, so \u{201c}{}\u{201d} is shown instead.",
        configured.display(),
        fallback.display()
    );
    (fallback, Some(problem))
}

impl Default for Settings {
    fn default() -> Self {
        let home = crate::utils::home_or_root();
        Self {
            theme_name: "FyndyrDark".to_string(),
            font_family_name: DEFAULT_FAMILY.to_string(),
            scale_factor: 1.0,
            home_dir: home,
            show_hidden_files: false,
            show_readonly_files: false,
            confirm_empty_trash: true,
            search_scope: SearchScope::Folder,
            download_cache_max_mib: DEFAULT_DOWNLOAD_CACHE_MAX_MIB,
            clear_download_cache_on_quit: false,
        }
    }
}
