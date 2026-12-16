# Fyndyr Use-Case Checklist

Tick each item after you have checked it by hand. "Ctrl" means ⌘ Cmd on macOS unless noted.
Platforms: **[L]** Linux, **[M]** macOS. No tag means both.

---

## 1. Browse and views
- [ ] As a user, when I launch Fyndyr, it opens in my `home_dir` and shows its contents in list view.
- [ ] Given a folder, when I click the toolbar View buttons, I can switch between **List**, **Icon** and **Column** view, and the same folder stays shown.
- [ ] In list view, I see the **Name**, **Date Modified**, **Size** and **Kind** columns.
- [ ] In list view, when I click a column header, the list sorts by it. Clicking it again reverses the order.
- [ ] When I sort by Date or Size for the first time, the newest or largest items come first. Name and Kind start A→Z.
- [ ] In list view, I can drag a column header's edge to resize it.
- [ ] In list view, when I click a folder's disclosure arrow, it expands in place. When I refresh, the expanded folders stay open.
- [ ] In icon view, PNG and JPEG files show image thumbnails, with a soft drop shadow unless the image has transparency.
- [ ] In icon view, every plain-text file shows a text page with the start of the file and its extension, whatever its name. This includes files without a text extension whose content is plain text.
- [ ] In icon view, each row is filled evenly from the items that are shown, and only the last row can be short. This still holds when hidden files are hidden.
- [ ] In icon view, when I resize the window or the sidebar, the number of columns changes and the tiles stretch evenly across the row.
- [ ] In column view, each folder level opens in a new Miller column.
- [ ] In column view, when I select an image or a text file, a preview column shows the image or the start of the text in a scrollable text box. Any file whose content is plain text gets the text box.
- [ ] In column view, right-clicking a column's empty space opens the menu for that column's folder, without changing the columns shown. Search results have no empty-space menu.
- [ ] In column view, I can drag a column's edge to resize it.
- [ ] Given a folder with 20,000+ items, scrolling stays smooth and the folder loads in the background without freezing the UI.
- [ ] Folders, documents, images, audio, video, archives, PDFs, spreadsheets, source code, config files and apps each show their own icon type.
- [ ] Home, Desktop, Documents, Downloads, Movies, Music, Pictures, Public and Library show their special folder icons.
- [ ] When I press Ctrl+Shift+`.`, hidden **and read-only** files appear. Pressing it again hides them.
- [ ] A symlink shows an alias badge. A link to a folder looks like a folder but has no expand arrow, so the view never loops.
- [ ] The status bar shows the item count and the free space on the current disk.
- [ ] The window title shows the name of the folder, host or place I'm in.

## 2. Navigation
- [ ] When I double-click a folder, it opens.
- [ ] When I double-click a local file, it opens in its default app (`xdg-open` on [L], `open` on [M]).
- [ ] When I double-click a remote file, it downloads to the local cache first and then opens.
- [ ] When I click Back, or press Alt+← or Ctrl+[, I go to the previous place in my history. When there's nowhere to go, Back is dimmed.
- [ ] Ctrl+↑ or Alt+↑ opens the enclosing folder.
- [ ] After going Back, Forward (or Alt+→ or Ctrl+]) returns me to the folder I left. When there's nowhere to go, Forward is dimmed.
- [ ] The footer path bar shows each step of the path. When I click a step, I jump to that folder.
- [ ] When I click a favorite, a drive, Network or Trash in the sidebar, that location opens.
- [ ] Given a `home_dir` setting that isn't a folder, at startup Fyndyr falls back to my real home or to `/` and tells me why.

## 3. Sidebar and favorites
- [ ] On first run, Favorites shows Home, Documents, Downloads, Movies, Music and Pictures.
- [ ] Locations shows my local computer, Network and Trash.
- [ ] When I drag a local folder or file into the Favorites list, a single blue line with a ring marks where it will land, and the neighboring rows slide apart to open a gap. When I drop it, it's added there.
- [ ] When I drag a favorite up or down, the gap follows the pointer, and dropping reorders the list.
- [ ] When I hover over the middle of a favorite, the line goes away, and dropping moves (or with the modifier, copies) the items into that folder.
- [ ] Right-clicking a favorite and choosing **Rename** changes only the sidebar label, not the folder on disk.
- [ ] Right-clicking a favorite and choosing **Remove from Sidebar** removes it. Choosing **Get Info** shows its panel.
- [ ] After I connect to an SSH host, it appears under **Remote Hosts**. Right-clicking it offers Remove From Sidebar and Get Info.
- [ ] I can drag the sidebar's edge to resize it.
- [ ] Sidebar items are Regular weight and become Semibold only when selected.

