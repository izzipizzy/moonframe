<p align="center">
  <img src="assets/icon.png" width="140" alt="Moonbase icon">
</p>

<h1 align="center">Moonbase</h1>

<p align="center">
  A local-first personal knowledge base and second brain, built on <a href="https://github.com/moonframehq/moonframe">Moonframe</a>.<br>
  Your notes, your sources, and an LLM-maintained wiki — as plain Markdown files Obsidian can open.
</p>

Moonbase keeps everything as ordinary UTF-8 Markdown files in a vault on disk.
A derived SQLite + FTS5 index powers instant search, backlinks, unlinked
mentions, and live views; the index never edits your files and can be thrown
away and rebuilt at any time.

It is a native desktop app in Rust and Luau, drawn on the GPU with no browser
inside, and it reshapes itself live while running: edit a file in `app/` (or
use **Make it yours**) and the window updates in place.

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
just run      # open Moonbase; edits to app/ reload live
just check    # load every mod, component and provider headlessly
just types    # type-check app/ with luau-lsp in strict mode
just ci       # format, file-size, sorted-list, clippy, tests, check, types
just bundle   # build target/bundle/Moonbase.app on macOS
```

## How it is built

| Part | What it does |
| --- | --- |
| [Moonframe](https://github.com/moonframehq/moonframe) | Native GPU window, Luau shell, components, themes, ACP agent chat, and the `notes` vault engine (`crates/moonframe-notes`) |
| `src/main.rs` | Binary entry point embedding `app/` for releases and hot-reloading `app/` from disk during development |
| `app/` | Shell, styles, layouts (`library`, `journal`, `workspace`, `chat`), custom components (`note-page`, `journal-day`, `outline-blocks`), and provider manifests |

Contributors and agents: read [AGENTS.md](AGENTS.md).

## License

MIT; see [LICENSE](LICENSE).
