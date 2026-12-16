<h1><img src="./assets/icons/fyndyr.svg" alt="Fyndyr icon" width="64" height="64" /> Fyndyr</h1>
Pronounced: (FIN-dur) or (FIN-der)

**A lightning fast, file manager for Linux in the style of the MacOS Finder, built in Rust with [Iced](https://github.com/iced-rs/iced). It browses local disks and remote computers over SFTP.**

[![AUR version](https://img.shields.io/aur/version/fyndyr?label=AUR&logo=archlinux)](https://aur.archlinux.org/packages/fyndyr)
[![AUR git](https://img.shields.io/aur/version/fyndyr-git?label=AUR%20(git)&logo=archlinux)](https://aur.archlinux.org/packages/fyndyr-git)
[![License](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)
[![Rust](https://img.shields.io/badge/rust-2021%20edition-orange?logo=rust)](https://www.rust-lang.org/)
[![iced](https://img.shields.io/badge/GUI-iced%20(master)-3645ff)](https://github.com/iced-rs/iced)

<div align="center">
  <img src="./assets/screenshots/about.jpg" alt="About Fyndyr" width="1200" />
</div>

---

## Contents

- [Overview](#overview)
- [Screenshots](#screenshots)
- [Features](#features)
- [Use cases](#use-cases)
- [Installation](#installation)
- [Usage](#usage)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Configuration](#configuration)
- [Themes](#themes)
- [Safety guarantees](#safety-guarantees)
- [Remote hosts (SFTP)](#remote-hosts-sftp)
- [Troubleshooting](#troubleshooting)
- [Roadmap](#roadmap)
- [Development](#development)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

---

## Overview

Fyndyr is a desktop file manager in the style of the macOS Finder. You get a sidebar of favorites and locations, list, icon, and column views, a path bar, Get Info panels, and drag and drop. It works on Linux in the same way it does on macOS.

It also handles other computers. Fyndyr scans your local network for devices, shows which ones run SSH, and opens them over **SFTP**. Remote folders are browsed, searched, copied, moved and renamed like local ones. You can copy files between your computer and a remote host with Copy and Paste.

Every file operation is built to **never overwrite or silently lose data**. Name clashes get Finder-style "copy" names. Renames never replace an existing file, and on file systems with an exclusive rename they are atomic (see [Safety guarantees](#safety-guarantees)). Symlinks are never followed when deleting or moving.

**Cross-device move safety:** when a move requires copying between filesystems,
Fyndyr keeps the source and reports **Move incomplete**, with both paths. This
also applies when the source appears unchanged: checking it and then deleting it
would still leave a race with another application saving a new version. A completed
copy is retained at the destination; verify it before deciding whether to remove
the source. Moves completed by a same-filesystem rename work normally. A copy of
an actively changing file or directory is not a filesystem snapshot.

---

## Screenshots

<h5>Host View</h5>
<img src="./assets/screenshots/host-view.jpg" alt="Local host" width="1200" />

<h5>Remote Host View</h5>
<img src="./assets/screenshots/remote-host-view.jpg" alt="Remote Host" width="1200" />

<h5>Remote Host Login</h5>
<img src="./assets/screenshots/remote-host-login.jpg" alt="Remote Host Login" width="1200" />

<h5>List View</h5>
<img src="./assets/screenshots/list-view.jpg" alt="List View" width="1200" />

<h5>Icon View</h5>
<img src="./assets/screenshots/icon-view.jpg" alt="Icon View" width="1200" />

<h5>Column View</h5>
<img src="./assets/screenshots/column-view.jpg" alt="Column View" width="1200" />

<h5>Host Info</h5>
<img src="./assets/screenshots/host-info.jpg" alt="Host Info" width="1200" />

<h5>Home Info</h5>
<img src="./assets/screenshots/home-info.jpg" alt="Home Info" width="1200" />

---

## Features

### Browsing and views
- **Three views:** **List**, **Icon** and **Column**. Switch between them with the toolbar's View buttons.
- **List view**
  - Columns for **Name**, **Date Modified**, **Size** and **Kind**.
  - Click a column header to sort by it. Click again to reverse the order. A new column starts ascending, except Date and Size, which start newest or largest first.
  - Drag a column's edge to resize it.
  - Click a folder's disclosure arrow to expand it in place and see its contents without leaving the current folder. Expanded folders stay open after a refresh.
- **Icon view:** a grid of large icons, with **image thumbnails** for PNG and JPEG files. Thumbnails get a soft drop shadow, except images with transparency.
- **Text-page previews:** in Icon view, every plain-text file, whatever its name, shows a page with the start of the file and its extension. Text is recognized from the file's content (ASCII or UTF-8 text, even without a text extension). Other files, and text files not read yet, show their kind's icon.
- **Column view**
  - Miller columns, one per folder level.
  - Select a file to see a **preview column**: an image, or the start of a text file in a scrollable text box. Any file whose content is plain text gets the text box, whatever its name.
  - Right-click the empty space of a column for that column's folder menu (New Folder, New File, Paste and so on), without changing the columns shown. Search results have no empty-space menu.
  - Drag a column's edge to resize it.
- **Large folders stay fast.** Lists are virtualized: only the visible rows are built, and folders load in the background.
- **Icons by file type:** folders, documents, images, audio, video, archives, PDFs, spreadsheets, source code, config files, applications and more. Home, Desktop, Documents, Downloads, Movies, Music, Pictures, Public and Library get their own special folder icons.
- **Show or hide hidden files** with <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>.</kbd>. This also shows or hides read-only files.
- **Symlinks** get an alias badge. A link to a folder is shown as a folder, but it has no expand arrow, so the view never loops through links.

### Navigation
- **Back** and **Forward** walk the history of places you've visited: folders, hosts, the Network and the Trash. Each button is dimmed when there is nowhere to go. From the keyboard, use <kbd>Alt</kbd>+<kbd>←</kbd> / <kbd>→</kbd> or <kbd>Ctrl</kbd>+<kbd>[</kbd> / <kbd>]</kbd>. If your Hyprland config binds <kbd>Alt</kbd>+<kbd>←</kbd> / <kbd>→</kbd> (as some do; upstream's defaults use <kbd>Super</kbd>+arrows), use <kbd>Ctrl</kbd>+<kbd>[</kbd> / <kbd>]</kbd> or the toolbar arrows for Back and Forward.
- **Enclosing folder:** <kbd>Ctrl</kbd>+<kbd>↑</kbd> or <kbd>Alt</kbd>+<kbd>↑</kbd> opens the parent of the folder you're in.
- **Path bar** in the footer: each step of the current path is shown. Click one to jump there, or drop files on it.
- **Status bar:** shows the number of items and the free space on the current disk.
- **Double-click** a folder to open it. Double-click a file to open it in its default application, which is `xdg-open` on Linux and `open` on macOS. A remote file is downloaded to a local cache first, then opened.
- Select with the **keyboard**: <kbd>↑</kbd>/<kbd>↓</kbd> moves the selection, and <kbd>Shift</kbd> extends it. In list view, <kbd>→</kbd> and <kbd>←</kbd> expand and collapse the selected folder (with <kbd>Shift</kbd>, every selected folder). In icon and column views, all four arrows move the selection, and in column view <kbd>←</kbd> / <kbd>→</kbd> move between columns.
- **Page Up**, **Page Down**, **Home** and **End** scroll the view by a screenful or to the top or bottom, without moving the selection.
- The **window title** shows the name of the folder, host or place you are in.

### Sidebar
- **Favorites** start as Home, Documents, Downloads, Movies, Music and Pictures.
  - **Add** a favorite by dragging a local folder or file onto the Favorites list. A line shows where it will land.
  - **Reorder** favorites by dragging them.
  - **Drop files onto a favorite** to move or copy them into that folder.
  - Right-click a favorite for **Rename** (renames the label), **Remove from Sidebar** and **Get Info**.
- **Locations:** your local computer (with its drives), **Network** and **Trash**.
- **Remote Hosts:** every SSH host you connect to is added here. Right-click a host to **Remove From Sidebar** or **Get Info**.
- Drag the sidebar's edge to **resize** it.
- **Under Hyprland**, which draws no title bar, a close button sits at the top of the sidebar. Other desktops use their own window frame's close button.

### File operations
- **New Folder** and **New File** create "Untitled folder" and "Untitled file". If the name is taken, the next free name is used ("Untitled folder 2", and so on).
- **Rename in place:** pick Rename from the right-click menu, or press <kbd>Enter</kbd> or <kbd>F2</kbd> with one item selected. Press <kbd>Enter</kbd> or click elsewhere to commit, or <kbd>Esc</kbd> to cancel. Names are validated: no empty names, no `/`, and no names over 255 bytes.
- **Copy and Paste** with <kbd>Ctrl</kbd>+<kbd>C</kbd> and <kbd>Ctrl</kbd>+<kbd>V</kbd>. This also works **between computers**: copy on a remote host, then paste into a local folder, or the other way round.
- **Duplicate** with <kbd>Ctrl</kbd>+<kbd>D</kbd>. It makes a "name copy" next to the original. Copies of copies count up, so you get "photo copy 2.jpg" rather than "photo copy copy.jpg".
- **Compress** from the right-click menu makes a zip archive next to the items: "name.zip" for one item, "Archive.zip" for several. It works on remote hosts too, and never overwrites.
- **Move to Trash** with <kbd>Ctrl</kbd>+<kbd>Backspace</kbd> or <kbd>Ctrl</kbd>+<kbd>Delete</kbd> (<kbd>⌘ Cmd</kbd>+<kbd>Delete</kbd> on macOS). On Linux, a plain <kbd>Delete</kbd> also works. A plain <kbd>Backspace</kbd> never trashes anything.
- **Background jobs:** copies, moves, pastes, duplicates, compressing and remote downloads run in the background.
  - A job panel shows each job's progress.
  - Each job has a **cancel** button.
  - When a job finishes, a summary is shown as a toast.
- **Errors never interrupt you with a modal.** They appear as dismissible toast notifications.

### Drag and drop
- **Drag one item or a whole selection.** The drag image shows a count badge when you drag more than one item.
- A drag only starts after the pointer moves 6 px, so ordinary clicks and double-clicks aren't mistaken for drags.
- **Dropping moves by default.** Hold <kbd>Ctrl</kbd> on Linux, or <kbd>Option</kbd> on macOS, to **copy** instead.
- **Drop targets:**
  - folders in the list, icon or column view;
  - empty space in the current folder;
  - any step of the **path bar**;
  - a **favorite** in the sidebar, to move or copy into it;
  - the gap between favorites, which adds a new favorite;
  - the **Trash**.
- **Autoscroll:** drag near the top or bottom edge of a list, icon grid or column and it scrolls.
- **Safe drops:**
  - A folder can't be dropped into itself.
  - Items dropped into the folder they're already in stay put.
  - Name clashes get "copy" names. Nothing is overwritten.
- <kbd>Esc</kbd> cancels a drag in progress.

### Search
- Click **Search** in the toolbar (or press <kbd>Ctrl</kbd>+<kbd>F</kbd>) and type. **Filename** matches appear as you type: a case-insensitive match on any part of the name. <kbd>Enter</kbd> searches right away.
- Click **Contents** on the search line to search *inside* files instead: a case-insensitive text search powered by ripgrep's libraries. Binary files are skipped.
- **Scope:** search the **current folder** and everything below it, or the **whole computer** (the computer's or host's name on the search line). "Whole computer" means `/`, or the remote host's root.
- A whole-computer search skips virtual and network file systems (`/proc`, `/sys`, `/dev`, network mounts and so on). Content search also skips files larger than 64 MiB.
- **Results stream in** as they're found, up to 5,000. The count shows when the limit is reached.
- **Remote search** is by filename only. Content search is local.
- <kbd>Esc</kbd> closes search.

### Get Info
- **Files and folders**
  - **General:** kind, size, created and modified dates.
  - **More Info** (folders): counts the total size, files and folders, and finds the newest and oldest items. It counts in the background, updating as it goes.
  - **Preview:** an image, or text in a scrollable text box (for text files and any file whose content is plain text).
  - **Sharing & Permissions:** read and write access for the owner, group and everyone.
- **Favorites, hosts, the Network and the Trash** each have their own Get Info panel.
- Sections are collapsible.

### Hosts and drives
- The **local host** view lists every mounted drive with an icon by type (SSD, HDD, NVMe, USB or removable). For each drive it shows:
  - a **capacity bar** with used and available space;
  - its file system, mount point and capacity details.
- **Remote hosts** list their drives too, by running `df` over SSH.
- Double-click a drive to browse it.

### Network discovery
- The **Network** view scans your LAN in two phases:
  1. **ARP:** the system's ARP table lists recently active devices (read from `/proc/net/arp` on Linux, `arp -a` on macOS; nothing extra to install).
  2. **mDNS / DNS-SD:** it browses about 24 common service types (SSH, SMB, AFP, HTTP, IPP, printers and scanners, AirPlay, Chromecast, HomeKit, Matter and more), plus any other types announced on the network.
- Devices are listed with **host name, IPv4 address, port and full service name**. Click a column header to sort, and drag a column's edge to resize it.
- **SSH hosts (port 22) are highlighted.** Click one to open the login dialog.

### Remote access (SFTP)
- Connect over **SSH/SFTP**. Authentication is tried in this order:
  1. **ssh-agent**;
  2. `~/.ssh/id_ed25519`, then `~/.ssh/id_rsa`;
  3. **password**.
- **Host keys are verified against `~/.ssh/known_hosts` before any credential is sent**, just like OpenSSH.
  - **Supported formats:** hashed entries, `[host]:port`, wildcards, negation and `@revoked`.
  - **First connection:** the SHA256 fingerprint is shown, and you choose **Trust and Connect**. The key is then added to `known_hosts`.
  - **Changed or revoked key:** the connection is refused, with instructions to fix it.
- Remote folders support listing, opening (download then open), new file and folder, rename, copy and paste, duplicate, moving with drag and drop, filename search, and Get Info.
- Remote hosts have no Trash. **Deleting on a remote host asks for confirmation** first, then deletes permanently.
- Timeouts mean a dead host can't hang the app: 10 s to connect, 30 s per request.

### Trash
- Uses the system Trash: the freedesktop.org Trash on Linux, and the Finder Trash on macOS.
- Click Trash in the sidebar to browse it. Right-click it for **Empty Trash**.
- The sidebar icon shows whether the Trash is empty or full.
- **Trashing a symlink moves only the link,** never the file or folder it points to.

### Look and feel
- **24 themes,** including a custom **Fyndyr Dark** default. See [Themes](#themes).
- **Selection and accent colors are always Fyndyr Blue with white text,** in every theme, like Finder.
- Folder icons keep their macOS-style blue in every theme.
- Right-click menus for files, folders, empty space (New Folder, New File, Paste, Get Info, and Sort By with Name, Date Modified, Size or Kind), favorites, hosts, the Network and the Trash.
- Bundled fonts: [Inter](https://rsms.me/inter/) for the interface and Symbols Nerd Font for icons. The UI font and scale factor are configurable.
- Characters the UI font doesn't have, such as Chinese, Japanese and Korean, are drawn from installed system fonts. Without a font that has them they show as boxes; on Arch, install `noto-fonts-cjk`.

---

## Use cases

- **Daily file management on Linux** with a familiar, Finder-like layout, without GNOME or KDE dependencies.
- **Managing a home server, NAS or Raspberry Pi:** find it on the Network view, log in with your SSH key, and drag files around.
- **Moving files between machines:** copy on one host and paste on another. No `scp` command lines needed.
- **Finding text in a project or across your disk** with fast, ripgrep-powered content search.
- **Checking disk usage:** drive capacity bars, plus Get Info on any folder to count its size, files and folders.
- **Exploring your LAN:** see printers, cast devices, SMB shares and SSH hosts at a glance.
- **macOS users on Linux** who miss Finder's column view, path bar and keyboard habits.

---

## Installation

### Arch Linux (AUR)

> [!NOTE]
> Package names are placeholders until they are published: `fyndyr` is the release build, and `fyndyr-git` is the latest commit.

With an AUR helper:

```bash
# Latest release
yay -S fyndyr        # or: paru -S fyndyr

# Latest development version
yay -S fyndyr-git    # or: paru -S fyndyr-git
```

Manually with `makepkg`:

```bash
git clone https://aur.archlinux.org/fyndyr.git
cd fyndyr
makepkg -si
```

The package installs:

| Path | Purpose |
|---|---|
| `/usr/bin/fyndyr` | The application |
| `/usr/share/applications/fyndyr.desktop` | Desktop entry |
| `/usr/share/icons/hicolor/scalable/apps/fyndyr.svg` | Application icon |
| `/usr/share/licenses/fyndyr/` | Fyndyr's MIT license, and the Inter (OFL 1.1) and Symbols Nerd Font (MIT) licenses |

### Dependencies

| | Arch packages |
|---|---|
| **Runtime** | `glibc` `libgcc` `openssl` `libssh2` `sqlite` `xdg-utils` (opens files in their default apps) `fontconfig` `libxkbcommon` `libxkbcommon-x11` `wayland` `libx11` `libxcursor` `libxi` `libxrandr` `vulkan-icd-loader` `hicolor-icon-theme` |
| **Build** | `rust` 1.93 or newer (or `rustup`; tested with 1.99.1 and 1.100.1) `cargo` `git` `pkgconf` |
| **Optional** | `openssh`: `ssh-agent` and key management · a Vulkan driver (`vulkan-radeon`, `vulkan-intel` or `nvidia-utils`), or Fyndyr falls back to OpenGL or software rendering · `noto-fonts-cjk`: Chinese, Japanese and Korean names (any installed font with those characters works) |

The AUR package links the system `libssh2` (`LIBSSH2_SYS_USE_PKG_CONFIG=1`); a plain `cargo build` may build the bundled copy instead. Network discovery reads `/proc/net/arp` directly, so `net-tools` isn't needed.

### Linux packages for Host disk actions

Mount, Unmount, Eject, First Aid and Erase on the local Host view use the system tools below. Erase is Linux-only. Nothing here is a bundled formatter: Fyndyr runs `wipefs`, `sfdisk` and `mkfs` through `pkexec`.

Erase notes which drive you confirmed: its serial number, size, device number and the kernel's disk sequence number. Fyndyr checks them again before asking for the password, and the root script checks them after the password and before every step. If you swap sticks while the password prompt is up, nothing is erased.

| Arch package | What Fyndyr runs it for |
|---|---|
| `util-linux` | `lsblk` (unmounted USB sticks), `mount` / `umount` / `eject` if udisks is absent, `fsck` (First Aid), `wipefs` and `sfdisk` (Erase with a new partition map) |
| `dosfstools` | `mkfs.fat` — MS-DOS (FAT32) |
| `exfatprogs` | `mkfs.exfat` — ExFAT |
| `e2fsprogs` | `mkfs.ext4` — ext4 |
| `ntfs-3g` | `mkfs.ntfs` — NTFS |
| `udisks2` | `udisksctl` — mount, unmount, eject, and mounting a volume again after Erase |
| `polkit` | `pkexec` — the one administrator password for First Aid and Erase |

The password is the desktop's polkit dialog, including when Fyndyr is started from a terminal inside that login. That needs a polkit authentication agent already running in the session:

| Desktop | Arch package |
|---|---|
| GNOME, and most window managers | `polkit-gnome` |
| KDE Plasma | `polkit-kde-agent` |
| LXQt | `lxqt-policykit` |

GNOME and Plasma start their agent with the session. A window manager such as i3 or Sway needs the agent in its autostart. The desktop entry (`Terminal=false`) inherits the session bus; a terminal on the desktop does too, as long as `DISPLAY` or `WAYLAND_DISPLAY` is set. A raw TTY or an SSH session with no agent has no dialog: `pkexec` asks on that terminal instead. `sudo` is only a fallback, and only when it can run without a password prompt (`sudo -n`).

### Build from source

```bash
git clone https://github.com/mach-studio/fyndyr.git fyndyr
cd fyndyr
cargo build --release --locked
./target/release/fyndyr
```

Fyndyr tracks **iced's `master` branch** in `Cargo.toml`, pinned to commit `1778a675`; the committed `Cargo.lock` pins the exact iced commit too, so `--locked` builds are reproducible. The first build fetches iced from Git and takes a while.

To install by hand:

```bash
sudo install -Dm755 target/release/fyndyr        /usr/bin/fyndyr
sudo install -Dm644 assets/fyndyr.desktop        /usr/share/applications/fyndyr.desktop
sudo install -Dm644 assets/icons/fyndyr.svg      /usr/share/icons/hicolor/scalable/apps/fyndyr.svg
```

On **macOS**, `cargo build --release` works as is. OpenSSL is vendored there.

---

## Usage

```bash
fyndyr
```

You can also launch **Fyndyr** from your application menu.

- Fyndyr opens in your home folder. Pick a favorite, a drive, the Network or the Trash from the sidebar.
- **Right-click** almost anything for its actions. Right-click empty space for New Folder, New File, Paste and Sort By.
- **To browse another computer:**
  1. Click **Network** and wait a few seconds for the scan.
  2. Click a highlighted SSH host and log in.
  3. The host appears under **Remote Hosts**.
- **To copy between computers:**
  1. Select files and press <kbd>Ctrl</kbd>+<kbd>C</kbd>.
  2. Switch to the other host's folder and press <kbd>Ctrl</kbd>+<kbd>V</kbd>.

---

## Keyboard shortcuts

On Linux, <kbd>Ctrl</kbd> is used where macOS uses <kbd>⌘ Cmd</kbd>.

| Shortcut | Action |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Select all |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | Copy selected items |
| <kbd>Ctrl</kbd>+<kbd>V</kbd> | Paste into the current folder (works across hosts) |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Duplicate |
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | New window |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | New folder |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>N</kbd> | New file |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> or <kbd>Ctrl</kbd>+<kbd>↓</kbd> | Open the selected item |
| <kbd>Ctrl</kbd>+<kbd>I</kbd> | Get Info |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Search |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>.</kbd> | Show / hide hidden (and read-only) files |
| <kbd>Ctrl</kbd>+<kbd>=</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> | Bigger / smaller icons (icon view) |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>S</kbd> | Show / hide the sidebar |
| <kbd>Ctrl</kbd>+<kbd>W</kbd> or <kbd>Ctrl</kbd>+<kbd>Q</kbd> | Quit (asks first while files are being copied) |
| <kbd>Ctrl</kbd>+<kbd>Backspace</kbd> or <kbd>Ctrl</kbd>+<kbd>Delete</kbd> | Move to Trash (asks first, then deletes permanently, on remote hosts) |
| <kbd>Delete</kbd> | Move to Trash (**Linux only**) |
| <kbd>Alt</kbd>+<kbd>←</kbd> / <kbd>→</kbd> or <kbd>Ctrl</kbd>+<kbd>[</kbd> / <kbd>]</kbd> | Back / Forward (use <kbd>Ctrl</kbd>+<kbd>[</kbd> / <kbd>]</kbd> if your Hyprland config binds <kbd>Alt</kbd>+<kbd>←</kbd> / <kbd>→</kbd>) |
| <kbd>Ctrl</kbd>+<kbd>↑</kbd> or <kbd>Alt</kbd>+<kbd>↑</kbd> | Enclosing folder |
| <kbd>↑</kbd> / <kbd>↓</kbd> | Move the selection (icon and column views: all four arrows) |
| <kbd>Shift</kbd>+<kbd>↑</kbd> / <kbd>↓</kbd> | Extend the selection |
| <kbd>→</kbd> / <kbd>←</kbd> | List view: expand / collapse the selected folder (<kbd>Shift</kbd>: every selected folder) |
| <kbd>Page Up</kbd> / <kbd>Page Down</kbd> | Scroll up / down a screenful, leaving the selection |
| <kbd>Home</kbd> / <kbd>End</kbd> | Scroll to the top / bottom, leaving the selection |
| <kbd>Enter</kbd> or <kbd>F2</kbd> | Rename the selected item · <kbd>Enter</kbd> also commits a rename, searches now in the search field, and opens the selected drive on a host |
| <kbd>Esc</kbd> | Cancel a drag, rename or dialog · close the menu, Get Info or search · clear the selection |

| Mouse | Action |
|---|---|
| Click | Select |
| <kbd>Shift</kbd>+Click | Select a range |
| <kbd>Ctrl</kbd>+Click | Add or remove from the selection |
| Double-click | Open a folder, file or drive |
| Right-click | Context menu |
| Drag | Move (<kbd>Ctrl</kbd> on Linux / <kbd>Option</kbd> on macOS to copy) |

---

## Configuration

Fyndyr follows the XDG base directories, through the `dirs` crate.

| What | Linux | macOS |
|---|---|---|
| Settings | `~/.config/fyndyr/settings.toml` | `~/Library/Application Support/fyndyr/settings.toml` |
| Database | `~/.local/share/fyndyr/fyndyr.db` | `~/Library/Application Support/fyndyr/fyndyr.db` |
| Remote file cache | `~/.cache/fyndyr/remote/<host:port>/…` | `~/Library/Caches/fyndyr/remote/…` |
| SSH trust & keys | `~/.ssh/known_hosts`, `~/.ssh/id_ed25519`, `~/.ssh/id_rsa` | same |

The database folder and the download cache are private to you (`0700`, with `fyndyr.db` `0600`), and so is a `known_hosts` Fyndyr creates. Files downloaded to open are never marked executable.

On first run, Fyndyr writes `settings.toml` with the defaults. Example `settings.toml`:

```toml
theme_name = "FyndyrDark"           # see Themes below
font_family_name = "Inter"          # bundled; or any installed font family
scale_factor = 1.0                  # UI zoom, e.g. 1.25 for HiDPI
home_dir = "/home/you"              # folder Fyndyr opens in (default: your home)
show_hidden_files = false
show_readonly_files = false
confirm_empty_trash = true          # ask before Empty Trash
search_scope = "current_folder"     # or "this_computer"
download_cache_max_mib = 2048       # remote-file cache limit; 0 = no limit
clear_download_cache_on_quit = false
```

The sort, view, column widths, icon size, window size and sidebar live in `fyndyr.db`, not here; Fyndyr remembers them as you change them.

If `home_dir` isn't a folder, Fyndyr falls back to your real home folder, or to `/`, and tells you why. Missing keys take their default values, and a single value that can't be used (a misspelt choice) takes its default. A file that can't be parsed at all is **left as it is**: Fyndyr keeps a copy as `settings.toml.bad`, uses the defaults until you fix it, and says so when it opens. Settings are always written whole (to a temporary file, then renamed), so a crash never leaves half a file.

### Logging

Logs go to stderr through `tracing`, in color only when stderr is a terminal. The default filter is `warn,fyndyr=info,iced_winit=error`: warnings from everything and Fyndyr's own milestones, without the paths it touches. Override it with `RUST_LOG`:

```bash
RUST_LOG=fyndyr=debug fyndyr            # what Fyndyr is doing, with paths
RUST_LOG=fyndyr=trace,iced=warn fyndyr  # very detailed
```

---

## Themes

Set `theme_name` in `settings.toml` to one of:

| Dark | Light |
|---|---|
| `FyndyrDark` *(default)* · `Dark` · `Dracula` · `Nord` · `Moonfly` · `Nightfly` · `Oxocarbon` · `Ferra` · `CatppuccinFrappe` · `CatppuccinMacchiato` · `CatppuccinMocha` · `GruvboxDark` · `KanagawaDragon` · `KanagawaWave` · `SolarizedDark` · `TokyoNight` · `TokyoNightStorm` | `FyndyrLight` · `Light` · `CatppuccinLatte` · `GruvboxLight` · `KanagawaLotus` · `SolarizedLight` · `TokyoNightLight` |

All colors come from the theme's palette. Only a few are fixed:
- **Fyndyr Blue** for selection and accents, always with white text.
- **Folder Blue**, which matches macOS folders.
- Pure white or black for emphasis: white on dark themes, black on light ones.

An unknown name falls back to Fyndyr Dark.

---

## Safety guarantees

- **Nothing is ever overwritten.** Paste, drop and duplicate pick a free "… copy" name when the target name is taken.
- **No-replace rename:**
  - `renameat2(RENAME_NOREPLACE)` on Linux, and `renamex_np(RENAME_EXCL)` on macOS. These are atomic: a rename can't clobber a file that appeared at the last moment.
  - Where the file system doesn't support those, a file is hard-linked to its new name and then the old name is removed. This still never replaces anything, but it is **not atomic**: both names exist for a moment, and if the old name can't be removed both are kept and the error says where.
  - Folders can't use that fallback, so renaming one there fails with an "unsupported" error instead of risking a replacing rename. On a file system without hard links the link step fails and nothing is renamed.
  - On a remote host, Fyndyr checks that the new name is free and asks the SFTP server to rename without overwriting.
- **Trash browsing protects payload and metadata:** Rename, Duplicate, Compress, Paste, creating
  files/folders, re-trashing, external file opening, and ordinary drag/drop are
  disabled there. Browsing, previews, Get Info, sorting, and Copy remain available.
  Worker path checks also protect the home Trash through local Favorites/aliases,
  including Linux's sibling `info` directory. Empty Trash uses the dedicated Trash
  API. On Linux, right-click a whole top-level home Trash item (or a selection)
  and choose **Restore**. Get Info shows its original location and deletion date
  in local time, loaded from [freedesktop `.trashinfo` metadata](https://specifications.freedesktop.org/trash/latest/) on a worker.
  Restore never overwrites, never guesses a missing original name, and never
  recreates a missing parent folder automatically. Invalid/missing metadata,
  unavailable parents, occupied destinations (including broken symlinks), and
  cross-filesystem moves leave the item and metadata in Trash. A batch continues
  after individual failures and reports errors while refreshing successful moves.
  Metadata is removed only after a successful move and directory sync; cleanup
  failures report the restored location without rolling back or deleting it.
  Trash supports Filenames and Contents search, with results in list, icon, and
  column views. Its search scope is always the displayed home Trash payload,
  excluding the sibling metadata directory, regardless of the general search
  scope preference. Restore is available only for whole top-level matches;
  nested matches must be restored with their parent folder. Restore and Empty
  Trash refresh an active query, including after a metadata cleanup failure.
  Nested children must be restored with their whole trashed folder. macOS Restore,
  per-volume Trash, and per-item permanent deletion are not implemented yet.
  These application checks are not a sandbox against another process swapping
  paths concurrently. Empty Trash in another application can still race a restore.
- **Orderly quit:** window close, the sidebar close button, and Cmd/Ctrl+W or Q wait for
  active file operations. Choose Keep Open, Wait and Quit, or Cancel Jobs and Quit.
  Cancellation waits for cleanup; rename and Trash mutations must finish. A failed
  operation cancels quitting so its error remains visible. Force termination or
  a system crash cannot provide this orderly-shutdown behavior.
- **Moves across devices** copy and retain the source, reporting **Move incomplete**.
  Automatic source deletion is disabled to avoid removing concurrent saves.
- **Staged replacement:**
  - A downloaded file replaces a cached copy only after it has fully arrived.
  - The old copy is kept as a backup until the swap succeeds.
- **Symlinks are never followed** when listing, counting, copying, moving, trashing or deleting. Trashing a link removes **only the link**.
- **Remote deletes need confirmation,** since remote hosts have no Trash.
- **SSH host keys are verified before any credential is sent.** Changed or revoked keys are refused.
- **Cancellation is distinct from failure:** cancelling a job is never reported as an error.
- **A folder can't be moved or copied into itself.**

---

## Remote hosts (SFTP)

- **Requirements:** the remote host must run an SSH server with the SFTP subsystem enabled, which is the default for OpenSSH.
- **Drive list:** found with `df` on the remote host. Hosts that don't report usage show "Capacity information unavailable".
- **Search:** filename search works remotely. Content search is local only.
- **Opening a remote file:** it is downloaded to `~/.cache/fyndyr/remote/` and opened from there. Changes aren't uploaded back automatically.
- **Discovery:** only devices advertising SSH on **port 22** are offered for login.

---

## Troubleshooting

| Problem | Fix |
|---|---|
| The window doesn't open, or there are wgpu/Vulkan errors | Install `vulkan-icd-loader` and your GPU's Vulkan driver. On Wayland, check that `wayland` and `libxkbcommon` are installed. Try `WGPU_BACKEND=gl fyndyr`. |
| The Network view finds few or no devices | Allow mDNS (UDP 5353) in your firewall, and run `avahi-daemon` if you use it. |
| "The host key … has changed" | If the change is expected, run `ssh-keygen -R "<host>"`, then connect again. |
| Login fails with a key | Check that `ssh-agent` is running (`ssh-add -l`), or that your key is at `~/.ssh/id_ed25519` or `~/.ssh/id_rsa`. |
| Files don't open on double-click | Install `xdg-utils` and set the default apps (`xdg-mime`). |
| Hidden files aren't shown | Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>.</kbd>. |
| Too much log output | `RUST_LOG=warn fyndyr` |
| Settings are ignored | Fyndyr says so when it opens. Fix the TOML error in `~/.config/fyndyr/settings.toml` (a copy is in `settings.toml.bad`), then restart. |

---

## Roadmap

Known gaps and planned work:

- [ ] Spring-loaded folders (a folder opens while you hover over it during a drag)
- [ ] Drag and drop **to and from other applications**
- [ ] Get Info "Original:" row for symlinks
- [ ] Opening non-SSH network devices (SMB and others)

---

## Development

Icon and column views build widgets only for rows around their visible areas,
in folders, Trash, and Search. Keyboard navigation reveals the selected row and
column pane. For repeatable
10,000-entry performance checks, use
[the temporary fixture and comparison guide](docs/large-folder-testing.md).

Fyndyr accepts multiple local paths, for example
`fyndyr -- "/path/My Projects" "/path/Résumé"`. Each distinct resolved folder
opens in its own window; a file opens its containing folder. Repeated folders
and several files from the same folder are combined within one invocation.
Missing/inaccessible paths are reported while valid requests still open.
The desktop entry advertises directory support; choosing a default file manager
remains a user action. With no paths, normal saved-location startup is preserved.
See [Linux desktop testing](docs/linux-desktop-testing.md) for GNOME, Plasma,
Wayland, VM, and live-USB checks.

Default schemas and models use separate in-memory databases. Only application
startup opens the user's persistent `fyndyr.db`; persistence tests explicitly
open a database inside a temporary directory. Do not rely on `XDG_DATA_HOME`
to isolate database tests on macOS.

```bash
# Format, lint and auto-fix
clear && cargo fmt && cargo clippy --fix --allow-dirty

# Unit and integration tests (no network needed)
cargo test

# SFTP conformance suite against a real SSH server (ignored by default)
# Start a throwaway server with scripts/sftp-test-server.sh and export what it prints
export FYNDYR_SFTP_TEST=user@host[:port]
# optional: FYNDYR_SFTP_KEY, FYNDYR_SFTP_KNOWN_HOSTS, FYNDYR_SFTP_PASSWORD
cargo test --test sftp_conformance_tests -- --ignored
```

### Architecture

Fyndyr uses iced's Elm-style architecture: `boot` → `update(Message)` → `view`.

| Path | Contents |
|---|---|
| `src/app/` | Model, messages, update loop, settings |
| `src/message_handlers/` | One module per area: navigation, entry, drop, favorite, host, network, search, trash, info, jobs and more |
| `src/file_systems/` | One `FileSystem` trait with **local** and **remote (SFTP)** implementations, sharing errors (`FsErrorKind`) |
| `src/hosts/` | SSH connect, known_hosts checking, sessions, drives, network devices |
| `src/services/` | File-operation planning and execution, background jobs, folder statistics, search, sorting, drag-and-drop rules, back/forward history |
| `src/ui/` | Views and widgets: sidebar, list/icon/column views, footer path bar, Get Info overlays, context menus, toasts, job panel, theme surfaces |

#### Drag-and-drop message flow

| Message | Effect |
|---|---|
| `FavoritePressed` | Start a possible sidebar drag (favorite reorder) |
| `EntryPressed` | Start a possible entry drag (files and folders) |
| `Event(CursorMoved)` | Promote *Pending* → *Active* past the 6 px threshold, then update the drag |
| `FavoriteDragMoved` / `ListDragMoved` | Track the drop zone: into a favorite or between favorites, and autoscroll near the list edges |
| `FavoriteReleased` | Reorder favorites, add new favorites, or drop into a favorite's folder |
| `EntryReleased` / `ListReleased` | Drop into a folder, or into the current folder |
| `PathSegmentReleased` / `TrashReleased` | Drop onto a path-bar step, or move to Trash |
| `AutoScroll` | Scroll a little each frame while near an edge |
| `Event(ButtonReleased)` | Cancel any drag that wasn't dropped |
| <kbd>Esc</kbd> | Cancel an active drag |

---

## Contributing

Issues and pull requests are welcome at **https://github.com/mach-studio/fyndyr**.

1. Fork the repository and create a branch.
2. Run `cargo fmt`, `cargo clippy` and `cargo test`. Keep new warnings at zero.
3. Describe the change. Include before-and-after screenshots for UI changes.

---

## License

Fyndyr is licensed under the **MIT License**. See [LICENSE](./LICENSE).

Bundled fonts keep their own licenses:

- *Inter* 4.1 by Rasmus Andersson and the Inter Project Authors, under the [SIL Open Font License 1.1](./assets/fonts/Inter-OFL.txt).
- *Symbols Nerd Font* from [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts), under the [MIT License](./assets/fonts/SymbolsNerdFont-LICENSE.txt); the icon sets it collects keep their own open licenses (OFL, MIT, Apache 2.0, CC BY and others; see the [Nerd Fonts glyph sources](https://github.com/ryanoasis/nerd-fonts/blob/master/src/glyphs/README.md)).

The package installs all three license texts to `/usr/share/licenses/fyndyr/`.

---

## Acknowledgements

- [iced](https://github.com/iced-rs/iced): the cross-platform GUI library
- [ripgrep](https://github.com/BurntSushi/ripgrep)'s libraries (`ignore`, `grep-searcher`, `grep-regex`): search
- [ssh2-rs](https://github.com/alexcrichton/ssh2-rs) / libssh2 and [rust-openssl](https://github.com/sfackler/rust-openssl): SFTP and host-key verification
- [mdns-sd](https://github.com/keepsimple1/mdns-sd): network discovery
- [sysinfo](https://github.com/GuillaumeGomez/sysinfo): drives and disk space
- [trash-rs](https://github.com/Byron/trash-rs): system Trash
- [rusqlite](https://github.com/rusqlite/rusqlite), [serde](https://serde.rs/), [toml](https://github.com/toml-rs/toml), [dirs](https://github.com/dirs-dev/dirs-rs), [open](https://github.com/Byron/open-rs), [chrono](https://github.com/chronotope/chrono), [image](https://github.com/image-rs/image), [tokio](https://tokio.rs/), [tracing](https://github.com/tokio-rs/tracing)
- [Inter](https://rsms.me/inter/): the interface font
- [Nerd Fonts](https://www.nerdfonts.com/): the Symbols Nerd Font icons
- Apple's Finder, for the inspiration
