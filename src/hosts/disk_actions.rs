//! Disk Utility's actions on the host view's selected volume: First Aid, Erase, Mount / Unmount,
//! Eject and Info (Erase's steps are in `hosts::erase`). Applicable actions and their commands are
//! decided here without side effects; only `run_commands` runs a program.
//!
//! Remote hosts only offer Info (and Refresh), since the others would need root over SSH.
//!
//! Mount, Unmount, First Aid and Erase are Linux-only: on macOS sysinfo names volumes by label,
//! not by /dev device, and Disk Utility does those jobs. A Mac keeps Eject (via `diskutil eject`), Info and Refresh.
use crate::hosts::drive::{kernel_device_name, looks_like_device, Drive};
use crate::hosts::erase::{can_erase, mount_point_of, parent_disk, parse_mounts, ERASE_TIMEOUT};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

// Mount points the system runs from: never unmounted or ejected
const SYSTEM_MOUNTS: [&str; 12] = [
    "/",
    "/boot",
    "/boot/efi",
    "/efi",
    "/home",
    "/usr",
    "/var",
    "/opt",
    "/srv",
    "/tmp",
    "/nix",
    "/recovery",
];

// Folders whose mounts belong to the system or to packages (snaps, macOS)
const SYSTEM_MOUNT_PARENTS: [&str; 5] = ["/System/", "/private/", "/snap/", "/var/", "/usr/"];

// Timeouts for mount, unmount, eject, and a First Aid check (which may wait for a password)
const QUICK_TIMEOUT: Duration = Duration::from_secs(120);
const FIRST_AID_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskAction {
    FirstAid,
    // Erase / reformat a removable volume (asked for on the Erase sheet)
    Erase,
    Mount,
    Unmount,
    Eject,
}

impl DiskAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::FirstAid => "First Aid",
            Self::Erase => "Erase",
            Self::Mount => "Mount",
            Self::Unmount => "Unmount",
            Self::Eject => "Eject",
        }
    }

    /// Returns what the notice says while it runs ("Unmounting").
    pub fn progress(self) -> &'static str {
        match self {
            Self::FirstAid => "Running First Aid on",
            Self::Erase => "Erasing",
            Self::Mount => "Mounting",
            Self::Unmount => "Unmounting",
            Self::Eject => "Ejecting",
        }
    }

    fn timeout(self) -> Duration {
        match self {
            Self::FirstAid => FIRST_AID_TIMEOUT,
            Self::Erase => ERASE_TIMEOUT,
            Self::Mount | Self::Unmount | Self::Eject => QUICK_TIMEOUT,
        }
    }
}

/// The platform the actions run on; they differ on a Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    // Linux (and any other Unix that isn't macOS)
    Linux,
    MacOs,
}

impl Platform {
    /// Returns the platform Fyndyr was built for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// Returns whether Mount, Unmount, First Aid and Erase are offered (Linux only).
    pub fn supports_volume_mount_actions(self) -> bool {
        self == Self::Linux
    }
}

/// Which toolbar buttons can be pressed for the selected volume.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskActions {
    pub first_aid: bool,
    // Removable volumes on Linux only
    pub erase: bool,
    pub mount: bool,
    pub unmount: bool,
    pub eject: bool,
    pub info: bool,
}

impl DiskActions {
    /// Returns which buttons are enabled. `listed`: the drive is one of the host's (not the empty default);
    /// `busy`: another disk action is still running.
    pub fn for_drive(drive: &Drive, listed: bool, is_local: bool, busy: bool) -> Self {
        Self::for_drive_on(Platform::current(), drive, listed, is_local, busy)
    }

    /// Returns `for_drive` as it would be on `platform`.
    pub fn for_drive_on(
        platform: Platform,
        drive: &Drive,
        listed: bool,
        is_local: bool,
        busy: bool,
    ) -> Self {
        if !listed {
            return Self::default();
        }
        // Remote hosts: Info only (see the module comment)
        if !is_local || busy {
            return Self {
                info: true,
                ..Self::default()
            };
        }
        let device = device_path(drive).is_some();
        let mounted = !drive.unmounted;
        let system = is_system_volume(drive);
        // Mount, Unmount and First Aid are Linux-only (see the module comment)
        let linux = platform.supports_volume_mount_actions();
        Self {
            first_aid: linux && device,
            erase: can_erase(platform, drive),
            mount: linux && !mounted && device,
            unmount: linux && mounted && !system && !drive.mount_point.is_empty(),
            // A Mac ejects through diskutil by mount point, so no device needed
            eject: drive.is_removable && !system && (device || mounted),
            info: true,
        }
    }
}

