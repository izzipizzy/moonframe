# AGENTS.md

## Commits And Pull Requests

- Never add AI attribution, assistant-session links, or tool vanity lines to
  commit messages or PR descriptions. This includes `Co-Authored-By` trailers
  naming an AI model, `Claude-Session:` or similar session URLs, and
  "Generated with ..." footers.
- Include screenshots in any PR that changes something visible: the real
  window, showing the changed area, before and after when it helps. Add light
  and dark variants when colors or theming change. If no desktop was available
  to capture them, say so in the PR instead of leaving the section out.

## Code Layout

- **File size limit: 1,000 lines.** No Rust, Python, shell, Swift, or Luau
  file may exceed it, tests included; `just check-file-size` enforces it in
  `just ci`. The one exemption is `../../types/moonframe.d.luau`.
- Workspace layout:
  - `crates/moonbase`: library + JSON CLI (`moonbase-cli`) + self-contained
    embeddable Moonframe entry (`embed/`, mounted by host apps as
    `ui.mount "moonbase:app"`).
  - `crates/moonbase-app`: standalone desktop binary (`moonbase`), which also
    dispatches vault CLI subcommands before opening a window.
- Keep lists whose order carries no meaning sorted between
  `// keep-sorted start` and `// keep-sorted end` markers (`#` in TOML,
  Python and shell). `just check-sorted` enforces them and `just sort` fixes
  them.

## Building And Checking

- `just run` launches Moonbase from this checkout with live reload of
  `crates/moonbase-app/app/`.
- `just cli --vault DIR <cmd>` runs the GPUI-free vault CLI.
- `just check` loads every mod, component, and provider headlessly.
- `just types` type-checks both `crates/moonbase-app/app/` and
  `crates/moonbase/embed/` in strict mode against `../../types/moonframe.d.luau`.
- `just ci` runs formatting, file-size, sorted-list, clippy (workspace +
  headless `moonbase`), tests (workspace + headless `moonbase`), headless
  app check, and Luau type-checking.
- `just release-check` audits shell scripts and GitHub workflows with
  `actionlint` and `zizmor`.
