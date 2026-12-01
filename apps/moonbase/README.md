<p align="center">
  <img src="assets/icon.png" width="140" alt="Moonbase icon">
</p>

<h1 align="center">Moonbase</h1>

<p align="center">
  A local-first personal knowledge base and second brain, built on <a href="https://github.com/moonframehq/moonframe">Moonframe</a>.<br>
  Your notes, your sources, and an LLM-maintained wiki — as plain Markdown files Obsidian can open.
</p>

<p align="center">
  <a href="https://github.com/moonframehq/moonbase/releases"><b>Download</b></a> ·
  <a href="#gallery">Gallery</a> ·
  <a href="#views">Views</a> ·
  <a href="#vault-format">Vault format</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="docs/releasing.md">Releasing</a>
</p>

Moonbase keeps everything as ordinary UTF-8 Markdown files in a vault on disk.
A derived SQLite + FTS5 index powers instant search, backlinks, unlinked
mentions, and live views; the index never edits your files and can be thrown
away and rebuilt at any time.

It is a native desktop app in Rust and Luau, drawn on the GPU with no browser
inside, and it reshapes itself live while running: edit a file in `app/` (or
use **Make it yours**) and the window updates in place.

## Gallery

<p align="center">
  <img src="docs/screenshots/library.png" alt="The Moonbase Library window: vault sections and tags on the left, the note list beside it, Spaced repetition open in the in-place block editor, and Backlinks and Unlinked mentions on the right" width="900">
  <br>
  <sub><b>Library layout.</b> Sections and tags on the left, a virtualized note list, in-place block editing over plain Markdown, and live backlinks and unlinked mentions on the right.</sub>
</p>

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/journal.png" alt="The Journal layout: daily notes rendered as an outline on the left with tasks and wikilinks, and the append-and-review Inbox on the right with Keep, Note, Task, Done, and Let sink actions">
      <br>
      <sub><b>Journal &amp; Inbox.</b> Daily notes as an outline beside an append-and-review inbox (<code>⌥⌘2</code>).</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/workspace.png" alt="The Workspace layout: collapsible vault file tree on the left, tabbed Markdown editor in the middle, search bar across the top, and the Wiki card showing log.md, dangling links, and orphan pages on the right">
      <br>
      <sub><b>Workspace &amp; Wiki.</b> File tree, tabs, full-vault search, and wiki health (<code>log.md</code>, dangling links, orphan pages) (<code>⌥⌘3</code>).</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/chat.png" alt="Moonbase with the Agent Chat panel open on the right beside the Workspace layout">
      <br>
      <sub><b>Agent Chat.</b> Opens beside any layout (<code>⌘J</code>) to answer from your notes or maintain the wiki via ACP.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/dark.png" alt="The Moonbase Library layout in dark mode">
      <br>
      <sub><b>Light and dark.</b> Follows the system appearance with warm paper in light mode and charcoal in dark mode.</sub>
    </td>
  </tr>
</table>

## Views

Switch layouts from **View** at any time — all three operate live over the same
vault:

- **Library (`⌥⌘1`)** — sections (`Inbox`, `Today`, `All notes`, `Notes`,
  `Journal`, `Wiki`, `Sources`), tags, search, virtualized note list, in-place
  block editor, and a Links / Outline context card.
- **Journal (`⌥⌘2`)** — today's daily note and recent days rendered as an
  outline alongside an append-and-review **Inbox** (`Keep`, `Note`, `Task`,
  `Done`, `Let sink`).
- **Workspace (`⌥⌘3`)** — vault file tree, tabbed editor, search bar, and a
  **Wiki** card showing `log.md`, dangling links, and orphan pages.
- **Agent Chat (`⌘J`)** — opens beside any layout to ask questions about your
  notes or have a coding agent (via ACP) maintain the wiki while asking before
  making edits.

## Vault format

Moonbase reads and writes Obsidian-compatible Markdown (`[[wikilinks]]`,
`![[embeds]]`, `#nested/tags`, YAML frontmatter, `^block` anchors, tasks,
callouts) with journaled atomic writes, three-way merge, and conflict copies.
See [docs/vault.md](docs/vault.md) for the full format contract and
[docs/plan.md](docs/plan.md) for the architecture and roadmap.

## Build from source

Requires Rust (see `rust-toolchain.toml`) and [just](https://github.com/casey/just).

```sh
just run          # open Moonbase; edits to app/ reload live
just check        # load every mod, component and provider headlessly
just types        # type-check app/ with luau-lsp in strict mode
just screenshots  # retake the README screenshots against the demo vault
just package      # build a local macOS .app and .dmg in target/dist
just ci           # format, file-size, sorted-list, clippy, tests, check, types
```

Releases are published for macOS (universal DMG), Linux (`x86_64` and `aarch64`
tarballs), and Windows (`x86_64` zip) with `just release`; see
[docs/releasing.md](docs/releasing.md).

## How it is built

| Part | What it does |
| --- | --- |
| [Moonframe](https://github.com/moonframehq/moonframe) | Native GPU window, Luau shell, components, themes, ACP agent chat, and the `notes` vault engine (`crates/moonframe-notes`) |
| `src/main.rs` | Binary entry point embedding `app/` for releases and hot-reloading `app/` from disk during development |
| `app/` | Shell, styles, layouts (`library`, `journal`, `workspace`, `chat`), custom components (`note-page`, `journal-day`, `outline-blocks`), and provider manifests |

Contributors and agents: read [AGENTS.md](AGENTS.md).

## License

MIT; see [LICENSE](LICENSE).
