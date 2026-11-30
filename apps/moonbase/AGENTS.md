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
  `just ci`. The one exemption is `types/moonframe.d.luau`.
- Split modules by responsibility; the line limit is a ceiling, not a reason
  for arbitrary cuts.
- Keep lists whose order carries no meaning sorted between
  `// keep-sorted start` and `// keep-sorted end` markers (`#` in TOML,
  Python and shell). `just check-sorted` enforces them and `just sort` fixes
  them.

## Building And Checking

- `just run` launches Moonbase from this checkout with live reload of `app/`.
- `just check` loads every mod, component, and provider headlessly.
- `just types` type-checks `app/` in strict mode against `types/moonframe.d.luau`.
- `just ci` runs formatting, file-size, sorted-list, clippy, tests, headless
  check, and Luau type-checking.
- The `notes` vault engine currently lives in `moonframe`'s `crates/moonframe-notes`
  and is enabled via the `notes` feature on the `moonframe` dependency.