/// Returns the drive's kernel device ("/dev/sdb1"), following a by-uuid or by-label symlink, or `None` for a plain label.
pub fn device_path(drive: &Drive) -> Option<String> {
    let name = drive.name.trim();
    let raw = if name.starts_with("/dev/") {
        name.to_string()
    } else if looks_like_device(name) {
        format!("/dev/{name}")
    } else {
        return None;
    };
    Some(resolve_kernel_node(&raw).unwrap_or(raw))
}

/// Returns the kernel node (`/dev/sdb1`) for a device path or a by-uuid / by-label symlink; other paths are returned unchanged.
pub fn canonical_node(path: &str) -> String {
    let path = path.trim();
    let prepared = if path.starts_with('/') {
        path.to_string()
    } else if looks_like_device(path) {
        format!("/dev/{path}")
    } else {
        return path.to_string();
    };
    resolve_kernel_node(&prepared).unwrap_or(prepared)
}

/// Returns the kernel name ("sdb1") when `drive` is a disk or partition, following by-uuid or by-label symlinks.
/// `None` for a volume label or an unrecognized name.
pub fn block_identity(drive: &Drive) -> Option<String> {
    let path = device_path(drive)?;
    parent_disk(&path)?;
    Some(kernel_device_name(&path).to_string())
}

/// Returns `/proc/mounts` on Linux; empty if it can't be read, and on a Mac.
pub fn proc_mounts() -> String {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/mounts").unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

/// Returns the drive as the mount table describes it.
///
/// After Erase, the host view can disagree with the kernel about whether a stick is mounted and where,
/// which makes Open, Unmount and Eject act on the wrong place. Label-named and Mac volumes, and an
/// unreadable (empty) mount table, are left alone.
pub fn reconcile_drive(drive: &Drive, mounts: &str) -> Drive {
    if mounts.is_empty() {
        return drive.clone();
    }
    let Some(device) = device_path(drive).filter(|path| parent_disk(path).is_some()) else {
        return drive.clone();
    };
    let mut drive = drive.clone();
    if let Some(path) = mount_point_of(&device, mounts) {
        drive.mount_point = path;
        drive.unmounted = false;
        return drive;
    }
    if drive.unmounted || mount_point_listed(&drive.mount_point, mounts) {
        return drive;
    }
    // The remembered folder is no longer a mount: keep its name but don't treat it as mounted
    if drive.label.is_empty() {
        let shown = drive.volume_label();
        if shown != drive.device_id() {
            drive.label = shown;
        }
    }
    drive.mount_point.clear();
    drive.unmounted = true;
    drive
}

fn mount_point_listed(path: &str, mounts: &str) -> bool {
    !path.is_empty()
        && parse_mounts(mounts)
            .iter()
            .any(|mount| mount.mount_point == path)
}

/// Returns the kernel node (`/dev/sdb1`) that `path` is a by-uuid or by-label symlink to.
/// `None` if `path` is already that node or the link can't be read.
pub fn resolve_kernel_node(path: &str) -> Option<String> {
    if parent_disk(path).is_some() {
        return None;
    }
    if let Some(node) = std::fs::canonicalize(path).ok().and_then(|canon| {
        canon
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(node_from_name)
    }) {
        return Some(node);
    }
    let target = std::fs::read_link(path).ok()?;
    let name = target.file_name()?.to_str()?;
    node_from_name(name)
}

fn node_from_name(name: &str) -> Option<String> {
    let candidate = if name.starts_with("/dev/") {
        name.to_string()
    } else {
        format!("/dev/{name}")
    };
    parent_disk(&candidate).is_some().then_some(candidate)
}

/// Returns whether the volume is one the system runs from (root, /boot, /home, ...).
pub fn is_system_volume(drive: &Drive) -> bool {
    matches!(drive.drive_type.as_str(), "Root" | "Boot" | "Home")
        || is_system_mount(&drive.mount_point)
}

pub fn is_system_mount(mount_point: &str) -> bool {
    // No mount point is not "/": a never-mounted stick must not count as the root volume
    if mount_point.is_empty() {
        return false;
    }
    let trimmed = mount_point.trim_end_matches('/');
    let mount_point = if trimmed.is_empty() { "/" } else { trimmed };
    SYSTEM_MOUNTS.contains(&mount_point)
        || SYSTEM_MOUNT_PARENTS
            .iter()
            .any(|parent| mount_point.starts_with(parent))
}

/// The programs on this computer that the actions can use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tools {
    pub udisksctl: bool,
    pub diskutil: bool,
    pub pkexec: bool,
    pub sudo: bool,
    pub root: bool,
    /// A graphical session is running, so pkexec uses its polkit dialog instead of a terminal prompt.
    pub graphical: bool,
}

