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
  opening files with the OS default app (`⌘↓`; Return renames).
- **Four view modes:** Icons (`⌘1`) with thumbnails and icon-size slider,
  List (`⌘2`) with sortable columns, Miller Columns (`⌘3`) with live ancestor
  drill-down and inline preview, and Gallery (`⌘4`) with large preview stage
  and filmstrip.
- **Quick Look (`⌘Y`):** modal preview overlay for images, text/code, and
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
