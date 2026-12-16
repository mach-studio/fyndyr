# Fyndyr release-readiness review

Reviewed November 15, 2026, updated the same day after Patch 100. Target: a bug-free daily file manager. Packaging for the AUR is on hold until that is true.

> **Status on December 16, 2026 (`dev` `bf48e17`):** this is a historical snapshot of `3131785`. Since then the README items under R9 were corrected (Back walks history, Left/Right expand folders in list view, plain Backspace never trashes, and Share is gone from the roadmap), so R9 is fixed. The maintainer line (R4) is now `Kenny West <mach.studio.dev at gmail dot com>`. Packaging for the AUR is under way. The line references and test counts below describe `3131785`.

## Verdict and scope

The high-priority safety findings from October 29 (R1–R3) are fixed in the current `dev` tree, and Trash, search, view virtualization, and the desktop entry have moved on as well. The two application bugs that were the gate on `dace807` are closed: `cargo fmt --check` is clean, and the X11 paging report was a screenshot taken before the window pixmap updated (run #14, below). What is still open is coverage, not a reproduced paging failure: no Wayland or Hyprland keyboard pass, R5 and R9 are only partly fixed, and R3 and R7 were not exercised live. "Ready for the AUR" still means those gaps are closed or explicitly accepted. The package identity work (R4) stays parked on purpose.

Reviewed commit: `31317858f2d2b195b5723efda9a50e28c8fe5466` (`origin/dev`, "Patch 100"), which is `6e41b87` plus that one commit. `6e41b87` is the previous copy of this review, merged from `dace807e2d53e21ecf276563b0bbd9ffacc10624` ("Cleaned up some documenting"). That parent contains `a75adab` ("Clippy fixes") and `b52fcc9` ("Page up and down", Patch 99). Patch 98 is not labeled. The only other commit that adds a test suite of the size the author described (16 tests, 864 → 880) is `5247b83` ("Wayland patches"): a Hyprland-only sidebar close button and Ctrl+Q from inside rename, search, and menus.

Since `dace807`, application source changed only in `src/hosts/erase.rs`, and only to put `EraseStep::Unmount` on the lines rustfmt wants. `Cargo.lock` bumps `bumpalo` 3.20.3 → 3.20.4 and `mio` 1.2.4 → 1.2.5. R1–R9 were re-read against this pin; their statuses and the line references below are unchanged. Patch 100 adds `tests/real_keyboard_paging_tests.rs` (5 tests) and does not change paging code.

Evidence on this pin, Rust 1.99.1 (`58cf8f9c3`, 2026-10-13). Automated and GUI are listed separately.

Automated:

- `cargo fmt --all -- --check` — exit 0. The `erase.rs` failure from `dace807` is fixed in Patch 100.
- `cargo clippy --all-targets --locked --all-features -- -D warnings` — exit 0.
- `cargo test --locked` — exit 0. 94 test binaries, 885 passed, 0 failed, 22 ignored. The 5 new tests in `tests/real_keyboard_paging_tests.rs` all passed (22.46 s).
- Ignored SFTP suite — last run, on `dace807`, 22 passed, 0 failed, 0.92 s, throwaway `sshd` at `127.0.0.1:2222`. Not repeated on `3131785`. Patch 100 does not change the SFTP tests or the SFTP sources.
- `cargo build --locked --release` — exit 0 (42 s, warm target directory).

GUI, run #14: X11 on TigerVNC with XFCE (`DISPLAY=:1`), throwaway `HOME` and `XDG_DATA_HOME`, release binary of `3131785`. The client area opened at 1425×891 (the run #12 geometry). The source default is 1440×900 (`DEFAULT_WINDOW_SIZE` in `src/services/persistence/layout.rs`). Captures were `xwd` of the window pixmap, with `import -window` on the settled frame, not a remote-desktop viewer grab. Headless GNOME Shell is not installed, and Hyprland is not installed, so paging was not tried on Wayland. No Arch system, clean chroot, or `makepkg` was used.

The October 29 review covered snapshot `bc7e1c58910566da81b8d5f50be6dc75891001ac` (working-tree fingerprint `821823701f96a5288269cbda0943707af8b4e5993af32ecf6a726631f7f05d3a`) plus patches 11–13. This update restates the findings against `3131785` and records run #14. No application source was changed for this update.

## Ranked findings

Priority is unchanged from October 29. Status is against `3131785`. The only source edit since `dace807` is the rustfmt of `EraseStep::Unmount`, so these statuses are the same ones re-checked on `dace807`, restated on the new pin.

| ID | Priority | Status | Finding |
|---|---|---|---|
| R1 | High | Fixed | Rename fallback can replace a competing destination |
| R2 | High | Fixed | Cross-device moves do not validate source identity before deletion |
| R3 | High | Fixed | Exit bypasses orderly shutdown of running file operations |
| R4 | High | Still open (on hold) | AUR maintainer contact and Arch release checks |
| R5 | Medium | Partly fixed | Trash as a managed collection |
| R6 | Medium | Fixed | Trash Search does not render results |
| R7 | Medium | Fixed | Icon and column views build widgets for all entries |
| R8 | Medium | Fixed | Desktop directory association and command-line contract |
| R9 | Medium | Partly fixed | README overstates guarantees and describes obsolete navigation |

### R1 — Fail safely when exclusive rename is unavailable

**Status:** Fixed.

**Source:** `src/file_systems/local.rs:35–101`. Tests: `tests/atomic_rename_tests.rs` (`test_the_fallback_refuses_to_move_a_folder_without_exclusive_rename` and the hard-link fallback cases).

`rename_no_replace` still falls back when exclusive rename is unsupported, but the fallback no longer uses a check followed by ordinary `fs::rename`. Files reserve the destination with a hard link and only then unlink the source. Directories, and filesystems that cannot hard-link, return `ErrorKind::Unsupported` instead of a replacing rename. The comment on `rename_without_exclusive` (`local.rs:55`) says the fallback is not atomic. A failed source unlink does not roll the new link back (`local.rs:90`), because something else may have replaced the destination.

### R2 — Do not delete a source that changed during a cross-device move

**Status:** Fixed.

**Source:** `src/services/file_ops/execute.rs:336–364`. Tests: `tests/cross_device_source_safety_tests.rs`, plus `SourceRetained` assertions in `tests/file_ops_execute_tests.rs`, `tests/durability_tests.rs`, and `tests/metadata_preservation_tests.rs`.

On `CrossDevice`, `move_step` copies, syncs that copy, and returns `FsErrorKind::SourceRetained`. It does not call `remove_tree` on the source path. The error text tells the user the destination was written and the source was kept because a path-based delete cannot exclude a concurrent replacement.

### R3 — Coordinate quitting with file jobs and mutations

**Status:** Fixed.

**Source:** `src/main.rs:103–119` (`exit_on_close_request: false`, `window::close_requests` → `Message::ExitProgram`); `src/app/update.rs` routes `ExitProgram` to `request_quit`; `src/message_handlers/shutdown.rs:11–57`. Tests: `tests/shutdown_tests.rs`.

Close, Ctrl+Q, and Ctrl+W share one shutdown path. With no jobs and no pending mutations, layout is saved and the process exits. Otherwise a confirm/wait state cancels jobs on request and exits only when `busy` is false. `allowed_while_quitting` drops new mutations. A blocking filesystem call still cannot be cancelled mid-syscall; the code does not claim otherwise. Quit-during-copy was not exercised in this GUI pass.

### R4 — Finish and verify the distributable Arch package

**Status:** Still open. Packaging is on hold. The current goal is application bugs, not the AUR.

**Source:** `PKGBUILD:1–13`.

`url` is now `https://github.com/mach-studio/fyndyr`, so the old `<github-user>` placeholder is gone. The maintainer line is still `Kenny West <EMAIL at example dot com>` with an explicit TODO. `.SRCINFO` regeneration, a clean chroot, `makepkg`, namcap, install/upgrade/remove, and `desktop-file-validate` were not run, and this update does not treat them as next.

### R5 — Treat Trash as a managed collection, not a normal folder

**Status:** Partly fixed.

**Source:** `src/ui/trash/context_menu.rs:33–80` (`restrict_file_actions`, `add_restore_action`); `src/ui/trash/view.rs:10–42`; README "Safety guarantees" (Trash paragraph). Tests around restore live with the trash suite (`tests/trash_search_tests.rs` covers search refresh after Empty Trash).

On Linux the Trash menu leads with Restore, and ordinary mutations (rename, duplicate, paste, re-trash, opening a file) are disabled. The view says home Trash only, and that per-item deletion is not available. This GUI pass, in a throwaway `XDG_DATA_HOME`: right-click Restore put `trash-b.txt` back at its original path and removed `trash-b.txt.trashinfo`. macOS Restore, other volumes, and permanent delete are still absent, and this pass did not round-trip an item with another desktop's trash tool.

### R6 — Finish Trash Search rendering

**Status:** Fixed.

**Source:** `src/ui/path/view.rs:30` (`folder_contents` renders search results in list, icon, and column when a search is active); `src/ui/trash/view.rs:42` wraps that with `with_search_dropdown`. Tests: `tests/trash_search_tests.rs` (scope cannot widen to the whole computer; Empty Trash refreshes an active query).

Trash no longer always draws the unfiltered listing. This GUI pass did not type a Trash query.

### R7 — Virtualize icon and column views

**Status:** Fixed for widget construction. The 1k/10k/100k profile in the acceptance notes was not run.

**Source:** `src/ui/path/icon/content.rs:92` and `src/ui/path/column/content.rs:67` and `:252` both build through `virtual_rows`, the same helper as the list view. `docs/large-folder-testing.md` and the Development section of the README describe that.

### R8 — Complete desktop directory integration

**Status:** Fixed for the October finding (MIME type and multiple paths). FileManager1 is still future work, as the original note allowed.

**Source:** `assets/fyndyr.desktop:7` and `:11` (`Exec=fyndyr -- %F`, `MimeType=inode/directory;`). `src/app/launch.rs:16–42` (`from_args`) resolves every argument and opens a file's parent; `spawn_additional_windows` (`launch.rs:47`) gives each further distinct folder its own window. `tests/packaging_tests.rs:12` asserts the MIME line; `src/app/launch.rs` unit tests cover the extra windows.

Not GUI-tested from a desktop "Open with" menu.

### R9 — Make the documentation match the shipped behavior

**Status:** Partly fixed.

**Source:** README "Safety guarantees" (about line 437) now describes no-replace rename, the hard-link fallback, source retention on cross-device move, Trash restrictions, and orderly quit. `src/ui/path/context_menu.rs` no longer has a Share action.

Still wrong or stale:

- README line 46 still says every rename is atomic. The hard-link fallback is explicitly not atomic (`src/file_systems/local.rs:55`).
- README line 107 and the shortcut table (lines 357–358) still say Back, and the left/right arrows, go to the parent. `go_back` walks history (`src/message_handlers/navigation.rs:17`). In list view, Left/Right expand and collapse the selected folder (`src/ui/events.rs`). Parent is Ctrl+Up / Alt+Up.
- The shortcut table says plain Backspace trashes on macOS. Plain Backspace trashes on neither platform; Ctrl/Cmd+Backspace does, and plain Delete trashes on Linux only (`src/ui/events.rs`, `trashes_on_plain_delete`).
- Roadmap line 523 still says Compress and Share are shown. Share is not in the context menu.

## Issues found in QA since October 29

These are the bugs exercised in later QA passes, and where they stand on `3131785`. GUI notes are from the X11 sessions (run #12 on the `b52fcc9` binary, run #14 on the `3131785` binary) unless marked automated.

| Issue | Status | Evidence |
|---|---|---|
| Ctrl+Down / Ctrl+O opened a folder with `xdg-open` (Thunar) because the entry had no metadata | Fixed earlier (`99f826c`, `with_details` before open). Re-checked: Ctrl+Down on a real folder opened it in place (`OpenMe`, `note.txt` listed). No Thunar. A dangling symlink toasted `No such file or directory` instead of launching a handler. |
| Show Hidden did not survive restart | Fixed earlier (`99f826c`, `save_keys_to`). Re-checked: Ctrl+Shift+. wrote `show_hidden_files = true` and kept the file's comments. After kill and relaunch, `.hidden-note.txt` was still listed. |
| Kind column clipped "Folder" to "Fold" | Fixed earlier (Kind minimum 90, end ellipsis). Re-checked: "Folder" is fully drawn. Icon view ellipsizes a long name (`This is a deliberately very long f…`). |
| Symlink preview warned "not a regular file" | Fixed earlier (previews skip symlinks). No such line in this session's log while symlink rows were on screen. |
| Name-divider drag in a narrow window used the saved width, so the column did not follow the pointer | Fixed in `767a8e3` (`start_fitted_resize`, `list_columns_sized_for`). Not re-dragged on `dace807`; that commit does not touch `src/ui/table/column_widths.rs`. |
| Context menu stayed open, Open still highlighted, after choosing Open | Fixed in `767a8e3` (`Message::ContextMenuAction` clears the menu, then runs the action). Re-checked below with Patch 99's dismiss paths. |
| Eight Clippy warnings in tests (lifetimes, `filter_map`, `Default` then assign, a redundant clone, two undocumented `unsafe` blocks) | Fixed in `767a8e3` without new `allow` attributes. The only `allow` in the tree is the pre-existing `#![allow(dead_code)]` in `tests/common/mod.rs`. |
| Clippy `-D warnings` failed on `b52fcc9` (`empty_line_after_doc_comments` in `src/file_systems/remote.rs`, `redundant_clone` in `src/ui/footer/view.rs` and `src/ui/navigation/title.rs`) | Fixed in `a75adab`. Clippy `-D warnings` exits 0 on `3131785`. |
| `cargo test` would not link until OpenSSL and SQLite development packages were present (`openssl-sys` could not find `openssl.pc`; the linker then reported `-lsqlite3`) | Host packages, not a source change. `PKGBUILD` already lists `openssl` and `sqlite`. After `libssl-dev` and `libsqlite3-dev` were installed, the suite linked. |
| Patch 98 (inferred): Hyprland has no frame buttons, so quit and a close control were missing | `5247b83` draws a sidebar close button only when `HYPRLAND_INSTANCE_SIGNATURE` is set, and Ctrl+Q quits from rename, search, menus, and alerts (not during a running First Aid). 16 tests in `tests/hyprland_close_button_tests.rs`. Not GUI-tested: Hyprland is not installed. The commit does touch `src/ui/sidebar/view.rs`. |
| Patch 99: right-click outside the selection acted on the old selection | Fixed in `b52fcc9` (`select_for_context_menu` in `src/message_handlers/context_menu.rs`). GUI: select `keep-a.txt`, right-click `trash-b.txt`, Move to Trash. Only `trash-b.txt` left; `keep-a.txt` stayed. Right-click inside a three-file selection trashed all three. The menu's Compress label named `trash-b.txt`. |
| Patch 99: Page Up/Down, Home, End | **Withdrawn** (run #14). The X11 list does page. See below. Patch 100 pins it with 5 tests in `tests/real_keyboard_paging_tests.rs`, all passing. |
| Patch 99: plain Delete should trash on Linux; plain Backspace should not; Ctrl+Backspace still should | GUI: Delete moved the selected file into the throwaway Trash. Backspace left the next file in place. Ctrl+Backspace trashed that file. In the search field, "ab" became "a" after Backspace; Delete did not remove the remaining character (caret at the end) and did not trash a file. |
| Patch 99: a lost Ctrl key stayed down and the next click toggled | GUI: Ctrl held, click on the desktop, Ctrl released, click a row. Only that row was highlighted. Code: `Window::Unfocused` clears `active_modifiers` (`src/ui/events.rs`). |
| Patch 99: Escape, a click on another row, and a toolbar click should dismiss the menu without acting, and the next toolbar click should work | GUI, column view: Escape left the files in place and the menu gone. A click on another row did not trash. The first click on the list-view button kept `view=columns`; the second click set `view=list`. |
| Column view: right-clicking a folder should select it and not open it | GUI: right-click on `to-folder` opened a menu labeled Compress "to-folder". The window title stayed Documents; the folder's child was not shown. |
| View-mode buttons seemed dead in two earlier QA runs | Not a product bug. The buttons are a 28 px row; the "View" caption sits underneath and does not switch views. Clicking the icon, list, and column glyphs (about y=100, not the caption) switched `ui_state.view` through `icons`, `columns`, and `list`, and the window redrew. |

### Withdrawn on this pin

**Page Up, Page Down, Home, and End. Withdrawn.** Run #12 reported that those keys did not page a 70-file list (recorded tops item-01, about item-43, item-43, item-14, item-43). Run #14 repeated the same sequence on the `3131785` release binary, at the same 1425×891 X11 window, and waited for the pixmap.

An `xwd` taken immediately after Page Down was pixel-identical to the pre-key frame (still item-01). The `xwd` two seconds later showed item-29 clipped under the column header. A probe placed the pixmap update between about 0.2 s and 0.8 s after the key. After a 1.1 s wait, a second shot one second later matched the first for every key. `import -window` agreed with those settled frames. The lag was in the window pixmap, measured on `DISPLAY=:1`, not in a remote-desktop viewer.

Settled list tops, counting a clipped row the way `the_review_sequence_pages_the_list_at_the_default_window_size` does: item-29, item-42, item-14, item-42, item-01. The first full rows on the clipped frames are item-30 and item-43. That is the sequence Patch 100 asserts for a 1440×900 window, and it is run #12's recording shifted one key earlier. Icon view also paged (item-01, Page Down to item-31, End to item-41, Home to item-01). Column view paged (item-01, Page Down to item-25, End to item-47, Home to item-01). Three wheel-down clicks moved the list from item-01 to item-29; the following Page Down went on to item-42, the same bottom frame as a second Page Down.

`xdotool key Page_Down` on this display is still keysym `Next` (`0xff56`), and the pinned winit keymap still leaves `Prior` and `Next` commented out. The window paged anyway. No paging source changed in Patch 100; the new tests inject `Named::PageDown` and the real keys.

**`cargo fmt --check` on `src/hosts/erase.rs`. Fixed in Patch 100.** The `EraseStep::Unmount` fields are on their own lines. `cargo fmt --all -- --check` exits 0 on `3131785`.

No new application bug came out of run #14.

### Still open, and not re-tested live

- R4, packaging, on hold.
- R5, partly fixed: macOS Restore, other volumes, and per-item delete are still absent. The one Linux home-Trash restore was an earlier X11 pass, not run #14.
- R9, partly fixed: the README navigation, shortcut, and roadmap lines listed above are still stale. Paging itself now matches the tests; the README still does not describe Page Up/Down.
- R3 was not exercised as a quit during a copy. R7's 1k/10k/100k profile was not run.
- Paging was not tried on Wayland. GNOME Shell is not installed here, and Hyprland is not installed, so the Patch 98 close button is still untested on a real Hyprland session.

## Delivery plan

Safety patches 14–16, as scoped on October 29, match R1–R3 and are in the tree. Do not reopen them unless a new race shows up. The two items that were next on `dace807` are done: X11 paging matches Patch 100's list expectations in list, icon, and column views, and `cargo fmt --check` is clean. Packaging (the old step 5, R4) stays on hold until the remaining application gaps are closed. "Ready for the AUR" means bug-free, not a green package build.

What is next, in order:

1. Repeat the paging sequence on Wayland once a headless GNOME or Hyprland session exists. Neither is installed on the machine that ran #14, so that pass has not happened. Hyprland's sidebar close button (`5247b83`) is in the same gap.
2. Correct R9: the README still describes Back, the arrow keys, and Backspace as they are not implemented, and still lists Share as a shown action.
3. Finish R5 (other volumes, per-item delete, macOS Restore) when that work is in scope, and give R3 and R7 a live pass (quit during a copy; the large-folder profile).
4. Only then return to R4: real maintainer contact, `.SRCINFO`, clean chroot, namcap, install/remove.

Keep hunting application bugs the same way: throwaway home, and a capture that waits until the X pixmap has updated. A shot in the first fraction of a second after Page Down still shows the previous frame.

## Hands-on Arch release checklist

Run destructive and fault-injection checks only on disposable test data. Keep an external expected manifest of file contents and metadata so a successful message cannot conceal lost data.

"This run" is the November 15 QA. Automated numbers are `3131785`. GUI behavior before run #14 is the `b52fcc9` binary; paging is run #14 on the `3131785` binary. It is not an Arch pass.

| Area | Scenarios | Pass condition | This run |
|---|---|---|---|
| Basic transfers | Copy, move, duplicate; files, trees, empty folders, symlinks, broken symlinks | Correct contents and intended metadata; no existing destination replaced | Partial. Right-click Duplicate and Ctrl+V paste of one file in a throwaway home. No cross-checks of trees or metadata. |
| Device boundaries | Local disk to a second filesystem; same-device rename | Safe fallback; source retained on failed copy/preservation | Not run on a second filesystem. Covered by `tests/cross_device_source_safety_tests.rs` (automated, source retained). |
| Concurrent changes | New destination; changed/replaced source; new source child | Competing data survives; incomplete move explained | Not run live. Rename-onto-existing toasted and left both files (earlier X11 pass). |
| Capacity and permissions | Full destination, quota, read-only mount, unreadable nested directory | No silent success; originals survive failed move; partial output accounted for | Not run. |
| Cancellation | During preparation, copying, recursive deletion, compression, remote download | Stops at documented boundary; cleanup completes; completed items retained | Not run. |
| Shutdown | Close/Quit during jobs and worker mutations | Orderly wait/cancel behavior; no silent abandoned operation | Not run live. Code and `tests/shutdown_tests.rs` cover the idle and busy paths. |
| Recovery | Failure removing source after completed copy; failed cleanup | Both locations and leftovers reported accurately | Not run live. |
| Metadata | Modes, ACLs, xattrs, timestamps; filesystems lacking support | Documented policy; strict move does not delete source on preservation failure | Not run live. |
| Trash | Restore, collisions, deletion, other desktop interoperability, home-bin scope | Metadata stays paired; recovery works; unseen bins untouched | Partial. Home-bin Restore of one file returned it and deleted its `.trashinfo`. No other-desktop round trip. Per-item delete still absent. |
| Remote hosts | Host key mismatch, failed authentication, disconnect/reconnect, timeout | No unsafe trust or overwrite; UI responsive; errors actionable | SFTP conformance suite only (22 passed, loopback `sshd`). No GUI host. |
| Navigation | History after local/remote/host/network/trash changes; all views | Correct destination and filesystem; arrows reflect available history | Partial. Back/Forward and Ctrl+Down into a real folder (earlier X11 pass). Run #14: Page Up/Down, Home, and End page list, icon, and column on X11 once the pixmap has updated. Not tried on Wayland. |
| Async completion | Navigate away and back while work completes | No stale selection/listing updates in unrelated locations | Not run. |
| Search | Name/contents, scopes, cancel/restart, Trash, view switching | Results and selection agree; stale generations ignored | Partial. Search-field Backspace edited text and did not trash. No Trash query, no contents search. |
| Large folders | 1k/10k/100k entries; image-heavy directories | Recorded latency/memory; responsive interaction; bounded previews | Not profiled. A 70-file folder scrolled with the wheel. |
| Desktop | Wayland and X11 on available test desktops; scaling, keyboard-only use | Controls reachable; focus visible; directory association works | X11/XFCE/TigerVNC only. GNOME Shell is not installed, so no Wayland paging pass. Hyprland is not installed. No scaling pass, no "Open with" check. |
| Packaging | Anonymous fetch, clean chroot, install/upgrade/remove, fresh user | Reproducible package procedure; no undeclared dependency or user-data removal | Not run. On hold. |

The X11 paging report and the rustfmt failure are closed. What is left before calling the application bug-free is the coverage above: a Wayland or Hyprland keyboard pass, the stale README (R9), the rest of Trash (R5), and a live pass of quit-during-copy (R3) and the large-folder profile (R7). Do not treat the checklist as an AUR gate until that is done. R4 stays on hold. Performance numbers should not be advertised before they are measured.

## Reference documentation checked

- iced window settings: https://docs.iced.rs/iced/window/struct.Settings.html — close requests exit automatically unless configured otherwise; consult the pinned revision when implementing. `exit_on_close_request: false` is set in `src/main.rs`.
- libssh2 rename contract: https://libssh2.org/libssh2_sftp_rename_ex.html — the remote code explicitly omits OVERWRITE; no remote-overwrite finding was established by this review.
- Arch AUR submission guidance: https://wiki.archlinux.org/title/AUR_submission_guidelines
- Arch package checks: https://wiki.archlinux.org/title/Creating_packages
- Clean-chroot build tool: https://man.archlinux.org/man/makechrootpkg.1.en
- Desktop Entry specification: https://specifications.freedesktop.org/desktop-entry/latest-single/
- Freedesktop trash spec (now cited from the README): https://specifications.freedesktop.org/trash/latest/

These references guide implementation and release verification. They do not establish that the application or package has passed the Arch checks. This update did not run those checks.