impl Tools {
    pub fn detect() -> Self {
        Self {
            udisksctl: on_path("udisksctl"),
            diskutil: cfg!(target_os = "macos") && on_path("diskutil"),
            pkexec: on_path("pkexec"),
            sudo: on_path("sudo"),
            // SAFETY: geteuid has no preconditions and can't fail
            root: unsafe { libc::geteuid() } == 0,
            graphical: graphical_session(),
        }
    }
}

/// Returns whether this process is in a graphical session, judged by display and session environment variables.
pub fn graphical_session() -> bool {
    env_nonempty("DISPLAY")
        || env_nonempty("WAYLAND_DISPLAY")
        || matches!(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            Some("x11" | "wayland")
        )
}

fn env_nonempty(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|value| !value.is_empty())
}

/// Returns `pkexec`, plus `--disable-internal-agent` in a graphical session.
///
/// Without the flag, pkexec uses its own text agent when the process has a controlling terminal,
/// and reads the password there; closing stdin doesn't help, since the agent opens the terminal itself.
pub fn pkexec_prefix(graphical: bool) -> Vec<&'static str> {
    if graphical {
        vec!["pkexec", "--disable-internal-agent"]
    } else {
        vec!["pkexec"]
    }
}

/// pkexec's message when the session has no polkit agent to show a dialog.
pub fn missing_polkit_agent(output: &str) -> bool {
    output
        .to_ascii_lowercase()
        .contains("no authentication agent")
}

pub fn polkit_agent_hint() -> &'static str {
    "No password dialog is available. A polkit agent has to be running in this \
     login session (polkit-gnome, the KDE agent, or lxqt-policykit). Start that, \
     then try again."
}

pub(crate) fn on_path(program: &str) -> bool {
    resolve_on_path(program).is_some()
}

/// Returns the absolute path of `program` on PATH, or in the usual bin directories when PATH lacks /usr/bin.
pub fn resolve_on_path(program: &str) -> Option<std::path::PathBuf> {
    let from_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(program))
            .find(|candidate| candidate.is_file())
    });
    from_path.or_else(|| {
        ["/usr/sbin", "/sbin", "/usr/bin", "/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(program))
            .find(|candidate| candidate.is_file())
    })
}

/// Returns the commands that carry out `action`, run in order until one fails.
/// udisksctl comes first, then plain mount / umount / eject; a Mac only ejects, with diskutil.
pub fn plan_commands(
    action: DiskAction,
    drive: &Drive,
    tools: Tools,
) -> Result<Vec<Vec<String>>, String> {
    plan_commands_on(Platform::current(), action, drive, tools)
}

