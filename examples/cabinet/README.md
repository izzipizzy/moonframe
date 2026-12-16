# Cabinet

Cabinet is a local file browser inspired by macOS Finder. It runs on
[Moonframe](../..) and the native `moonframe-fs` provider ([design plan](../../plans/cabinet.md)).

## Running

```bash
just app cabinet
# or after linking:
moonframe --profile cabinet
```

## Features

- **Native `fs` provider (`crates/moonframe-fs`):** off-main-thread directory
  listing, natural filename ordering, filtering across the full directory,
  hidden-files toggle, live OS directory watching, bounded file previews, and
  opening files with the OS default app (`⌘O` or `⌘↓`). Return renames.
- **Four view modes:** Icons (`⌘1`) with thumbnails and icon-size slider,
  List (`⌘2`) with sortable columns, Miller Columns (`⌘3`) with live ancestor
  drill-down and inline preview, and Gallery (`⌘4`) with large preview stage
  and filmstrip.
- **Quick Look (Space or `⌘Y`):** modal preview overlay for images, text/code, and
  folders with keyboard stepping (`↑`/`↓`, `Esc` to close) and Open / Copy
  Path actions.
- **Sidebar & Chrome:** hidden title bar with traffic lights, macOS menus
  (`File`, `View`, `Go`, `Tools`, `Window`), back/forward history (`⌘[`/`⌘]`),
  enclosing folder (`⌘↑`), live folder filter, toggleable Preview/Inspector
  pane (`⇧⌘P`), clickable breadcrumb path bar, and status bar.

- **Shelf:** extend a selection with Shift+↑/↓, stage it with ⇧⌘E, then browse
  to another folder and choose Copy Here or Move Here. ⇧⌘S toggles the shelf.
- **Icons:** pinch or use the slider to resize tiles. Returning from an image
  folder can put a stack of up to three thumbnails on its icon. Move across
  the cover to scrub. Cabinet doesn't scan unseen folders for artwork.

## Moving files and getting back

- On macOS with GPUI, ⌘C puts the selected files on the system clipboard.
  Paste in Finder or use ⌘V in Cabinet to copy files from another app.
  ⌥⌘C copies full paths as text, one per line. Copying text clears the
  file selection on the clipboard. The Shelf stays private to Cabinet.
- ⌥⌘V moves the files on the clipboard into the current folder. Once a move
  is queued, Cabinet won't reuse that clipboard for another paste. Copy
  the files again to retry a failed move. Hosts without system file
  clipboard support keep ⌘C, ⌘V and ⌥⌘V local to Cabinet.
- Drag a file or selection from any view onto a folder or sidebar location.
  On macOS a drop within Cabinet moves on the same volume and copies across
  volumes. Hold Option to copy. Dropping files from another app onto a
  folder or the browser background copies them. Dragging out to another
  app offers a copy. Only existing files and folders are supported.
- ⌥⌘A clears the selection. Use ⇧⌘A for Applications and ⇧⌘U for system
  Utilities on macOS.
- ⌘Z undoes a rename or a same-volume move, including a batch. ⇧⌘Z redoes it.
  The worker remembers up to 32 batches for this session. Creating a folder,
  copying, duplicating, trashing or moving across volumes resets that history.
  A changed item, missing folder or occupied name can prevent a restore.
- Copies are assembled in a private directory on the destination volume.
  Name conflicts keep both entries. A race for the final name fails safely
  on macOS and Linux. macOS copies use the system metadata APIs for regular
  files and directories. Cross-volume moves check the source tree before
  cleanup. A cleanup error leaves the destination in place. Check both
  locations before retrying.
- On macOS 15 and later Cabinet uses the system trash utility. Earlier
  versions use the home Trash folder. Cabinet cannot undo Trash.
- Back and Forward restore focus when the same entry still occupies the
  saved position. In Icons, vertical arrows keep the preferred column across
  a short last row. Quick Look retains multi-selection. Rapid arrow presses
  coalesce expensive preview reads after 80 ms of quiet. Selection stays
  immediate.

## Tools

**Ask Cabinet** uses an installed ACP agent. Nothing starts until you send a
prompt. Folder path (also the working directory), listing, selection and live
MCP access are separate choices. Check the sharing controls before sending.
The agent is an external program with your OS permissions, not a sandbox.
Cabinet does not grant it filesystem writes or auto-approve permission requests.

The read-only MCP server offers `cabinet_folders`, `cabinet_list`,
`cabinet_summary`, `cabinet_select` (a query, not a UI action) and
`cabinet_compare`. Filter, page or aggregate metadata without sending every
entry to the model. The app shares only the active folder, excluding hidden
entries; comparing two different roots is not currently possible. Leaving the
folder or closing the assistant revokes live access, not previously sent data.

The other tools use Python 3. **Search Folder**, **Storage Map** and **Recent
Changes** share an opt-in local SQLite index. Index a root explicitly and
rescan to see changes; this is not a filesystem journal or a backup. **Media
Preview** uses available tools such as ffprobe, ffmpeg and sips for metadata,
waveforms and frames, not playback. **Developer** uses Git for repository
status, worktrees and diffs and can inspect dependency sizes.

## How browsing works

`app.fs.directories[path].entries` is a read-only native virtual list. Use
`#entries` and `entries[i]` inside a row builder; don't copy the collection into
a Luau table. The provider keeps the active columns plus up to 12 recent
folders (100,000 inactive entries total). Back/forward can reuse the old
listing while a worker checks the disk. Cold discovery still enumerates names
first. Large folders can show provisional rows while metadata is filled in.

Sorting, filtering, and toggling hidden files reuse the scanned entries.
Selection stays local unless a preview or active tool needs it. Previews and directory scans skip superseded requests;
transfers run on a separate FIFO worker. The status bar shows pending file
operations. The filter searches filenames in the current folder, not subfolders.

## Performance checks

`just thumbbench compare` measures one worker versus a bounded Rust worker
pool. `just thumbbench live` draws both competing for the same CPU;
`just thumbbench replay` plays recorded timings. These terminal grids measure
cache readiness, **not** displayed pixels. See [methodology](../../scripts/thumbbench/README.md).
The app requests bounded ranges by listing revision. Workers downsample images
and write private PNG cache files; Moonframe still loads them via `ui.image`.
A decoded texture cache and GPU upload budget remain future work.

[Cabinet vs macOS Finder](https://moonframe.dev/benchmarks/finder/) compares
click-to-highlight latency in a macOS VM. See the [timing probe and method](../../scripts/finderbench/)
and [recorded measurements](../../website/site/benchmarks/finder/) for the raw samples.

Run `just finderbench` for a release benchmark using a temporary folder of
100, 1,000, 10,000 and 100,000 files. It reports scan + sort, cached snapshot,
filter, preview and Luau selection/update times. The latter includes the real
Cabinet modules but not GPU composition, mouse dispatch or display latency.
Use `cargo test -p moonframe-fs` for the regular provider and UI regressions.
