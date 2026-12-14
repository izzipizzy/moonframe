# Studio connectors and local review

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

The extension surface is declarative. A manifest selects a built-in reader.
It cannot install executable code, pass SQL, run shell commands or provide
headers. The Python host itself runs as the local user. Trust its code, the app
registry and other installed mods. Every mod can read published data. Check
destinations, including internal network services, before granting access.

Use the [field types, size limits and sync rules](README.md#connect-data) of the
standard registry. User manifests for `csv`, `json` and `sqlite` require an
absolute file path (`~/` is accepted). SQLite needs a table or view. HTTPS can
use a fixed JSON array, an array under `key`, or the documented cursor contract.
Define local joins separately in the app registry.

- **Browser** uses `"kind":"browser"`, an HTTPS `url`, and a one-based integer
  `table`. Use exact headings as field names. The first row is the header.
  Studio starts a fresh headless Chromium profile without extensions or existing
  cookies, renders the page and reads the table. Set `STUDIO_CHROME` to the
  executable if automatic discovery fails. Use trusted public pages only.
  JavaScript, redirects and subresources can contact other hosts. Browser
  traffic is unmetered. The 1 MiB limit applies to the rendered DOM. Login
  automation, account sessions and arbitrary page navigation are unsupported.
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
checkout. HTTP redirects are refused. Browser and local model subprocesses
receive a restricted environment. Use a separate profile/state root per account.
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
- Reviews and drafts use Apple Foundation Models on a supported Apple silicon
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
  This prints only the selected fields and decisions to stdout. Studio never
  sends a message, contacts a seller or performs an external write.