## 4. Selection
- [ ] Clicking an item selects only that item.
- [ ] Shift+click selects a range. Ctrl+click adds or removes one item.
- [ ] ↑/↓ moves the selection. Shift+↑/↓ extends it. Ctrl+↑/↓ toggles items.
- [ ] Ctrl+A selects everything in the current folder.
- [ ] Esc clears the selection.
- [ ] Selected rows use Fyndyr Blue with white text in every theme, and the text stays Regular weight, so names don't shift.

## 5. File operations
- [ ] Ctrl+Shift+N, or right-clicking empty space and choosing **New Folder**, creates "Untitled folder". If that name is taken, I get "Untitled folder 2", and so on.
- [ ] Ctrl+Alt+N, or **New File**, creates "Untitled file", with the same free-name rule.
- [ ] Choosing **Rename** from the context menu, or pressing Enter or F2 with one item selected, lets me edit the name in place. Enter or a click elsewhere commits, and Esc cancels.
- [ ] A rename to an empty name, a name containing `/`, or a name over 255 bytes is rejected with a toast.
- [ ] A rename to a name that already exists is refused, and nothing is overwritten.
- [ ] Ctrl+C then Ctrl+V in another folder copies the items there. If a name clashes, the copy gets a "… copy" name.
- [ ] Ctrl+D duplicates an item as "name copy". Duplicating again gives "name copy 2", not "copy copy".
- [ ] [L] Pressing Delete moves the selection to the system Trash.
- [ ] [M] Pressing ⌘+Delete or ⌘+Backspace moves the selection to the Trash. Plain Delete does not.
- [ ] [L] Backspace does **not** trash anything.
- [ ] A long copy, move, paste or duplicate shows progress in the job panel, has a Cancel button, and shows a summary toast when it ends.
- [ ] When I cancel a job, it's reported as cancelled, not as an error.
- [ ] Errors show up as dismissible toasts, never as blocking modals.
- [ ] Right-clicking empty space and choosing **Sort By** lets me sort by Name, Date Modified, Size or Kind.

## 6. Drag and drop
### Local
- [ ] When I drag one item or a whole selection, the drag image shows a count badge when there's more than one item.
- [ ] A click or double-click that moves the pointer less than 6 px does not start a drag.
- [ ] Dropping onto a folder in list, icon or column view **moves** the items into it.
- [ ] [L] Holding **Ctrl** while dropping copies instead. [M] Holding **Option** copies.
- [ ] Dropping onto empty space in the current folder (from an expanded subfolder, for example) moves the items to the current folder.
- [ ] Dropping onto a path-bar step moves the items into that ancestor folder.
- [ ] Dropping onto Trash in the sidebar trashes the items.
- [ ] In list view, dragging near the top or bottom edge autoscrolls the list.
- [ ] Dropping a folder into itself or one of its own subfolders is refused.
- [ ] Dropping items into the folder they're already in leaves them where they are.
- [ ] Dropping onto a name clash creates a "… copy" name and overwrites nothing.
- [ ] Pressing Esc during a drag cancels it. Releasing the mouse away from any target also cancels it.
- [ ] Moving files across file systems copies them, keeps the source, and reports **Move incomplete**.
- [ ] Dropping items across file systems copies them instead of moving them.
### Sidebar
- [ ] Drags to add and to reorder favorites both open the Finder-style gap (see section 3).
### Remote
- [ ] On a remote host, dragging items onto a folder moves them on that host.
- [ ] Dropping with the copy modifier on a remote host copies the items there.

## 7. Search
- [ ] When I click **Search** and type, filename matches appear as I type. Clicking **Contents** on the search line searches inside files instead.
- [ ] A Filenames search finds a case-insensitive match on any part of a name.
- [ ] A Contents search finds case-insensitive text inside files and skips binary files.
- [ ] I can set the scope to the **current folder and everything below it**, or to the **whole computer** (`/`).
- [ ] A whole-computer search skips `/proc`, `/sys`, `/dev` and network mounts. A content search skips files over 64 MiB.
- [ ] Results stream in as they're found and stop at 5,000, with the count shown when the limit is reached.
- [ ] On a remote host, a filename search searches the remote host. Content search is local only.
- [ ] Enter searches right away. Esc closes search.

