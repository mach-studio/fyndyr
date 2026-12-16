use chrono::{DateTime, Local};
use dirs::home_dir;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Default log filter when RUST_LOG isn't set: warnings from libraries, Fyndyr's info messages,
/// and only errors from iced_winit, which warns harmlessly while long lists scroll.
pub const DEFAULT_LOG_FILTER: &str = "warn,fyndyr=info,iced_winit=error";

pub fn build_sftp_path(ip: &str, fs_path: &str) -> PathBuf {
    PathBuf::from(format!("sftp://{}{}", ip, fs_path))
}

/// Returns the user's Trash folder: `~/.Trash` on macOS, elsewhere the XDG trash (`$XDG_DATA_HOME/Trash/files`).
/// Without a home folder, returns a nonexistent path, so the Trash reads as empty.
pub fn get_os_trash() -> PathBuf {
    if cfg!(target_os = "macos") {
        home_dir()
            .unwrap_or_else(|| PathBuf::from("/"))
            .join(".Trash")
    } else {
        trash_files_dir(dirs::data_dir())
    }
}

/// Returns `<data dir>/Trash/files`, or under "/.local/share" without one.
pub fn trash_files_dir(data_dir: Option<PathBuf>) -> PathBuf {
    data_dir
        .unwrap_or_else(|| PathBuf::from("/.local/share"))
        .join("Trash")
        .join("files")
}

/// Returns the absolute home folder, else "/"; never panics or returns a relative path.
pub fn home_or_root() -> PathBuf {
    home_dir()
        .filter(|home| home.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn system_time_to_timestamp(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

pub fn format_date(timestamp: i64) -> String {
    let dt = match DateTime::from_timestamp(timestamp, 0) {
        Some(dt) => dt.with_timezone(&Local),
        None => return "--".to_string(),
    };

    let now = Local::now();
    let today = now.date_naive();
    let yesterday = today.pred_opt().unwrap_or(today);
    let time = dt.format("%_I:%M %p");

    match dt.date_naive() {
        d if d == today => format!("Today at {}", time),
        d if d == yesterday => format!("Yesterday at {}", time),
        _ => dt.format("%Y-%m-%d").to_string(),
    }
}

pub fn format_date_long(timestamp: i64) -> String {
    let dt = match DateTime::from_timestamp(timestamp, 0) {
        Some(dt) => dt.with_timezone(&Local),
        None => return "--".to_string(),
    };

    let now = Local::now();
    let today = now.date_naive();
    let yesterday = today.pred_opt().unwrap_or(today);
    let time = dt.format("%_I:%M %p");

    match dt.date_naive() {
        d if d == today => format!("Today at {}", time),
        d if d == yesterday => format!("Yesterday at {}", time),
        _ => dt.format("%A, %B %_d, %Y at %_I:%M %p").to_string(),
    }
}

/// Returns a formatted date, or "--" if unknown, like Finder.
pub fn format_known_date_long(timestamp: Option<i64>) -> String {
    timestamp.map_or_else(|| "--".to_string(), format_date_long)
}

pub fn format_time(seconds: u64) -> String {
    let days = seconds / 86400;
    let hours = (seconds % 86400) / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;

    if days > 0 {
        format!("{}d {:02}:{:02}:{:02}", days, hours, minutes, secs)
    } else {
        format!("{:02}:{:02}:{:02}", hours, minutes, secs)
    }
}

/// Returns whether a Linux TrashItem id (a path to a .trashinfo file) is in the home Trash shown by Fyndyr,
/// never a removable-volume bin.
#[cfg(target_os = "linux")]
pub fn trash_item_is_in_home_bin(item: &trash::TrashItem, files: &std::path::Path) -> bool {
    let Some(root) = files.parent() else {
        return false;
    };
    let info = root.join("info");
    let id = std::path::Path::new(&item.id);
    id.parent() == Some(info.as_path()) && id.extension() == Some(std::ffi::OsStr::new("trashinfo"))
}

pub fn empty_system_trash() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    {
        use trash::os_limited::{list, purge_all};
        tracing::info!("Emptying linux system trash...");
        let files = get_os_trash();
        let items = list()?
            .into_iter()
            .filter(|item| trash_item_is_in_home_bin(item, &files));
        purge_all(items)?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Err("Empty Trash is not implemented on macOS".into())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Err("Unsupported operating system".into())
    }
}

/// Returns a size in decimal units like Finder's (1 KB = 1000 bytes).
pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }

    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit_idx = 0;

    while value >= 1000.0 && unit_idx < UNITS.len() - 1 {
        value /= 1000.0;
        unit_idx += 1;
    }

    if unit_idx == 0 {
        format!("{} B", with_commas(bytes))
    } else {
        format!("{:.2} {}", value, UNITS[unit_idx])
    }
}

pub fn with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut result = String::with_capacity(s.len() + s.len() / 3);

    for (count, c) in s.chars().rev().enumerate() {
        if count > 0 && count % 3 == 0 {
            result.push(',');
        }
        result.push(c);
    }

    result.chars().rev().collect()
}

pub fn is_trash_empty() -> bool {
    let trash = get_os_trash();

    match std::fs::read_dir(&trash) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => true,
    }
}
