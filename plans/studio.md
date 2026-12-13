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
