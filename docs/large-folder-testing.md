# Large-folder performance checks

Icon and column rows are virtualized in Favorites, Trash, and Search.
Only the rows around the viewport have widgets; the rest keep their exact space
in the scroll range.  Entry metadata and filtering still cover the full folder.
Directory listing time therefore still scales with the number of entries.  Each
directory column and the Search Results column has an independent vertical
viewport.  A horizontally scrollable strip keeps later columns and previews
accessible.

## Make a repeatable fixture

From the checkout, run:

```sh
python3 scripts/large-folder-fixture.py --count 10000
```

The script prints the temporary folder path and keeps it available until you
press Enter or stop the script.  It creates 10,000 immediate entries: folders,
small generated PNGs, text files, and other files.  Some are hidden; the printed
count includes hidden items.  It touches no personal folders or database.  Keep
the terminal running while comparing builds against the same fixture.
`--verify-only` creates and checks a fixture, then removes it without waiting.

Build both revisions in release mode, keeping separate binaries outside the
checkout's target directory.  Use the same machine, settings, window dimensions,
scale, icon size, and fixture for both.  Record the commit hash.  Run each several
times; record the first run separately from subsequent warm runs.

On Arch, GNU time can report peak process memory for a complete session:

```sh
/usr/bin/time -v /path/to/fyndyr-before -- "/temporary/path/items"
/usr/bin/time -v /path/to/fyndyr-after -- "/temporary/path/items"
```

Compare **Maximum resident set size** after performing the same actions and
closing the window.  Elapsed process time includes how long you leave the window
open; it is not a folder-opening measurement.  Separately record time until the
grid is usable, scrolling smoothness, and delays on keyboard navigation or size
changes.  These are manual observations, not automated frame-time benchmarks.
The fixture's small PNGs make widget costs easier to compare; also try a separate
disposable folder containing representative photographs for thumbnail memory.

## Behavior checks

- Scroll from top to bottom and drag the scrollbar between distant positions.
  Rows must stay populated, with no missing final row or jump in total height.
- Try every icon size, narrow/wide windows, and your usual display scales.
- Navigate beyond the viewport with arrow keys.  The selected tile should stay
  visible; Shift+arrows should select across offscreen rows.  Toggle hidden and
  read-only visibility and check keyboard selection follows those filters.
- Select an item, scroll away and back, and check its selection remains.
- Rename, scroll the field out of the built range and back, and finish/cancel it.
  The typed name should remain attached to the same file.
- Drag fixture files across rows and scroll at the grid's top/bottom edges.
  Confirm the destination and selected payload before releasing.
- Search, scroll the matches, clear the search, and switch between list/icon
  views.  Folder and result grids must not share their row offsets with lists.
- Repeat the view/search checks in Trash using disposable trashed fixture items.

Folder image/text preload limits and the search preview budget remain capped at
200 each as before.  Scroll reports, selection reveal, and resizing schedule no
extra thumbnail reads.  This design does not promise that every offscreen file
will have a thumbnail or that decoded image memory is bounded by a byte budget.
No FPS, latency, or RAM improvement is claimed until measured on the target
machine.  Headless regression tests check row bounds and interaction state, not
GPU rendering behavior.

## Dense column-view fixture

To open several full directory columns, use:

```sh
python3 scripts/large-folder-fixture.py --count 10000 --columns 3
```

Open the printed folder in Column view, then open **Item 00020**, and its own
**Item 00020**.  Each of the three columns has 10,000 immediate entries.  Keep the
fixture terminal open throughout both release-build comparisons.

Repeat the memory and responsiveness measurements above for Column view:

- Scroll each column independently, including distant scrollbar jumps and the
  last row.  Scroll one column while a different column has the selection.
- Use Up/Down beyond the viewport, Shift to extend a filtered range, Right to
  enter a folder, and Left to return to its parent.  The active pane should be
  horizontally visible and the selected row vertically visible.
- Try narrow and wide column widths.  Names stay on one line so virtualization
  has a fixed row height; hover a name to read the complete path.
- Rename, scroll the row away and back, then finish or cancel.  The typed text
  must stay with the same entry.  Resize the window while a row is selected.
- Check file previews follow single-file keyboard selection; multi-selection
  and directories have no file preview.  Pan horizontally to inspect previews.
- Drag fixture files while scrolling a column at its vertical edges.  Drops on
  a row use that item; blank-space drops use that particular directory column.
  Search has no blank-space destination, and Trash mutation guards still apply.
- Switch from a deep directory column to list or icon view.  The folder title,
  entries, and Paste/New File destination should all remain that deep folder.
- Search in Column view and repeat scrolling, filtered selection, preview,
  clearing, and switching between list/icon/column views.  Old viewport reports
  must not change a newly opened column or a new query.

Directory contents still live in the model; this bounds widgets per column,
not total filesystem metadata.  Scroll and resize reports schedule no extra
thumbnail reads.  File previews remain on demand when selection changes.  GPU
behavior, actual focus, drag/drop rendering, frame times, and memory need the
manual checks on the target desktops.
