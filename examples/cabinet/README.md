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
  (`File`, `View`, `Go`, `Window`), back/forward history (`⌘[`/`⌘]`),
  enclosing folder (`⌘↑`), live folder filter, toggleable Preview/Inspector
  pane (`⇧⌘P`), clickable breadcrumb path bar, and status bar.

## How browsing works

`app.fs.directories[path].entries` is a read-only native virtual list. Use
`#entries` and `entries[i]` inside a row builder; don't copy the collection into
a Luau table. The provider keeps the active columns plus up to 12 recent
folders (100,000 inactive entries total). Back/forward can reuse the old
listing while a worker checks the disk. A cold listing waits for enumeration
and sorting; the UI shows a loading state rather than an incomplete result.

Sorting, filtering, and toggling hidden files reuse the scanned entries.
Selection stays local unless the inspector, Quick Look, Columns or Gallery
needs a preview. Previews and directory scans skip superseded requests;
transfers run on a separate FIFO worker. The status bar shows pending file
operations. The filter searches filenames in the current folder, not subfolders.

## Performance checks

[Cabinet vs macOS Finder](https://moonframe.dev/benchmarks/finder/) compares
click-to-highlight latency in a macOS VM. See the [timing probe and method](../../scripts/finderbench/)
and [recorded measurements](../../website/site/benchmarks/finder/) for the raw samples.

Run `just finderbench` for a release benchmark using a temporary folder of
100, 1,000, 10,000 and 100,000 files. It reports scan + sort, cached snapshot,
filter, preview and Luau selection/update times. The latter includes the real
Cabinet modules but not GPU composition, mouse dispatch or display latency.
Use `cargo test -p moonframe-fs` for the regular provider and UI regressions.
