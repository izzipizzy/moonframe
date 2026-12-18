# Live Studio layout requests

With `MOONFRAME_STUDIO_MODEL` unset, both renderers use the offline planner.
Try “Why did the size disappear?”, “Always show message times. Move them
below the subject when the sidebar is narrow.”, “Hide below 220 pt”,
“Before the title”, or “Bold accent, gap 6”. The offline vocabulary is
limited. The property inspector accepts the same choices directly.

On macOS and Linux, set `MOONFRAME_STUDIO_MODEL` to the **absolute path of
a trusted executable** before starting the example. This opts in to sending
each edit request entered in chat, including the preset edit, to that program.
Questions containing the word “why” or “explain” still use the current
layout and pane width locally. Form edits, approval and undo stay local too.

The executable runs once per request, with no arguments, no shell, an empty
environment, working directory `/` and discarded stderr. It runs with your
OS permissions. It can read files or access the network on its own. Review
it first and use a local model you trust. Anything you type in the request
can reach it.

## Wire format

Read one newline-terminated UTF-8 JSON object from stdin through EOF.
It has two fields compatible with an OpenAI Chat Completions request.

* `messages` contains system instructions, the current five properties
  and width in points, followed by one user message with the request
  (at most 1,024 bytes). Studio adds no row ID, title, size, time, draft,
  conversation history, file contents, credentials, tools or source.
* `response_format` provides the complete strict JSON Schema for a
  `detail_row` result. The adapter chooses the model and the local
  inference runtime. This keeps server configuration outside the app.

Write **only the assistant's JSON content** to stdout and exit successfully
within 30 seconds. The maximum is 4,096 bytes. For the initial Explorer or
Inbox request, a valid response is

```json
{"spec":{"layout":"adaptive","minimum":240,"weight":"normal","tone":"muted","gap":4}}
```

Return `{"spec":null}` for unsupported or ambiguous requests. The host
rejects malformed responses, extra fields and out-of-range values. An
error leaves the live source alone. A valid change still goes through
isolated preview and explicit approval.

| Property | Accepted values |
| --- | --- |
| `layout` | `inline` follows the title, `before` precedes it, `below` stacks, `hidden` omits the detail. `hide` and `adaptive` are inline at or above the minimum. Below it, `hide` omits and `adaptive` stacks. |
| `minimum` | Integer from 180 through 420 pt |
| `weight` | `normal`, `semibold`, `bold` |
| `tone` | `muted`, `default`, `accent` |
| `gap` | Integer from 0 through 16 pt |

Weight and tone apply to the detail. Gap separates the labels. Preserve
unspecified properties. The host controls the component name, Luau, review
ticket and destination. Only the five properties are editable.

## Example local adapter

For an existing loopback server supporting Chat Completions with strict
JSON Schema, save the following as an executable outside the app. Adjust
the absolute Python interpreter path, local port and model identifier.
This example uses Python's standard library and contacts only loopback.

```python
#!/usr/bin/python3 -I
import http.client
import json
import sys

body = json.load(sys.stdin.buffer)
body["model"] = "your-local-model"
server = http.client.HTTPConnection("127.0.0.1", 8080, timeout=25)
server.request("POST", "/v1/chat/completions", json.dumps(body),
               {"Content-Type": "application/json"})
response = server.getresponse()
if response.status != 200:
    sys.exit(1)
result = json.loads(response.read(65536))
choice = result["choices"][0]
if choice["finish_reason"] != "stop":
    sys.exit(1)
sys.stdout.buffer.write(choice["message"]["content"].encode("utf-8"))
```

Set `MOONFRAME_STUDIO_MODEL=/absolute/path/to/adapter` in the environment
of the example process. Unset it to return to offline mode. The automated
tests use real Luau workspaces and local process I/O. They need no server,
model, token or network.
