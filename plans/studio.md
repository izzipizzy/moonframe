# Moonframe Studio

## Original prompt

> brainstorm about a way to have moonframe UI + outside data as sources. the idea is building dashboard or apps easily like muse dashboard within moonframe apps. wdyt?

## Original response

I think this could be **one of Moonframe's killer features.** Especially combined with Sheprd.

Imagine every Moonframe app letting you describe a new screen in natural language, backed by live data, rendered natively, and permanently available in that app.

Like Muse's [personalized dashboards](https://apps.apple.com/us/app/muse-from-meta/id6760173601), but as a framework capability available to every developer.

### The experience

Inside Sheprd, you ask:

> Build me a dashboard showing my open PRs, failing CI, agent spending this week, and which agents need my attention.

A few seconds later, you have a new native tab.

```text
  My command center             ⟳  ⚙

  OPEN PRs    FAILING CI    AGENTS
     24           3          12
     ↑ 4          ↓ 2        3 waiting

  Agent spending                 7d ▾
  $184.30
  ▁▂▃▅▃▂▄▆▇▅▃▄▇█▆▅▇

  Needs attention
  ● moonframe    CI failing       Fix
  ● sheprd       Review ready    Open
  ● moltis       Waiting        Reply
```

Then you say:

> Break down spending by model and add a button to fix all failing CI.

The dashboard evolves into an app.

### The architecture

Moonframe already has a surprising amount of this.

- **Providers** for external data, including native, WASM and process providers.
- **Luau** for sandboxed, hot-reloadable UI.
- **Components** including charts, metrics, sparklines, tables and dashboard cards.
- **Reactive data** through provider topics.
- **ACP** for talking to coding agents.

What's missing is a universal way to discover, connect and compose data.

I'd introduce three concepts.

#### 1. Sources

Every app can expose a catalog of available data sources. Users can connect additional ones.

| Source | Examples |
|---|---|
| App-native | Agents, terminals, worktrees |
| Integrations | GitHub, Linear, Stripe |
| Databases | SQLite, Postgres, DuckDB |
| Files | CSV, JSON, Parquet |
| Network | REST, GraphQL, WebSocket |
| Other apps | Moonmail, Moonbase, Sonora |
| MCP | Connected tools and resources |

Each source declares its schema, available queries, actions, permissions and refresh behavior.

An agent can discover what's available without reading the application's Rust implementation.

#### 2. Queries

A small, declarative API over providers. Something along these lines in Luau.

```lua
local spending = data.query {
    source = "sheprd.usage",
    select = { "date", "cost", "model" },
    since = "7d",
    group_by = "model",
}

local prs = data.query {
    source = "github.pulls",
    where = { author = "me", state = "open" },
}
```

Moonframe handles caching, subscriptions, deduplication, loading states, errors and refreshes.

Multiple widgets sharing a query should cost one request. Hidden dashboards should do no unnecessary work.

#### 3. Views

Actual Moonframe Luau components.

```lua
local metric = use "metric"
local chart = use "line-chart"

return dashboard {
    metric {
        label = "Open PRs",
        value = tostring(#prs.rows),
    },

    chart {
        data = spending.rows,
        x = "date",
        y = "cost",
    },
}
```

That's illustrative syntax for the proposed API.

I'd keep the full power of Luau available. A dashboard should be able to grow into a kanban board, an interactive map, a custom inbox or an entire application.

### The really interesting part

**Apps themselves become data sources.**

Imagine installing Moonmail, Moonbase and Sheprd. Each publishes a permissioned catalog of data and actions.

You could then ask Moonframe:

> Make me a morning briefing with important emails, today's meetings, PRs awaiting review, and what my agents accomplished overnight.

Or:

> Build a health dashboard combining my sleep, workouts, weight and calendar.

Or:

> Build a small CRM from my emails and a local SQLite database.

None of these need to be features the original app developer anticipated.

### Give agents a proper toolbox

I'd expose a handful of tools to any connected agent.

| Tool | Purpose |
|---|---|
| `sources.list` | Discover available data |
| `sources.describe` | Inspect schemas and actions |
| `sources.query` | Preview real results |
| `components.list` | Discover native UI |
| `views.create` | Create a persistent view |
| `views.preview` | Render and inspect it |
| `views.update` | Iterate on the result |

The agent generates a small Moonframe mod that runs independently afterward. No LLM calls required to keep a dashboard alive.

Credentials stay with the host. Generated views get explicit read permissions, with separate grants for actions that change external state.

### What I'd ship first

I'd call it **Moonframe Studio**, with the underlying API simply called `data`.

- [ ] Source registry with discoverable schemas.
- [ ] Built-in HTTP/JSON, SQLite and CSV sources.
- [ ] Existing providers exposed through the same interface.
- [ ] Reactive queries and shared caching.
- [ ] Dashboard layout with resizable, draggable cards.
- [ ] Agent-generated views with live preview and undo.
- [ ] Save as a tab, export or share as a Moonframe app.

I'd use **Sheprd as the first real implementation**, with GitHub, agent sessions, worktrees and usage as its initial sources.

Then extract the reusable pieces into Moonframe itself.

The thing I'd be particularly careful about is avoiding a separate dashboard language. Moonframe already has a UI language. Make connecting data ridiculously easy, give agents access to the component catalog, and let them build whatever the person asks for.

**The long-term vision is that every Moonframe app ships with the ability to build its own features.**

## Follow-up

> I love this. remember this prompt and what you said in a markdown file and build it.

The [Studio example](../examples/studio/README.md) tracks what works today. The conversation above records the original proposal.

## Local-first architecture

