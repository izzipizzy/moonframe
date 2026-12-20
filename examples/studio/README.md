# Moonframe Studio

Build a personal dashboard from existing Moonframe providers and named external
sources. [The original conversation](../../plans/studio.md) describes the longer-term idea.

## Run it

Use a current Moonframe checkout and Python 3.9 or newer with SQLite support.
Studio requires the opt-in `moondata` Cargo feature. It enables filtered
subscriptions and the Luau transform API. The separate `studio` feature
controls Developer Mode. From the repository root, run `just app studio`
or build the starter explicitly.

```sh
cargo build --locked -p moonframe-app --features moondata --bin moonframe
target/debug/moonframe app link examples/studio --yes
target/debug/moonframe --profile studio
```

For a smaller development build with the needed features, use
`cargo build --locked -p moonframe-app --no-default-features --features gpui,studio,moondata,git,acp --bin moonframe`.
Run from a Git checkout to see its worktrees, changed files and latest 100
commits across branches.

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
   The feedback window handles undo for agent edits. Deterministic boards run without a model.

## Connect data

Open **Sources → Add source** to install a connector for this profile.
[The connector guide](CONNECTORS.md) covers manual setup, on-device drafting,
read permissions, browser sessions, MCP, Luau transforms, agent acquisition,
model review and separately confirmed actions. Apps can publish snapshots
through [Moondata](../../runtimes/moondata/README.md) for discovery here.
Try **Sources → Camera listings** to inspect the optional review workflow.

For app-wide definitions, edit `providers/data/sources.json` in a trusted app
folder, then refresh.
Use a unique identifier for each source. The app reserves `repo` and `mine`.
The bundled `usage` and `comparison` views expect the example schemas.
Here are two more entries.

