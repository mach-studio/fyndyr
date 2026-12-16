# Testing Linux desktop integration

Use temporary test folders and files for these checks.  Keep a record of the
Fyndyr commit, distribution, desktop version, graphics hardware/driver, session
(`echo "$XDG_SESSION_TYPE"`), display scaling, and any visible errors.

## Environments

For repeatable testing, use a dedicated Arch VM with GNOME and another with KDE
Plasma.  Install Fyndyr through its package in each VM, so dependencies, launcher,
icons, and directory association support are exercised together.  Snapshots make
it easy to repeat the checks with clean preferences and a clean Trash.

For testing on actual graphics hardware, use the official live images:

- [Fedora Workstation (GNOME)](https://fedoraproject.org/workstation/download/)
- [Fedora KDE Plasma](https://fedoraproject.org/kde/download/)

Use Fedora Media Writer, available from those download pages, to write the
selected image to a spare USB.  Boot it and choose its try/live mode.  A live USB is useful for
hardware checks; a VM or an installation on an external SSD is more convenient
for retaining build dependencies and repeated tests.  The Arch installation ISO
is not a GNOME or Plasma live desktop.  Fedora smoke tests supplement Arch tests;
an Arch package cannot be installed directly into Fedora.  Build Fyndyr in the
guest with that distribution's dependencies, or use an installed Arch test VM.
An Arch-built executable may need different shared-library versions on Fedora.

[GNOME Boxes](https://apps.gnome.org/Boxes/) can create VMs from ISO images and
keep snapshots.  Enable guest graphics acceleration if available.  VM results do
not fully reproduce the workstation's GPU, display scaling, or input hardware.

Suggested coverage:

| Environment | Main purpose |
| --- | --- |
| Existing Arch Wayland workstation | Normal workflow and real graphics hardware |
| Arch + GNOME Wayland | Launcher, folder associations, scaling, GNOME behavior |
| Arch + Plasma Wayland | Launcher, folder associations, scaling, Plasma behavior |
| GNOME and Plasma live USBs | Additional hardware/desktop smoke tests |
| An X11 desktop session, if available | Optional X11 compatibility coverage |

## Launcher and path handling

1. Install the package in the test Arch system.  For a local source checkout,
   `cargo build --locked --release` builds the binary; `makepkg` still needs a
   usable source URL or an appropriate local-source setup.
2. Run `desktop-file-validate assets/fyndyr.desktop` in the checkout.
3. Launch Fyndyr from the desktop's app menu.  Check its icon and window grouping.
4. From a terminal, run `fyndyr -- "/path/My Projects" "/path/Résumé"`.
   Each distinct existing folder should get a window.  Repeating the same folder
   or passing several files in one folder should open it once per invocation.
5. Pass an existing file: Fyndyr should show its containing folder.  Mix a missing
   path with a valid folder: the valid folder should open and the error should be
   reported in the first window and the log.
6. In the desktop's file manager, choose **Open With Fyndyr** for a test folder.
   Check the folder opened, including spaces and Unicode in its name.  Exact menu
   wording and visibility vary by desktop.  Selecting a default is a user choice;
   installing Fyndyr does not set it as the default file manager.
7. If installed, `gio launch /usr/share/applications/fyndyr.desktop "/path/My Projects"`
   can exercise desktop-entry argument expansion directly.

The desktop entry advertises local directories (`inode/directory`) and accepts
local paths through `%F`.  It does not advertise URI schemes or a D-Bus
`org.freedesktop.FileManager1` service.  “Show in Folder” integration in browsers
and other apps that require that service remains separate work.

## Workflow smoke tests

In each environment, check Back/Forward, all three views, Search, Copy/Paste,
rename, same-filesystem moves, Trash/Restore with destination conflicts, keyboard
shortcuts, resize/scaling, SSH connections, and quitting with an operation active.
Use fixture data: Empty Trash affects the displayed home Trash collection.
External drag-and-drop is still a separate feature; internal drag behavior does
not establish interoperability with other file managers.
