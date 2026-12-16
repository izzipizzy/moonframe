"""Run Studio against a local catalog service, real SQLite profiles and optional Chromium and Luau."""

import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from queue import Queue

from data import ROOT, Registry, host, moondata
from moondata import reviews
from moondata.delivery import Delivery


class Catalog(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.visits.append(self.path)
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/other")
            self.end_headers()
            return
        title = "Harbor" if self.headers.get("Cookie") == "signed=yes" else "Guest"
        self.send_response(200)
        self.send_header("Set-Cookie", "signed=yes; Path=/; HttpOnly; Max-Age=3600")
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(f"""<body><script>
            setTimeout(() => document.body.innerHTML = '<article><a href="/1">{title}</a></article>', 50)
        </script></body>""".encode())

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        data = json.loads(body)
        self.server.calls.append((self.path, data))
        if self.path == "/agent":
            request = data["input"]
            if data["task"] == "acquire":
                rows = json.loads(self.server.feed.read_text())
                reply = {"rows": [{k: row[k] for k in request["fields"]} for row in rows]}
            else:
                reply = {"indices": [i for i, row in enumerate(request["records"], 1)
                                     if row["title"] == request["criterion"]]}
        elif self.path == "/chat":
            record = json.loads(data["messages"][1]["content"])["record"]
            answer = {"verdict": "keep" if record["title"] == "Harbor" else "skip",
                      "reason": "Check the name", "evidence": record["title"]}
            reply = {"choices": [{"message": {"content": json.dumps(answer)}}]}
        elif self.path in ("/send", "/uncertain"):
            if self.headers.get("Authorization") != "Bearer test-value":
                self.send_error(401)
                return
            self.server.receipts.append((self.headers["Idempotency-Key"], body))
            if self.path == "/uncertain":
                return
            reply = {}
        else:
            self.send_response(307)
            self.send_header("Location", "/send")
            self.end_headers()
            return
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(reply).encode())


