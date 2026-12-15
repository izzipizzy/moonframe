# Moondata

Use the Python 3.9+ standard library and SQLite to serve named datasets in a
Moonframe process provider. Put `runtimes` on the provider's Python import path
or ship this directory beside the entry point. [Studio](../../examples/studio)
is a working client.

Enable the `moondata` Cargo feature on `moonframe-app` or the embedding
`moonframe` library for filtered subscriptions. Both leave it off by default.
A build without it rejects `subscribe_where` at load time. The Python
snapshot API works independently of Cargo.

## Serve an app

Put `sources.json`, your input files and the following `data.py` next to
`provider.toml`. Set `kind = "process"`, `command = ["python3", "-B", "data.py"]`
and `publish = "all"`. Replace `inventory` with the trusted mod's actual name.

```python
from contextlib import closing
from pathlib import Path
from moondata.provider import Registry, serve
from moondata.store import database_path

path = Path(__file__).resolve().with_name("sources.json")
with closing(Registry(path, database_path(path))) as registry:
    serve(registry, owner="inventory")
```

The process accepts requests from that owner only. Keep privileged controls
directly addressed to the provider. Never forward arbitrary inter-mod messages.
The owner and the rest of the installed app are trusted. Any mod can see the
published topic. A window token routes updates and does not establish identity.

Use a [source definition](../../examples/studio/README.md#connect-data)
such as the following. Relative files resolve beside the registry.

```json
{"stock":{"title":"Inventory","kind":"json","path":"stock.json",
          "fields":{"sku":"text","quantity":"number"},"identity":["sku"]}}
```

Send `{to="provider:data", msg={sources={"stock"}, window=token}}` on open.
Subscribe to `provider/data` with `subscribe_where = {["provider/data"] = {window=token}}`.
The first snapshot includes `catalog` with titles, field types and sync state.
Each requested `results[name]` can have `rows`, `revision`, `updating`, `error`
and `review`. Preserve the previous result while a worker refreshes it. Use
`refresh=true` to bypass TTL, or send `trace={source="stock", row=1, revision=v}`
with the same window to inspect saved lineage. Send an empty sources array
to release the selection. Installed source permissions follow the
[connector guide](../../examples/studio/CONNECTORS.md).

For an offline tool, call `registry.fetch(["stock"])` synchronously on a worker
and read the same result format. Each registry owns its SQLite connection.
Keep that connection on its creating thread. Serving schedules fetches on
workers and serializes commits on the provider thread.

## Share a snapshot with other apps

```python
import moondata

moondata.publish("inventory", "stock", "On hand",
                 {"sku":"text", "quantity":"number"},
                 [{"sku":"X1", "quantity":3, "internal":"omitted"}], ["sku"])
for schema in moondata.discover():
    if (schema["app"], schema["dataset"]) == ("inventory", "stock"):
        print(moondata.read(schema))
moondata.unpublish("inventory", "stock")
```

Publishing writes a private, atomically replaced file in
`$XDG_STATE_HOME/moonframe/exchange` (default `~/.local/state/moonframe/exchange`).
Discovery reads just the header of up to 64 datasets. Consumers should get
user consent before reading the rows. The schema is checked against the
opened file again. Republishing updates the snapshot. Consumers pick it up
on their next eligible refresh. Unpublishing cannot recall data already read.
This is a local exchange between trusted programs running under one OS user.
It does not authenticate a publisher or encrypt the data.

## Luau transforms

With `moonframe-core/moondata` enabled, Rust apps can run
`moonframe_core::transform::run(source, &input)` with a
Moonframe `Data` value. Python's `moondata.transform(source, value)` invokes
the same runner over stdin with a three-second deadline. See the
[build instructions and example](../../examples/studio/CONNECTORS.md#transform-json-with-luau).
