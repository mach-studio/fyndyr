//! Details of a remote host for its Get Info popup, read over its SSH session.

use crate::hosts::connection::HostConnection;
use crate::hosts::ssh_connect::run_command;
use crate::utils::{format_date_long, format_size, format_time};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Shown for a value that is still loading or that the host didn't report.
pub const UNKNOWN: &str = "N/A";

/// Prints `key=value` lines; each part is optional, so hosts without `/proc` still report what they can.
pub const REMOTE_INFO_COMMAND: &str = r#"echo "arch=$(uname -m)"
echo "kernel=$(uname -sr)"
if [ -r /etc/os-release ]; then . /etc/os-release; echo "os=${PRETTY_NAME:-$NAME}"; elif command -v sw_vers >/dev/null 2>&1; then echo "os=$(sw_vers -productName) $(sw_vers -productVersion)"; else echo "os=$(uname -s)"; fi
if command -v nproc >/dev/null 2>&1; then echo "cores=$(nproc)"; elif command -v sysctl >/dev/null 2>&1; then echo "cores=$(sysctl -n hw.logicalcpu)"; fi
if [ -r /proc/meminfo ]; then awk '/^MemTotal:/ { print "mem_total_kb=" $2 } /^MemAvailable:/ { print "mem_available_kb=" $2 }' /proc/meminfo; elif command -v sysctl >/dev/null 2>&1; then echo "mem_total=$(sysctl -n hw.memsize)"; fi
if [ -r /proc/uptime ]; then echo "uptime=$(cut -d' ' -f1 /proc/uptime)"; elif command -v sysctl >/dev/null 2>&1; then echo "boot=$(sysctl -n kern.boottime)"; fi"#;

/// Returns the remote host's details as display strings, `UNKNOWN` where the host didn't report one.
pub fn remote_host_info(connection: &HostConnection) -> HashMap<&'static str, String> {
    let HostConnection::Connected { session, .. } = connection else {
        return HashMap::new();
    };
    let output = match session.ssh.lock() {
        Ok(ssh) => run_command(&ssh, REMOTE_INFO_COMMAND),
        Err(e) => Err(e.to_string()),
    };
    match output {
        Ok(output) => parse_remote_info(&output, now()),
        Err(e) => {
            tracing::warn!("Couldn't read the remote host's details: {e}");
            HashMap::new()
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Parses the `key=value` lines printed by [`REMOTE_INFO_COMMAND`]. `now` is this computer's Unix time, for macOS boot times.
pub fn parse_remote_info(output: &str, now: u64) -> HashMap<&'static str, String> {
    let values: HashMap<&str, &str> = output
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();
    let get = |key: &str| values.get(key).copied().filter(|v| !v.is_empty());
    let number = |key: &str| get(key).and_then(|v| v.parse::<u64>().ok());

    let mut info = HashMap::new();
    let mut set = |key: &'static str, value: Option<String>| {
        if let Some(value) = value {
            info.insert(key, value);
        }
    };

    set("architecture", get("arch").map(str::to_string));
    set("cores", number("cores").map(|n| n.to_string()));
    set("os", get("os").map(str::to_string));
    set("kernel", get("kernel").map(str::to_string));

    let total = number("mem_total_kb")
        .map(|kb| kb * 1024)
        .or_else(|| number("mem_total"));
    set("total_memory", total.map(format_size));
    let used = match (number("mem_total_kb"), number("mem_available_kb")) {
        (Some(total), Some(available)) => Some(total.saturating_sub(available) * 1024),
        _ => None,
    };
    set("used_memory", used.map(format_size));

    let uptime = get("uptime")
        .and_then(|v| v.split('.').next()?.parse::<u64>().ok())
        .or_else(|| {
            let boot = boot_time(get("boot")?)?;
            Some(now.saturating_sub(boot))
        });
    set("uptime", uptime.map(format_time));
    set(
        "boot_time",
        uptime.map(|up| format_date_long(now.saturating_sub(up) as i64)),
    );
    info
}

/// Returns the boot time in macOS `kern.boottime` output, `{ sec = 1764700000, usec = 0 } ...`.
fn boot_time(text: &str) -> Option<u64> {
    let rest = text.split("sec =").nth(1)?;
    rest.trim_start()
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}