The dashboard author may be the first person to connect a particular service.
They may combine several services, including one that requires an agent to
collect data or make a judgment. Each dashboard should explain what runs,
what it costs and how fresh its answers are.

### Separate acquisition from presentation

```text
  API / local file / browser / native provider / agent
                           |
                  connector and sync
                           |
            local records + sync checkpoints
                           |
             deterministic transforms first
                           |
             optional AI steps on changed inputs
                           |
                 derived datasets + lineage
                           |
              dashboards / apps / alerts
```

Render the local result immediately, including offline. Refresh independently
of rendering. Publish bounded views with the last successful check, last
change and any error. One slow service must not delay the others. A view
subscribes to a dataset, never to a network request.

### Connector contract

Register a schema, stable record identity, source/account scope, capabilities,
permissions, retention policy and refresh budget. The same URL with different
accounts, parameters or permissions represents different data. Keep secrets
in the host. Share work only across equivalent authorized subscriptions.

Choose the cheapest mechanism the service supports.

| Capability | How to synchronize |
| --- | --- |
| Push | Subscribe to events. Reconcile after gaps or reconnects. |
| Delta | Apply changes and explicit tombstones. Commit the cursor with the records. Rebuild on cursor expiration. |
| Conditional HTTP | Persist validators. A 304 advances freshness without replacing records. |
| Snapshot | Compare normalized content by identity locally. Only infer deletion from a complete, validated snapshot. |
| Local files | Prefer file events and coalesce bursts of writes. |
| Browser | Use an authorized session and deterministic extraction when possible. |
| Agent or manual | Run only when explicitly configured or requested. Show the cost and limitations. |

For snapshot-only services, local comparison saves database writes and
downstream work. It cannot save the bytes of a mandatory full download.
Use server filters, compression, lazy media, shared in-flight requests,
adaptive intervals, backoff and explicit network budgets. Idle views do no
work. Background monitoring is a separate opt-in subscription.

### Data model and composition

Support records, time series, events, documents, assets, relationships and
scalars. Preserve source identifiers, types, units, timestamps, provenance
and, when permitted, original payloads. Keep large assets out of view messages.
Join and transform locally. Version each dataset separately from its last
check. Invalidate only dependent results when relevant inputs change.

For example, combine Marketplace and eBay listings with historical sales,
exchange rates and a risk assessment. An exchange-rate update changes the
normalized price and ranking. It should never fetch listings or reanalyze
photos. Mixed-source views should show each source's age and whether a
required input is missing. Never silently treat missing data as zero.

### User-defined sources and agents

An Add source flow accepts a description, service, URL, file, MCP resource
or database. Preview an inspectable connector package with schema, acquisition
and normalization code. Prefer sandboxed Luau or WASM with narrow grants.
Show the proposed schedule, storage, permissions and measured network and
inference estimates before enabling it.

Distinguish **build-time** agent assistance, **on-change** inference and
**every-sync** agent acquisition. Deterministic collection and processing
are the default. Keep read access, sending data to a model and taking external
actions as separate grants. Treat external content as untrusted input.

For the camera search, deduplicate and filter by location, price and model
before evaluating descriptions and photos. Of 500 listings, 20 might be new
or changed and just five eligible for evaluation. Cache structured results by
relevant input content, model, prompt, criteria and context version. Keep
evidence and uncertainty, support manual corrections, and enforce a hard
budget. A read-only monitor cannot contact sellers.

The inspector should show freshness, changes, requests, bytes, agent mode,
calls, cost, remaining budget and an activity log. A user can trace a value
back to source rows, transforms and decisions, then request reevaluation.

### Delivery sequence

1. **Local engine.** SQLite records, typed projection, stable identity,
   snapshot reconciliation, conditional and cursor HTTP, shared scheduling
   and network accounting. Start in the example provider. Keep the protocol
   independent of the storage implementation.
2. **Composition.** Local joins, derived datasets, dependency tracking,
   selective recomputation and a freshness and lineage inspector.
3. **Connectors.** Sandboxed SDK, agent-assisted generation, browser and MCP
   adapters, credential isolation and permission management.
4. **Inference.** Structured AI transforms, caching, review, budgets and
   separate approval for side effects.

The intended Luau surface covers discovery, schema inspection, queries,
subscriptions, refresh, lineage and usage. Storage, sources, sync, pipelines
and inference are separate responsibilities. Extract framework modules as
more apps adopt them. The [example guide](../examples/studio/README.md)
documents the subset implemented so far.

### Current implementation

The [Studio example](../examples/studio/README.md) uses the shared
[Moondata provider](../runtimes/moondata/README.md). Compare plans demonstrates
local joins, row lineage and selective recomputation. Other Moonframe apps can
embed the engine with their own trusted mod, or publish opt-in snapshots for
discovery. Grant changes and withdrawn shared schemas invalidate cached inputs
and their dependent projections on catalog reload.

[Connector manifests](../examples/studio/CONNECTORS.md) support files,
HTTPS, static HTML, MCP, dedicated Chromium sessions and host-bound acquisition
agents. The host controls network access. A metered Luau program can transform
a complete JSON or MCP payload. Moonframe exposes the same transform API to
Rust hosts. Unchanged projected candidates reuse a saved selection even
without remote validators.

Camera listings demonstrates model consent, evidence, manual corrections,
usage limits and export. The [Marketplace template](../examples/studio/marketplace/cameras.json)
combines a signed-in page with selection and review. It needs a permitted
account and site-specific configuration. Agents and chat services can replace
local inference via explicit host bindings. External delivery requires a
separate preview and confirmation for each approved record.

The example handles bounded scalar records and snapshot exchange between
trusted apps on one computer. Rich media, distributed discovery, arbitrary
network access from connector code and service-specific sign-in automation
are outside this implementation.
