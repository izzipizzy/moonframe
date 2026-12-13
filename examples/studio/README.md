# Moonframe Studio

Build a personal dashboard from existing Moonframe providers and named external
sources. [The original conversation](../../plans/studio.md) describes the longer-term idea.

## Run it

Use a current Moonframe checkout and Python 3.9 or newer with SQLite support.
From the repository root, with a standard Moonframe build on PATH, run

```sh
moonframe app link examples/studio --yes
moonframe --profile studio
```

For a smaller development build with the needed features, use
`cargo build --locked -p moonframe-app --no-default-features --features gpui,studio,git,acp --bin moonframe`
and substitute `target/debug/moonframe` for `moonframe` above. Run from a Git
checkout to see its worktrees, changed files and latest 100 commits across branches.

1. Open **Agent usage** for a sample CSV. Choose a model under the chart.
   The daily totals and table follow the selection. Clear it in the header.
2. Open **Sources** and choose **GitHub services** to fetch public status over
   HTTPS. Each registered source gets an automatic view with a table and,
   when applicable, a total and a breakdown.
3. Pin cards from different tabs to **My board**. Drag a card by its heading
   onto another card to reorder. Switch between sharing a row and full width.
   **Undo layout** restores the previous layout in this tab. Moonframe keeps
   the board in the profile's mod state.
4. **Copy Luau** copies the ordered card definitions and widths for use in
   another Studio board. Register the same source names in the receiving app.
   The clipboard contains definitions only. Check any literal filters before sharing.
5. **Ask an agent** opens Moonframe's existing Make it yours window. Select an
   installed ACP agent and try “Add a card to Agent usage showing the total
   cost of Codex requests.” The agent edits the app, which reloads on save.
   The feedback window handles undo for agent edits. A running board needs no LLM.

## Connect data

Edit `providers/data/sources.json` in a trusted app folder, then refresh.
Use a unique identifier for each source. The app reserves `repo` and `mine`.
The bundled `usage` view expects the example schema. Here are two more entries.

```json
{
  "sales": {
    "title": "Daily sales",
    "kind": "sqlite",
    "path": "~/reports/store.sqlite",
    "table": "daily_sales",
    "fields": {"day": "text", "revenue": "number"}
  },
  "builds": {
    "title": "Build history",
    "kind": "json",
    "path": "builds.json",
    "key": "runs",
    "fields": {"project": "text", "minutes": "number"}
  }
}
```

Paths resolve relative to the provider directory. CSV needs a header. JSON
and HTTPS accept a top-level array of objects or an array under a single
`key`. HTTPS uses a fixed GET URL without redirects. SQLite reads a named
table or view in read-only mode. Use a view for joins, ordering and large
aggregations. Only declared fields are published. Nulls are omitted.
Keep sources small (200 rows, eight fields, 512 characters per text cell,
1 MiB input for files other than SQLite and HTTP responses, 160 KB encoded
result per source). Oversized sources show an error to avoid partial totals.

The Python process runs as the local user. Treat its code and registry as
trusted configuration. Never store credentials or private data in this
example. Any mod in this profile can read published data. Only the
`studio` mod can request a source by name. There's no per-view security
boundary or sign-in flow. Review agent edits to providers and source
definitions before using sensitive data.

## Reuse in an app

Copy `providers/data` and `mods/studio` to the app, provide the `canvas`
color from `style.luau`, and place the mod's region in the shell. Adapt
the built-in tabs and Sources list to the host. Keep the Git provider for
the repository tab and the feedback mod and ACP provider for the agent
button. Any native provider publishing an array of records under a field
can supply a card via `provider.field`. A provider that needs an explicit
request, like `git.log`, also needs its message in `load`.

Add this to the usage board's cards in `mods/studio/main.luau` to implement
the prompt above.

```lua
{ id = "codex", title = "Codex spend", source = "usage",
  where = { model = "Codex" }, sum = "cost", prefix = "$" },
```

A card counts rows by default. Use `sum` for a numeric field, `distinct`
for unique values, `group` for a bar chart, or `columns` for a paged table.
The chart displays up to eight groups. Selection filters other cards from
that source. The two latest external tabs stay in the header. My board can
hold 12 cards from up to four external sources plus native providers.

Native data follows provider updates. The process reads each requested
external source once per batch on tab selection, startup or refresh. It
reuses successful reads for 60 seconds, with no timer. Refresh bypasses
the cache. If a read fails, the previous snapshot stays visible with a
warning unless the definition changed. External reads run sequentially.

## Inspect and test

```sh
python3 examples/studio/providers/data/data.py list
python3 examples/studio/providers/data/data.py query usage
python3 examples/studio/providers/data/data.py query status
uv run --no-project python -B -m unittest discover -s examples/studio/providers/data -v
just types examples/studio
moonframe --profile studio --check
```

The status query contacts GitHub. The automated data tests run offline.
The working prototype lives in this example. Cross-app discovery, a
Sheprd connection, writable actions and a dedicated agent tool protocol
are still design proposals.