/// Returns `plan_commands` as it would be on `platform`.
pub fn plan_commands_on(
    platform: Platform,
    action: DiskAction,
    drive: &Drive,
    tools: Tools,
) -> Result<Vec<Vec<String>>, String> {
    if action != DiskAction::Eject && !platform.supports_volume_mount_actions() {
        return Err(format!(
            "{} is only available on Linux; use Disk Utility on a Mac.",
            action.label()
        ));
    }
    let device = device_path(drive);
    let mount_point =
        (!drive.unmounted && !drive.mount_point.is_empty()).then(|| drive.mount_point.clone());
    let no_device = || {
        format!(
            "Fyndyr doesn\u{2019}t know the device of \u{201c}{}\u{201d}.",
            drive.volume_label()
        )
    };
    let argv = |parts: &[&str]| {
        parts
            .iter()
            .map(|part| part.to_string())
            .collect::<Vec<_>>()
    };

    let commands = match action {
        DiskAction::Unmount => {
            let target = mount_point.ok_or_else(|| "It isn\u{2019}t mounted.".to_string())?;
            match (&device, tools.udisksctl) {
                (Some(device), true) => vec![argv(&["udisksctl", "unmount", "-b", device])],
                _ => vec![argv(&["umount", &target])],
            }
        }
        DiskAction::Mount => {
            let device = device.ok_or_else(no_device)?;
            if tools.udisksctl {
                vec![argv(&["udisksctl", "mount", "-b", &device])]
            } else {
                vec![argv(&["mount", &device])]
            }
        }
        DiskAction::Eject => {
            if tools.diskutil {
                let target = device.or(mount_point).ok_or_else(no_device)?;
                vec![argv(&["diskutil", "eject", &target])]
            } else {
                let device = device.ok_or_else(no_device)?;
                let mut commands = Vec::new();
                match (&mount_point, tools.udisksctl) {
                    (Some(_), true) => {
                        commands.push(argv(&["udisksctl", "unmount", "-b", &device]))
                    }
                    (Some(target), false) => commands.push(argv(&["umount", target])),
                    (None, _) => {}
                }
                if tools.udisksctl {
                    commands.push(argv(&["udisksctl", "power-off", "-b", &device]));
                } else {
                    commands.push(argv(&["eject", &device]));
                }
                commands
            }
        }
        // Erase needs a name, format and scheme: see hosts::erase
        DiskAction::Erase => return Err("Erase is chosen on the Erase sheet.".to_string()),
        DiskAction::FirstAid => {
            let device = device.ok_or_else(no_device)?;
            // -n: answers "no" to every repair, so nothing changes. sudo -n never waits on a terminal.
            // Absolute fsck path, since pkexec sanitizes PATH; never falls back to bare fsck.
            let fsck = resolve_on_path("fsck")
                .unwrap_or_else(|| Path::new("/usr/sbin/fsck").to_path_buf());
            let fsck = fsck.to_string_lossy();
            let check = [fsck.as_ref(), "-n", device.as_str()];
            let command: Vec<&str> = if tools.root {
                check.to_vec()
            } else if tools.pkexec {
                [pkexec_prefix(tools.graphical).as_slice(), &check[..]].concat()
            } else if tools.sudo {
                [&["sudo", "-n"][..], &check[..]].concat()
            } else {
                return Err(
                    "First Aid needs an administrator password, and neither pkexec (polkit) \
                     nor sudo is installed."
                        .to_string(),
                );
            };
            vec![argv(&command)]
        }
    };
    Ok(commands)
}

/// What a finished command said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandOutcome {
    /// `None` when it was stopped (timed out) or killed by a signal.
    pub code: Option<i32>,
    pub output: String,
}

impl CommandOutcome {
    pub fn succeeded(&self) -> bool {
        self.code == Some(0)
    }
}

/// Runs the commands in turn, stopping at the first failure, and returns the outcome of the last one run.
/// Fails if a program couldn't be started.
pub fn run_commands(
    action: DiskAction,
    commands: &[Vec<String>],
) -> Result<CommandOutcome, String> {
    let mut outcome = CommandOutcome::default();
    for command in commands {
        outcome = run_command(command, action.timeout())?;
        if !outcome.succeeded() {
            break;
        }
    }
    Ok(outcome)
}