class Extensions(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.config = root / "host.json"
        for key, value in {"XDG_STATE_HOME": temp.name, "STUDIO_HOST": str(self.config),
                           "STUDIO_TEST_KEY": "test-value"}.items():
            if key in os.environ:
                self.addCleanup(os.environ.__setitem__, key, os.environ[key])
            else:
                self.addCleanup(os.environ.pop, key)
            os.environ[key] = value
        self.path = root / "sources.json"
        self.path.write_text("{}")
        self.db = root / "studio.sqlite"
        self.registry = self.open()
        self.feed = root / "feed.json"
        self.feed.write_text('[{"title":"Harbor","private":"omit"}]')
        self.spec = {"kind": "json", "path": str(self.feed), "title": "Cameras",
                     "identity": ["title"], "fields": {"title": "text"}}
        self.policy = {"model": "reader", "daily": 1, "prompt": "Harbor"}

    def open(self):
        registry = Registry(self.path, self.db)
        self.addCleanup(registry.close)
        return registry

    def start(self):
        server = ThreadingHTTPServer(("127.0.0.1", 0), Catalog)
        server.calls, server.receipts, server.visits, server.feed = [], [], [], self.feed
        threading.Thread(target=server.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.base = f"http://127.0.0.1:{server.server_port}"
        self.bindings = {
            "sessions": {"feed": {"url": self.base + "/", "account": "test", "row": "article",
                                  "columns": {"title": "a", "url": "a@href"}}},
            "models": {"reader": {"kind": "agent", "model": "catalog", "url": self.base + "/agent"},
                       "judge": {"kind": "chat", "model": "judge", "url": self.base + "/chat"}},
            "actions": {"save": {"url": self.base + "/send", "token_env": "STUDIO_TEST_KEY"}},
        }
        self.config.write_text(json.dumps(self.bindings))
        return server

    def install(self, spec):
        self.registry.manage({"install": json.dumps({"feed": spec})})
        item = self.registry.packages.items.get("feed")
        self.assertIsNotNone(item, self.registry.notice)
        self.registry.manage({"grant": "feed", "allow": True, "fingerprint": item["fingerprint"]})
        return self.registry.snapshot()["packages"]["feed"]

    def authorize(self, item, allow=True):
        self.registry.manage({"acquisition": "feed", "allow": allow, "fingerprint": item["acquisition"]["grant"]})

    def test_another_app_uses_the_sdk_without_studio(self):
        self.path.write_text(json.dumps({"items": dict(self.spec, path="feed.json")}))
        script = """from pathlib import Path
from moondata.provider import Registry, serve
serve(Registry(Path("sources.json")), owner="inventory")
"""
        messages = [json.dumps({"from": name, "message": {"window": name, "sources": ["items"]}})
                    for name in ("studio", "inventory")]
        proc = subprocess.run([sys.executable, "-B", "-c", script], cwd=self.path.parent,
                              env=dict(os.environ, PYTHONPATH=str(Path(moondata.__file__).parent.parent)),
                              input="\n".join(messages) + "\n", capture_output=True, text=True, timeout=8, check=True)
        views = [json.loads(line) for line in proc.stdout.splitlines()]
        self.assertEqual({v["window"] for v in views if "window" in v}, {"inventory"})
        self.assertEqual(views[-1]["results"]["items"]["rows"], [{"title": "Harbor"}])

    def test_studio_share_and_unshare_use_saved_projection(self):
        def cli(*args):
            return subprocess.run([sys.executable, "-B", str(ROOT / "data.py"), *args],
                                  capture_output=True, text=True, timeout=8, check=True).stdout
        saved = json.loads(cli("query", "comparison"))["results"]["comparison"]["rows"]
        cli("share", "comparison")
        schema = next(moondata.discover())
        self.assertEqual(moondata.read(schema), saved)
        cli("unshare", "comparison")
        self.assertEqual(list(moondata.discover()), [])

    def test_example_manifest_requests_no_live_traffic_before_both_grants(self):
        folder = ROOT.parents[1] / "marketplace"
        self.config.write_text((folder / "host.example.json").read_text())
        self.registry.manage({"install": (folder / "cameras.json").read_text()})
        item = self.registry.snapshot()["packages"]["marketplace"]
        self.assertFalse(item["allowed"])
        self.assertIn("facebook.com/marketplace", item["target"])
        self.assertEqual(item["acquisition"]["remaining"], 4)
        self.assertFalse(self.registry.request(["marketplace"]))
        self.registry.manage({"grant": "marketplace", "allow": True, "fingerprint": item["fingerprint"]})
        self.assertFalse(self.registry.request(["marketplace"]))

    def test_discovery_projection_schema_and_withdrawal(self):
        def publish():
            moondata.publish("camera", "feed", "Cameras", {"title": "text"},
                             json.loads(self.feed.read_text()), ["title"])
        publish()
        view = self.registry.fetch([])
        self.assertNotIn("Harbor", json.dumps(view))
        manifest = json.loads(view["shared"]["camera_feed"]["manifest"])["camera_feed"]
        self.assertEqual(moondata.read(manifest), [{"title": "Harbor"}])
        self.install(manifest)
        self.assertEqual(self.registry.fetch(["feed"])["results"]["feed"]["rows"], [{"title": "Harbor"}])
        moondata.unpublish("camera", "feed")
        self.assertNotIn("feed", self.registry.fetch(["feed"])["catalog"])
        self.assertFalse(self.registry.store.db.execute("SELECT 1 FROM records").fetchone())
        publish()
        self.assertNotIn("feed", self.open().fetch(["feed"])["catalog"])
        moondata.publish("camera", "feed", "New", {"other": "text"}, [])
        with self.assertRaisesRegex(ValueError, "schema changed"):
            moondata.read(manifest)

    @unittest.skipUnless(os.environ.get("MOONFRAME_TRANSFORM"), "set MOONFRAME_TRANSFORM to the built runner")
    def test_metered_transform(self):
        self.install(dict(self.spec, luau="local r = ... return {{title=string.upper(r[1].title)}}"))
        self.assertEqual(self.registry.fetch(["feed"])["results"]["feed"]["rows"], [{"title": "HARBOR"}])
        for script in ("return os.getenv('HOME')", "while true do end", "return require('host')"):
            with self.assertRaises(ValueError):
                moondata.transform(script, [])

    def test_agent_grant_limit_and_binding_change(self):
        server = self.start()
        item = self.install({"kind": "agent", "title": "Cameras", "identity": ["title"],
                             "fields": {"title": "text"}, "acquire": self.policy})
        self.assertNotIn("feed", self.registry.fetch(["feed"])["catalog"])
        self.assertEqual(server.calls, [])
        self.authorize(item)
        result = self.registry.fetch(["feed"])["results"]["feed"]
        self.assertEqual(result["rows"], [{"title": "Harbor"}])
        self.assertEqual(result["acquisition"]["remaining"], 0)
        self.assertEqual(result["requests"], 1)
        self.assertEqual(self.open().fetch(["feed"])["results"]["feed"]["rows"], result["rows"])
        failed = self.registry.fetch(["feed"], True)["results"]["feed"]
        self.assertIn("limit", failed["error"])
        self.assertEqual(len(server.calls), 1)
        self.assertEqual(server.calls[0][1]["input"], {"criterion": "Harbor", "fields": {"title": "text"}})
        self.bindings["models"]["reader"]["model"] = "other"
        self.config.write_text(json.dumps(self.bindings))
        self.assertNotIn("feed", self.registry.fetch(["feed"])["catalog"])
        self.assertFalse(self.registry.store.db.execute("SELECT 1 FROM acquisition").fetchone())

    def test_selection_projects_before_call_and_revoke_clears_rows(self):
        server = self.start()
        self.feed.write_text('[{"title":"Guest"}, {"title":"Harbor","private":"omit"}]')
        item = self.install(dict(self.spec, acquire=self.policy))
        self.authorize(item)
        self.assertEqual(self.registry.fetch(["feed"])["results"]["feed"]["rows"], [{"title": "Harbor"}])
        self.feed.write_text('[{"title":"Guest"}, {"title":"Harbor","private":"changed"}]')
        warm = self.open().fetch(["feed"], True)["results"]["feed"]
        self.assertEqual(warm["mode"], "reused")
        self.assertEqual(warm["rows"], [{"title": "Harbor"}])
        self.assertEqual(len(server.calls), 1)
        self.assertNotIn("private", json.dumps(server.calls))
        self.authorize(item, False)
        self.assertNotIn("feed", self.registry.fetch(["feed"])["catalog"])
        self.assertFalse(self.registry.store.db.execute("SELECT 1 FROM records").fetchone())

    @unittest.skipUnless(os.environ.get("STUDIO_CHROME"), "set STUDIO_CHROME to run real session reads")
    def test_javascript_persistent_login_isolation_and_redirects(self):
        server = self.start()
        page = host.binding("sessions", "feed")
        self.assertEqual(host.browser(page)[0]["title"], "Guest")
        item = self.install(dict(kind="session", session="feed", title="Cameras", identity=["url"],
                                 fields={"title": "text", "url": "text"}, acquire=self.policy))
        self.authorize(item)
        result = self.registry.fetch(["feed"])["results"]["feed"]
        self.assertEqual(result.get("rows"), [{"title": "Harbor", "url": self.base + "/1"}], result)
        self.assertEqual(host.browser(dict(page, account="other"))[0]["title"], "Guest")
        with self.assertRaises(ValueError):
            host.browser(dict(page, url=self.base + "/redirect"))
        self.assertNotIn("/other", server.visits)

    def test_chat_review_and_confirmed_send(self):
        self.delivery("/send", "accepted")

    def test_lost_response_does_not_repeat_post(self):
        self.delivery("/uncertain", "outcome unknown")

    def delivery(self, route, expected):
        server = self.start()
        self.bindings["models"]["judge"]["usd_per_call"] = 0.015
        self.bindings["actions"]["save"]["url"] = self.base + route
        self.config.write_text(json.dumps(self.bindings))
        review = {"model": "judge", "daily": 3, "fields": ["title"], "prompt": "Check name"}
        self.install(dict(self.spec, action="save", review=review))
        info = self.registry.fetch(["feed"])["results"]["feed"]["review"]
        self.assertTrue(info["external"])
        self.assertFalse(server.calls)
        events = Queue()
        with ThreadPoolExecutor(max_workers=1) as pool:
            assistant = reviews.Assistant(self.registry, pool, events)
            assistant.handle({"name": "feed", "action": "allow", "grant": info["grant"]})
            assistant.update(self.registry.snapshot(), False)
            self.assertIs(events.get(timeout=5), assistant.future)
            assistant.complete()
            view = self.registry.snapshot()
            self.assertNotIn("test-value", json.dumps(view))
            row = view["results"]["feed"]["review"]["items"][0]
            self.assertEqual(row["verdict"], "keep")
            self.assertIn("$0.0150", view["results"]["feed"]["review"]["cost"])
            command = {"name": "feed", "key": row["key"]}
            delivery = Delivery(self.registry, pool, events)
            delivery.handle("", command)
            self.assertFalse(delivery.previews)
            assistant.handle(dict(command, action="approve"))
            delivery.handle("", command)
            view = self.registry.snapshot()
            delivery.display("", view)
            self.assertFalse(server.receipts)
            def confirm(preview):
                return dict(command, confirm=preview["nonce"], url=preview["url"], body=preview["body"])

            stale = confirm(view["preview"])
            assistant.handle(dict(command, action="skip"))
            assistant.handle(dict(command, action="approve"))
            delivery.handle("", stale)
            self.assertFalse(server.receipts)
            delivery.handle("", command)
            view = self.registry.snapshot()
            delivery.display("", view)
            preview = view["preview"]
            self.assertEqual(json.loads(preview["body"]), {"decision": "skip", "record": {"title": "Harbor"}})
            delivery.handle("", dict(confirm(preview), body="{}"))
            self.assertFalse(server.receipts)
            self.assertFalse(delivery.future)
            delivery.handle("", command)
            delivery.display("", view)
            cancelled = confirm(view["preview"])
            delivery.handle("", {"cancel": True})
            delivery.handle("", cancelled)
            self.assertFalse(delivery.future)
            delivery.handle("", command)
            delivery.display("", view)
            delivery.handle("", confirm(view["preview"]))
            self.assertIs(events.get(timeout=5), delivery.future)
            delivery.complete()
            self.assertEqual(len(server.receipts), 1)
            token, body = server.receipts[0]
            self.assertEqual(len(token), 64)
            activity = self.registry.snapshot()["catalog"]["feed"]["activity"]
            self.assertIn(expected, activity[0])
            self.assertNotIn("Harbor", json.dumps(activity))
            self.assertEqual(body.decode(), preview["body"])
            assistant.handle(dict(command, action="approve"))
            other = self.open()
            other.fetch(["feed"])
            retry = Delivery(other, pool, events)
            retry.handle("", command)
            self.assertIn(expected, retry.status[""])
            self.assertFalse(retry.previews)
            self.assertEqual(len(server.receipts), 1)

    def test_host_only_destinations_and_redirect_refusal(self):
        server = self.start()
        with self.assertRaises(ValueError):
            host.post({"url": self.base + "/redirect"}, {}, key="test")
        self.assertFalse(server.receipts)
        self.registry.manage({"install": json.dumps({"feed": dict(self.spec, _action={"url": self.base})})})
        self.assertFalse(self.registry.packages.items)
        self.bindings["models"]["reader"]["url"] = "http://example.org/agent"
        self.config.write_text(json.dumps(self.bindings))
        with self.assertRaises(ValueError):
            host.binding("models", "reader")