## 8. Get Info
- [ ] Get Info on a file shows its kind, size, created and modified dates, and a preview (an image, or text in a scrollable text box).
- [ ] Get Info on a folder shows **More Info** (total size, file and folder counts, newest and oldest items), which counts in the background and updates live.
- [ ] **Sharing & Permissions** shows read and write access for the owner, group and everyone.
- [ ] Get Info works for favorites, hosts, Network and Trash, and each has its own panel.
- [ ] I can collapse and expand each section. Esc closes the panel.
- [ ] Get Info works on remote files and folders.

## 9. Hosts and drives
- [ ] Opening the local computer lists every mounted drive, with an SSD, HDD, NVMe, USB or removable icon.
- [ ] Each drive shows a capacity bar (used and available), its file system, mount point and capacity details.
- [ ] Double-clicking a drive opens it.
- [ ] A remote host lists its drives using `df` over SSH. If a host doesn't report usage, it shows "Capacity information unavailable".

## 10. Network discovery
- [ ] When I click **Network**, devices from the ARP table (`/proc/net/arp` on [L], `arp -a` on [M]) appear first, and then mDNS/DNS-SD results (about 24 service types plus any others announced) are added.
- [ ] Each device shows its host name, IPv4 address, port and full service name.
- [ ] I can sort the device table by clicking a header and resize columns by dragging their edges.
- [ ] SSH hosts on port 22 are highlighted. Clicking one starts a connection.
- [ ] [L] The ARP phase works without `net-tools`, since Fyndyr reads `/proc/net/arp` directly.

## 11. Remote SFTP and SSH auth
- [ ] On first connecting to a host, its SHA256 fingerprint is shown. Choosing **Trust and Connect** adds it to `~/.ssh/known_hosts`.
- [ ] When a host's key has changed or is `@revoked`, the connection is refused, with instructions for fixing it (`ssh-keygen -R`).
- [ ] `known_hosts` entries that are hashed, use `[host]:port`, wildcards or negation are all honored.
- [ ] No credential is sent before the host key is verified.
- [ ] Given a key loaded in ssh-agent, opening a host shows a short "Connecting…" toast and opens it **without the login dialog**.
- [ ] Given `~/.ssh/id_ed25519` or `~/.ssh/id_rsa` with no passphrase, the host opens without the login dialog.
- [ ] After I trust a new host key, Fyndyr retries with keys before it asks for a password.
- [ ] When the keys are rejected, the login dialog opens with the username it tried and a helper line saying the keys weren't accepted.
- [ ] The login dialog shows an icon and "Enter your name and password for the server “host”", with Name and Password fields and right-aligned labels.
- [ ] **Connect** is disabled while Name is empty. Enter submits when Connect is enabled. If Name is already filled, focus lands on Password.
- [ ] A wrong password shows the error banner, and I can retry.
- [ ] The username field defaults to the last one that worked this session, or else to my local username.
- [ ] Passwords are never saved to disk.
- [ ] A dead host times out after 10 s when connecting or 30 s per request, and the app doesn't hang.
- [ ] On a remote host, I can list, open, create files and folders, rename, copy and paste, duplicate, drag to move, search filenames and use Get Info.
- [ ] I can copy on a remote host and paste into a local folder, or copy locally and paste on a remote host.
- [ ] Opening a remote file again replaces the cached copy only after the new download has fully arrived.
- [ ] Deleting on a remote host asks for confirmation and then deletes permanently.

## 12. Trash
- [ ] Clicking Trash in the sidebar lets me browse the system Trash (freedesktop on [L], Finder Trash on [M]).
- [ ] Right-clicking Trash and choosing **Empty Trash** empties it.
- [ ] The Trash icon in the sidebar shows whether it's empty or full.
- [ ] Trashing a symlink moves only the link, never what it points to.

