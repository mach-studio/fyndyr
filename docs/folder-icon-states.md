# Empty and full folder icons

The icon grid now uses the same FolderKind SVG icons as the toolbar and info
headings, instead of its old font folder glyph.  Folder names and OS special
paths keep their existing image mapping.  Link badges remain visible.

Successful directory listings provide the active folder's title state.  For
folders shown in the icon grid, a background worker checks only the built
viewport range, in batches of at most 32.  Scrolling, searching, zooming and
resizing schedule newly visible folders.  Open info overlays also request their
folder's state.  Filesystem reads never happen while constructing the widgets.

Local checks stop at the first directory entry.  SFTP checks use an open
directory handle and stop at the first entry other than .  or .., rather than
fetching a complete child listing.  No recursion or thumbnail decoding is done.
Hidden and read-only children still count as contents.  Symlink entries in the
grid are not probed.  A missing, unreadable, or unsupported directory retains
its unknown/normal full image; it is not falsely displayed as empty.  Failed
checks are retried on a refresh, not on every repaint.

Results are scoped to the filesystem, folder/column listing generations and
search generation.  Navigation and refresh cancel obsolete batches between
checks and reject their late results.  Completion schedules another small batch
if the current viewport still needs checks.  Cache growth is bounded and checks
stop on shutdown.  External changes become visible after Refresh, consistent
with the existing directory-listing behavior.

List and column rows retain their compact font symbols.  Their toolbar and info
icons continue to use the SVGs and successful listing state.

## Verification

Run:

    cargo fmt --all
    cargo test --locked
    cargo clippy --locked

Eight regression tests cover real empty/hidden-only folders, missing/file
errors, directory symlinks, background cache updates, refresh invalidation,
late results, viewport-bounded candidates in a 10,000-folder model, and failed
probe retry suppression.  They use temporary folders and in-memory models.

In Icon view, create empty Documents, Downloads, Music and a plain folder.
They should show empty variants after the background check.  Add one hidden
file inside a folder and Refresh: its image must become full even when hidden
files are not displayed.  Remove it and Refresh: the image must become empty.
Scroll to new folders, switch hosts while checks are pending, and repeat over
SFTP.  Opening an empty folder should also show its empty toolbar image.