pub(crate) fn run_command(command: &[String], timeout: Duration) -> Result<CommandOutcome, String> {
    let Some((program, args)) = command.split_first() else {
        return Ok(CommandOutcome::default());
    };
    tracing::info!("disk action: {}", command.join(" "));
    let mut child = Command::new(program)
        .args(args)
        // English messages, so failures can be recognized
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn\u{2019}t run {program}: {e}"))?;

    // Reads both pipes while waiting, so a chatty fsck can't fill one and stall
    let readers = [
        child.stdout.take().map(read_in_background),
        child.stderr.take().map(read_in_background),
    ];
    let started = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if started.elapsed() > timeout => {
                tracing::warn!("{program} took too long; stopping it");
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("Couldn\u{2019}t wait for {program}: {e}")),
        }
    };
    let output = readers
        .into_iter()
        .flatten()
        .filter_map(|reader| reader.join().ok())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    tracing::debug!("{program} exited with {code:?}: {output}");
    Ok(CommandOutcome { code, output })
}

fn read_in_background(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).trim().to_string()
    })
}

/// Returns why a mount, unmount or eject failed, in words.
pub fn describe_failure(action: DiskAction, label: &str, outcome: &CommandOutcome) -> String {
    let output = outcome.output.to_ascii_lowercase();
    if outcome.code.is_none() {
        return format!(
            "{} \u{201c}{label}\u{201d} didn\u{2019}t finish in time.",
            action.label()
        );
    }
    if output.contains("busy") || output.contains("in use") {
        return format!(
            "\u{201c}{label}\u{201d} is in use. Close the files and windows open on it, \
             then try again."
        );
    }
    if missing_polkit_agent(&output) {
        return polkit_agent_hint().to_string();
    }
    if is_not_authorized(&output) {
        return "You aren\u{2019}t allowed to do this without an administrator password."
            .to_string();
    }
    last_line(&outcome.output)
        .map(str::to_string)
        .unwrap_or_else(|| format!("It stopped with exit code {}.", outcome.code.unwrap_or(-1)))
}

fn is_not_authorized(output: &str) -> bool {
    output.contains("not authorized")
        || output.contains("a password is required")
        || output.contains("permission denied")
        || output.contains("only root")
        || output.contains("must be superuser")
        // util-linux fsck: "You need to be a super user to run fsck."
        || output.contains("super user")
}

fn last_line(output: &str) -> Option<&str> {
    output.lines().map(str::trim).rfind(|line| !line.is_empty())
}

/// What First Aid's check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirstAidVerdict {
    // No problems
    Clean,
    // Problems that need a repair
    ProblemsFound(String),
    // The check didn't run (no permission, cancelled, unsupported)
    NotChecked(String),
}

/// Interprets fsck's exit code and output. fsck: 0 clean, 1/2/4 problems, 8 operational error,
/// 16 usage, 32 cancelled; pkexec 126/127 when the password was refused.
pub fn first_aid_verdict(outcome: &CommandOutcome) -> FirstAidVerdict {
    let lower = outcome.output.to_ascii_lowercase();
    let detail = || last_line(&outcome.output).unwrap_or_default().to_string();
    if lower.contains("if you wish to check the consistency") {
        // fsck.btrfs and fsck.xfs only point to btrfs check / xfs_repair
        return FirstAidVerdict::NotChecked(
            "fsck doesn\u{2019}t check this file system; use btrfs check or xfs_repair -n on it \
             while it\u{2019}s unmounted."
                .to_string(),
        );
    }
    if missing_polkit_agent(&lower) {
        return FirstAidVerdict::NotChecked(polkit_agent_hint().to_string());
    }
    if is_not_authorized(&lower) {
        return FirstAidVerdict::NotChecked(
            "First Aid needs an administrator password, and none was given.".to_string(),
        );
    }
    match outcome.code {
        Some(0) => FirstAidVerdict::Clean,
        Some(1..=7) => FirstAidVerdict::ProblemsFound(detail()),
        Some(126 | 127) => {
            FirstAidVerdict::NotChecked("The administrator password was cancelled.".to_string())
        }
        Some(32) => FirstAidVerdict::NotChecked("The check was cancelled.".to_string()),
        None => FirstAidVerdict::NotChecked("The check didn\u{2019}t finish in time.".to_string()),
        Some(_) if lower.contains("needs to be repaired") || lower.contains("corrupt") => {
            FirstAidVerdict::ProblemsFound(detail())
        }
        Some(_) => FirstAidVerdict::NotChecked(detail()),
    }
}