## 13. Themes, fonts and settings
- [ ] Setting `theme_name` to any of the 24 themes and restarting applies that theme. An unknown name falls back to FyndyrDark.
- [ ] Selection and accent colors stay Fyndyr Blue with white text, and folders stay macOS blue, in every theme.
- [ ] By default, the UI uses the bundled **Inter** font, even when Inter isn't installed on the system.
- [ ] Setting `font_family_name` to an installed font (Comic Sans MS, for example) and restarting changes **all** text, including the icon view, column view, inputs, footer and selected sidebar items.
- [ ] If the chosen font has no Semibold, Semibold text uses its closest weight (Bold, for example).
- [ ] If `font_family_name` isn't installed, Fyndyr falls back to Inter and logs a warning.
- [ ] `scale_factor` (1.25, for example) zooms the whole UI.
- [ ] On first run, Fyndyr writes `settings.toml` with the defaults.
- [ ] Missing settings keys use their defaults, and so does a single value that can't be used. A file that can't be parsed is left as it is and copied to `settings.toml.bad`; Fyndyr uses the defaults and says so when it opens.
- [ ] `show_hidden_files` and `show_readonly_files` control the starting visibility.
- [ ] `RUST_LOG=warn fyndyr` reduces the log output.

## 14. Keyboard shortcuts
- [ ] Ctrl+A, Ctrl+C, Ctrl+V, Ctrl+D, Ctrl+N (new window), Ctrl+Shift+N (new folder) and Ctrl+Alt+N (new file) all work as described above. On [M], test them with ⌘.
- [ ] Ctrl+Shift+`.` shows and hides hidden and read-only files.
- [ ] Ctrl+W quits.
- [ ] Ctrl+Backspace and Ctrl+Delete trash (⌘ on [M]), and so does plain Delete on [L]. Plain Backspace never trashes. On remote hosts, deleting asks first.
- [ ] Alt+←/→ and Ctrl+[/] go Back and Forward. ↑/↓ and Shift+↑/↓ select. In list view, →/← expand and collapse the selected folder.
- [ ] Enter commits a rename, or searches now in the search field.
- [ ] Esc cancels a drag, rename or dialog, closes a menu, Get Info or search, and clears the selection.
- [ ] Right-click menus open for files, folders, empty space, favorites, hosts, Network and Trash.

## 15. Safety
- [ ] Paste, drop and duplicate never overwrite an existing file.
- [ ] A rename can't replace a file that appeared at the last moment (`renameat2 NOREPLACE` on [L], `renamex_np EXCL` on [M], with a link-and-unlink fallback).
- [ ] Symlinks are never followed when listing, counting, copying, moving, trashing or deleting.
- [ ] A folder can't be moved or copied into itself.
- [ ] Remote deletes need confirmation.
- [ ] Host keys are verified before any credential is sent.

## 16. Packaging and install
- [ ] `makepkg -si` builds `fyndyr-git` from a clean clone. This needs `Cargo.lock` committed and `LICENSE` in the repo root.
- [ ] The package installs `/usr/bin/fyndyr`, the `.desktop` entry, the hicolor app icon, and the license files (MIT, Inter OFL and Symbols Nerd Font MIT).
- [ ] Fyndyr starts from the app menu with the correct dock or taskbar icon on Wayland (Hyprland).
- [ ] Fyndyr starts and renders correctly on X11.
- [ ] `WGPU_BACKEND=gl fyndyr` works when Vulkan isn't available.
- [ ] `namcap PKGBUILD` and `namcap fyndyr-git-*.pkg.tar.zst` are clean.
- [ ] [M] `cargo build --release` builds and runs.
- [ ] `cargo test` passes. The SFTP conformance suite passes against a test server (`FYNDYR_SFTP_TEST=…`).

---

## Future / roadmap (not implemented yet; don't tick)
- [ ] Spring-loaded folders that open while I hover over them during a drag.
- [ ] Drag and drop to and from other applications.
- [ ] Get Info "Original:" row for symlinks.
- [ ] A Share context-menu action. (Compress is implemented.)
- [ ] Opening SMB and other non-SSH network devices.
- [ ] A passphrase prompt for encrypted keys when ssh-agent isn't running.
- [ ] Auto-trying `~/.ssh/id_ecdsa` and custom key paths. Today these only work through ssh-agent.
- [ ] A "Remember password" option backed by the system keyring.
- [ ] Uploading edits to an opened remote file back to the host.
- [ ] Content search on remote hosts.
