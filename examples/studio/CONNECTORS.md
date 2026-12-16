# Studio connectors and review

## Install an adapter

Open **Sources → Add source**, paste the following JSON into **Connector JSON**
and click **Save for review**. Alternatively, save it outside the checkout and
run `python3 examples/studio/providers/data/data.py install FILE` with the
[same profile and state root](README.md#local-storage-and-sync) as the app.

```json
{
  "service_health": {
    "kind": "https",
    "title": "Service health",
    "url": "https://www.githubstatus.com/api/v2/components.json",
    "key": "components",
    "fields": {"name": "text", "status": "text"},
    "identity": ["name"],
    "ttl": 300
  }
}
```

Check the displayed destination, resource, columns and reuse interval before
choosing **Allow read**. Open the new source to fetch data. A pin can cause
the same read when its board opens. **Revoke read** removes the dataset,
dependent projections and saved decisions from the active registry and SQLite
cache. Already started requests may finish. Other running windows may still
show a previous snapshot until they refresh.

Each installation contains one named JSON object. Its definition is saved as
`connectors/NAME.json` next to the scoped database. Edit that file and refresh
Sources to change it. Any change to the parsed definition needs a matching
grant. Revoke before deleting a file. The limits are 24 installed connectors,
16 KiB each and 32 sources total including app definitions.

**Draft locally** is optional. Enter the name, HTTPS URL, resource URI if
applicable, and a description such as “Read the components array with text
fields name and status via HTTPS”. Only the description enters the local model.
Load the proposed JSON, check it and edit mistakes before saving. Drafting
gives the model no tools, data access or authority to install anything.

## Connector contract

A manifest selects a reader and can supply a sandboxed Luau transform.
It cannot pass SQL, run shell commands or provide headers. The Python host itself runs as the local user. Trust its code, the app
registry and other installed mods. Every mod can read published data. Check
destinations, including internal network services, before granting access.

Use the [field types, size limits and sync rules](README.md#connect-data) of the
standard registry. User manifests for `csv`, `json` and `sqlite` require an
absolute file path (`~/` is accepted). SQLite needs a table or view. HTTPS can
use a fixed JSON array, an array under `key`, or the documented cursor contract.
Define local joins separately in the app registry.

- **Browser** uses `"kind":"browser"`, an HTTPS `url`, and a one-based integer
  `table`. Use exact headings as field names. The first row is the header.
  Studio reads only the UTF-8 HTML returned by the exact approved URL, up to
  1 MiB. It uses the same request counters and conditional GETs as JSON feeds.
  It never follows redirects, executes scripts, requests linked resources or
  sends browser cookies or bearer credentials. Use a session binding below for
  JavaScript pages or sites requiring sign-in.
- **MCP** uses `"kind":"mcp"`, an HTTPS server `url` and one fixed `resource`
  URI. Each sync initializes a session, acknowledges initialization and calls
  `resources/read`. The server must support Streamable HTTP with JSON responses,
  protocol `2025-06-18`, and one matching text resource containing JSON. The same
  optional `key` selects an array. No tool calls, SSE streams or discovery.

For bearer authentication, the trusted host may set `STUDIO_BINDINGS` to a
private JSON file mapping an exact HTTPS or MCP endpoint to the **name** of
a token environment variable, for example
`{"https://service.example/items":"ITEMS_TOKEN"}`. Supply the variable to the
host separately. Keep secrets out of URLs, manifests, descriptions and the
checkout. HTTP redirects are refused. Local model subprocesses receive a restricted
environment. Use a separate profile/state root per account.
The SQLite cache is unencrypted and server responses are visible to the profile.

## Evaluate only eligible records

Open **Camera listings · sample** for four synthetic rows. The bundled policy
excludes the sold camera. Select **Allow local AI** to evaluate the other three,
then **Show reviews** to inspect evidence. Pin **Review decisions** and select
a verdict to filter other cards for this source. Trace an individual row to
see the original assessment and any manual correction.

To add a policy to a source with a stable identity and these projected fields,
include this property in its definition.

```json
{
  "review": {
    "prompt": "Choose skip if the seller says the charger is not included. Choose keep only when a charger is explicitly included. Otherwise choose check.",
    "fields": ["listing", "description"],
    "where": {"available": true},
    "mode": "on_change",
    "daily": 6
  }
}
```

- `where` requires exact equality for all specified fields. More than 24
  eligible rows pauses review for that dataset. Narrow the input or filter.
  Only the criterion and selected fields enter the model. The reserved
  `$review` field is available to board cards on eligible rows. It never changes
  stored source revisions or deterministic joins.
- Drafts and default reviews use Apple Foundation Models on a supported Apple silicon
  Mac with macOS 26+, Swift with the corresponding SDK and Apple Intelligence
  enabled. No API charges or cloud fallback. Reading and composing data work
  without AI. The device may refuse a request or return an incorrect judgment.
- After separate consent, Studio processes one row at a time while that source
  is requested. `on_change` reuses results by identity, selected values, source
  definition, OS release and model bridge version. `every_sync` also keys on
  the last successful check. Changed definitions or bridge versions require
  renewed review consent. `Stop and clear` revokes consent and deletes results.
- A call consumes one unit before execution, even on failure. Each source has
  its own daily limit. Drafts have a separate cap of 10. All share a ceiling
  of 40 calls per profile database per local calendar day. Rechecks count.
- The model returns keep, skip or check, a reason and optional evidence.
  Unmatched quotes become check. Correct a verdict manually or run **Recheck**.
  Either clears export approval. **Approve export** applies to one cached
  decision. **Withdraw approval** removes it. To print approved decisions
  for the latest saved snapshot, run
  `python3 examples/studio/providers/data/data.py approved listings`.
  This prints only the selected fields and decisions to stdout. See the
  separate webhook approval below for optional external delivery.

## Transform JSON with Luau

Build the helper from the repository root and launch Studio in that shell.

```sh
cargo build --locked -p moonframe-providers --features moondata --bin moonframe-transform
export MOONFRAME_TRANSFORM="$PWD/target/debug/moonframe-transform"
```

Add a `luau` string to a complete JSON file, HTTPS snapshot or MCP resource
manifest. It receives the decoded payload after optional `key` selection.
Return an array of objects matching the declared fields. For example,
for an input with a nested `products` array and integer prices in cents use

```json
{
  "prices": {
    "kind": "https", "title": "Prices", "url": "https://example.org/items",
    "fields": {"sku":"text","price":"number"}, "identity":["sku"],
    "luau": "local input = ... local out = {} for _, p in input.products do table.insert(out, {sku=p.id, price=p.cents/100}) end return out"
  }
}
```

The helper receives only the program and payload. It opens a fresh Luau VM
with an 8 MiB memory budget, an interrupt limit and no file, network, shell
or credential interfaces. The parent limits the JSON request to 1 MiB
and the process to three seconds. Each program can inspect the **whole**
selected input. Inspect it before allowing the read. Source code is part
of the 16 KiB manifest limit. Delta streams cannot use this transform.

## Discover shared data

Use **Sources → Add for review** beside a published dataset, check its
origin and columns, then grant read access. Removing a publication or
changing its schema invalidates the grant and cache on the next catalog
read. Use the [Moondata API](../../runtimes/moondata/README.md) to publish
from another app, or run the following commands with Studio's profile and
state root. Sharing exports a saved projection once. Repeat to update it.

```sh
python3 examples/studio/providers/data/data.py query comparison
python3 examples/studio/providers/data/data.py share comparison
python3 examples/studio/providers/data/data.py unshare comparison
```

## Read a signed-in JavaScript page

The [Marketplace template](marketplace/cameras.json) uses a dedicated
Chromium profile, then selects candidates locally and optionally reviews
each description. The [host configuration](marketplace/host.example.json)
shows the search URL, account label, row selector, text and link columns
and allowed additional resource origins. Treat those selectors as a starting
point. Only use pages and accounts you have permission to automate.

1. Install Node.js and Chrome or Chromium. Set `STUDIO_CHROME` to the absolute
   executable path if the browser isn't found. Save a private copy of the
   host configuration outside the checkout and adapt it to your authorized
   page. Set `STUDIO_HOST` to its absolute path in the environment used to
   launch Studio and the following commands.
2. Run `python3 examples/studio/providers/data/data.py login cameras` to
   sign in interactively. Close the dedicated browser when finished. The
   account label, binding name, page URL and Moonframe profile select a
   separate browser directory under the state root's `moonframe/sessions`.
   Deleting that directory after closing the browser removes the local session.
   Revoking a connector does not sign the browser out.
3. Run `python3 examples/studio/providers/data/data.py install examples/studio/marketplace/cameras.json`.
   Refresh **Sources**, inspect the settings and choose **Allow read** and
   **Allow agent** separately. Open the source for the first fetch. Review
   requires another grant. Nothing contacts a seller.

A blank column selector reads the card's text. Use a relative CSS selector
for a descendant, with optional `@href` to return a link. The reader waits
up to 12 seconds for matching cards. Missing cards, redirects, large
snapshots and expired sessions can produce an error. Studio retains the
previous successful rows. Narrow searches to 40 cards for model selection
and 24 eligible rows for review.

Use trusted sites only. The automated tab runs the site's own JavaScript
with its session cookies. Its request filter permits the selected document
and GET scripts, styles and data on configured origins. It blocks page POSTs
and does not automate sign-in, challenges or consent. This filter is not a
network sandbox for the browser. Sites requiring GraphQL POST, redirects or
additional origins may need an authorized feed or a read-only agent instead.
The Marketplace example has been exercised with local pages only.

## Bind a model, agent or action

The host can add the following sections to the same private `STUDIO_HOST`
file. Replace example URLs and model names. Supply the named environment
variables to the provider. Keep credentials out of manifests, URLs and
selectors. Only HTTPS and explicit loopback HTTP are accepted. Changes to
resolved bindings invalidate installed permissions on catalog reload.

```json
{
  "models": {
    "judge": {"kind":"chat","model":"my-model","url":"https://models.example.org/v1/chat/completions","token_env":"JUDGE_TOKEN"},
    "reader": {"kind":"agent","model":"listings","url":"https://agent.example.org/read","token_env":"READER_TOKEN","usd_per_call":0.01}
  },
  "actions": {
    "shortlist": {"url":"https://example.org/shortlist","token_env":"SHORTLIST_TOKEN"}
  }
}
```

A user manifest for an agent that finds listings on its own could be

```json
{
  "offers": {
    "kind":"agent", "title":"Camera offers", "ttl":3600,
    "fields":{"id":"text","title":"text","price":"number"}, "identity":["id"],
    "acquire":{"model":"reader","prompt":"Find local used cameras below $800.","daily":3},
    "review":{"model":"judge","fields":["title","price"],"prompt":"Flag listings that look like accessories.","daily":8},
    "action":"shortlist"
  }
}
```

- **Agent acquisition** sends the criterion and schema on each due read.
  Configure a trusted, read-only service. The service controls its own
  tools and network access. Studio cannot constrain its behavior or verify
  that its findings are correct.
- **Selection** adds `acquire` to another installed snapshot source with an
  identity. The model sees the criterion and all projected candidate columns.
  An unchanged projection reuses the previous selection, even if the
  service lacks validators. Use `"model":"local"` for Apple Intelligence.
- **Review** sends the criterion and only the specified fields per eligible
  record. Omit `review.model` for local review. A `chat` binding uses the
  Chat Completions JSON object format for selection or review.
- An `agent` endpoint receives a JSON POST containing `model`, `task` and
  `input`. Each input includes `criterion`. For `acquire`, input includes
  `fields` and the reply must contain `rows`. For `select`, input includes
  `records` and the reply must contain unique one-based `indices`. For
  `review`, input includes `record` and the reply must contain `verdict`,
  `reason` and `evidence`. The response limit is 1 MiB.
- **Budgets** apply to attempted calls, including failures. The daily
  acquisition and review caps are independent and share the profile cap
  with drafts. Optional `usd_per_call` gives a fixed-rate estimate. It
  cannot account for variable token charges, tool fees or provider retries.
  Row lineage shows recent operations. Network totals track source reads,
  including acquisition, excluding separate reviews and webhook sends.

## Confirm an external action

Only a host-bound action on a reviewed source enables delivery. Choose
**Show reviews → Approve export → Preview send**. Inspect the destination
and JSON. **Confirm POST** sends exactly the selected fields under `record`
and the effective `decision`. A preview expires after two minutes. Changing
the decision, withdrawing approval or leaving the board invalidates it.
The provider records the attempt and consumes approval before I/O. It sends
an `Idempotency-Key`, never follows redirects and does not retry an uncertain
outcome. Check the destination if the response is lost. A new assessment
or a different decision can constitute a new action.