```json
{
  "sales": {
    "title": "Daily sales",
    "kind": "sqlite",
    "path": "~/reports/store.sqlite",
    "table": "daily_sales",
    "identity": ["day"],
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
aggregations. Only declared fields are published. Fields support `text`,
`number` and `boolean` (true, false, 1 or 0). Nulls are omitted.
Declare large numeric identifiers as text to retain all digits.
Keep sources small (200 rows, eight fields, 512 characters per text cell,
1 MiB input for files other than SQLite and HTTP responses, 160 KB encoded
result per source). Oversized sources show an error to avoid partial totals.

The Python process runs as the local user. Treat its code and registry as
trusted configuration. Never store credentials or private data in this
example. Any mod in this profile can read published data. Only the
`studio` mod can request a source by name. The profile has no per-view security
boundary. Browser sessions use a dedicated sign-in profile. Review agent edits to providers and source
definitions before using sensitive data.

## Combine sources and inspect a row

Open **Compare plans** to compare recorded costs in `usage.csv` to the
fictional per-request prices in `rates.json`. The first **Trace** button
shows how 83 requests at $0.09 cost $7.47, saving $0.73 against the recorded
$8.20. The board uses two local steps. The first joins usage and rates on
model. The second subtracts the quote from recorded cost. Neither needs a
network connection or an agent.

Define a derived dataset in `providers/data/sources.json`. For example, this
entry uses the existing sample datasets and gives you an automatic view
under **Sources**.

```json
{
  "estimate": {
    "kind": "derived",
    "title": "Quoted cost per model and day",
    "from": "usage",
    "join": {"source": "rates", "on": {"model": "model"}},
    "identity": ["day", "model"],
    "select": {
      "day": "usage.day",
      "model": "usage.model",
      "quoted": {"multiply": ["usage.requests", "rates.rate"]}
    }
  }
}
```

- `from` and an optional `join.source` name registered datasets, including
  other derived datasets. Chain steps to combine more inputs. Native Luau
  topics like `git.log` can share the board but are outside this registry.
- `on` maps left column names to right column names. Composite keys match
  on all fields. Types must agree. A null key never matches. Right-hand
  keys must be unique to prevent accidental double counting.
- `join.how` defaults to `required`, which rejects unmatched rows. Choose
  `inner` to discard unmatched rows or `left` to keep them with missing
  right-hand values. Left-hand order is preserved.
- `select` determines output names and types. Copy a field or use `add`,
  `subtract`, `multiply` or `divide` on two numeric fields. Missing values
  propagate. Sums with missing inputs show a warning. Division by zero,
  ambiguous matches or duplicate identities keep the last good output
  with an error. Numbers use floating point. Use integer minor units for
  exact amounts within the safe integer range.

The provider validates references and rejects dependency cycles before
fetching anything. Only inputs reachable from requested cards are scheduled.
Opening a derived dataset can contact its HTTPS inputs. Each input retains
its own freshness policy. A refresh checks all reachable inputs. The
provider waits for the required reads before replacing a derived result.

SQLite stores each result, its input revisions and row positions together.
A changed input revision reruns the affected step over its bounded dataset.
If the output values and order are identical, the downstream revision stays
unchanged. Inactive views catch up when opened. Changes to a source definition
invalidate its transitive dependents. **Sources** shows the last computation
and flags changed inputs. **Trace** follows the selected row through up to
16 records in the latest consistent snapshot, including projected input
fields, source checks and formulas. Tracing never refreshes remote inputs.
An outdated selection requires a new trace. There is no historical archive.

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

## Local storage and sync

Native data follows provider updates. Studio stores projected external records,
their display order, HTTP validators, cursor and counters in SQLite. The file
is `$XDG_STATE_HOME/moonframe/studio/<scope>/sources.sqlite`, defaulting to
`~/.local/state` for the state root. The scope hashes the resolved registry
path and Moonframe profile name. For CLI queries use the same profile name
in `MOONFRAME_PROFILE` (default `studio`). Profiles sharing that name,
registry and state root share storage. The database is unencrypted. Removing
or changing a definition purges its previous data on the next successful
catalog read. To erase all saved state, stop the provider and delete its
scoped directory, including its installed connectors. Use separate state roots for different accounts.

Opening a board publishes saved results first. Up to four workers independently
refresh sources due for a check. Cards and overlapping tab requests share one
in-flight read per source in the provider. Running reads can finish after a tab
change. Each window requests its own board and receives a tagged snapshot,
including its own row trace. Refresh checks only the requesting board's inputs.
Git history stays enabled once requested because the Git provider is shared.
The process protocol has no window-close signal. Studio retains the last 32
window selections in memory until the provider stops. Nothing polls for data.
`ttl` is the maximum reuse time in seconds (0 to 86400, default 60), evaluated
on demand. Manual refresh bypasses freshness and ordinary failure backoff.
HTTP Retry-After still applies for up to 24 hours. Failed reads retain the last good snapshot
with a warning. On the Sources screen, refresh rereads just the registry.

Sources shows the last successful check, last content change and revision,
plus cumulative HTTP attempts and application response bytes read since the
definition was registered. This excludes headers, transport overhead and
HTTP error bodies. A 304 counts as a request with zero body bytes. The
counters describe the work committed by this provider, not a billing meter.

- **Snapshots.** Set `identity` to one or more unique, non-null fields.
  Duplicate or missing identities reject the whole update. Without an
  identity, normalized content plus occurrence number distinguishes exact
  duplicates. Edits then look like a deletion and insertion. Updates write
  only changed rows. Order changes count as a new revision. Only connect
  complete results, since missing records in a snapshot mean deletion.
- **Conditional HTTPS.** A saved ETag or Last-Modified date lets the server
  confirm an unchanged snapshot. Without either validator the whole response
  must be downloaded again.
- **Cursor HTTPS.** For a service implementing the following single-page
  contract, add an entry like this one. Other protocols need an adapter.

```json
{
  "prices": {
    "kind": "https",
    "title": "Prices",
    "url": "https://example.org/prices",
    "key": "items",
    "fields": {"id": "text", "price": "number"},
    "identity": ["id"],
    "ttl": 300,
    "delta": {"param": "since", "next": "cursor", "deleted": "removed"}
  }
}
```

The first GET returns a complete snapshot such as
`{"items":[{"id":"A","price":9}],"cursor":"v1"}`. The next GET includes
`?since=v1`. Its response might be
`{"items":[{"id":"B","price":4}],"removed":[{"id":"A"}],"cursor":"v2"}`.
Each item replaces a whole record. Unmentioned records remain. Deletions
must be explicit, even if the array is empty. The next cursor is an opaque,
nonempty string. A 410 triggers one full reload. Validation and size limits
apply to the merged dataset before rows and the next cursor commit together.
Chained pages are unsupported. For bearer authentication see the connector guide.

## Inspect and test

```sh
python3 examples/studio/providers/data/benchmark.py
python3 examples/studio/providers/data/data.py list
python3 examples/studio/providers/data/data.py query usage
python3 examples/studio/providers/data/data.py query comparison
python3 examples/studio/providers/data/data.py trace comparison 1
python3 examples/studio/providers/data/data.py query status
uv run --no-project python -B -m unittest discover -s examples/studio/providers/data -v
just types examples/studio
target/debug/moonframe --profile studio --check
```

The status query contacts GitHub. The automated tests run offline and use
the `openssl` command to issue a temporary certificate for loopback HTTPS.
To include the JavaScript and sandbox integration tests, set `STUDIO_CHROME`
and `MOONFRAME_TRANSFORM` to absolute executable paths as described in
[the connector guide](CONNECTORS.md). The suite uses local services and
temporary browser profiles. The sample [Marketplace manifest](marketplace/cameras.json)
needs a configured session. No live account is required to run the tests.
