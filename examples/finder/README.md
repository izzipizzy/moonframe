# Finder

A macOS Finder-style local file explorer built on [Moonframe](../..) and the
native `moonframe-fs` provider ([plans/finder.md](../../plans/finder.md)).

## Running

```bash
just app finder
# or after linking:
moonframe --profile finder
```

## Features

- **Native `fs` provider (`crates/moonframe-fs`):** off-main-thread directory
  listing, multi-directory watching for Miller columns, sorting, hidden-files
  toggle, live FSEvents/OS directory watching with zero idle redraws, bounded
  file previews, and opening files with the OS default app.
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
