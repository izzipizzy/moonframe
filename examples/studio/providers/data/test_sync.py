"""Real SQLite snapshots and an offline, loopback HTTPS change feed."""

import json
import os
import ssl
import subprocess
import sys
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from data import ROOT, Registry
from moondata.provider import collect
from moondata.remote import retry_seconds


class Snapshots(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.feed = self.root / "feed.json"
        self.path = self.root / "sources.json"
        self.db = self.root / "state.sqlite"
        self.spec = {
            "kind": "json", "path": str(self.feed), "title": "Prices",
            "identity": ["id"], "fields": {"id": "text", "price": "number"},
        }
        self.configure()
        self.registry = self.open()

    def configure(self):
        self.path.write_text(json.dumps({"prices": self.spec}))

    def open(self):
        registry = Registry(self.path, self.db)
        self.addCleanup(registry.close)
        return registry

    def sync(self, refresh=True):
        return self.registry.fetch(["prices"], refresh)["results"]["prices"]

    def test_persisted_snapshot_and_selective_writes(self):
        self.feed.write_text('[{"id":"a","price":1},{"id":"b","price":2}]')
        first = self.sync()
        self.registry.close()
        self.registry = self.open()
        db = self.registry.store.db
        changes = db.total_changes
        same = self.sync()
        self.assertEqual(same["revision"], first["revision"])
        self.assertEqual(same["changed"], first["changed"])
        self.assertEqual(db.total_changes - changes, 1)  # Only the checkpoint.
        self.feed.write_text('[{"id":"b","price":3},{"id":"a","price":1}]')
        changes = db.total_changes
        second = self.sync()
        self.assertEqual(db.total_changes - changes, 2)  # One row plus checkpoint.
        self.assertEqual(second["revision"], first["revision"] + 1)
        self.assertEqual(second["rows"], json.loads(self.feed.read_text()))
        self.feed.unlink()
        self.assertEqual(self.sync(False), second)
        offline = self.sync()
        self.assertIn("error", offline)
        self.assertEqual(offline["rows"], second["rows"])

    def test_bad_snapshot_does_not_delete_or_advance(self):
        self.feed.write_text('[{"id":"a","price":1}]')
        first = self.sync()
        for invalid in ['[{"id":null,"price":2}]', '[{"id":"a","price":2},{"id":"a","price":3}]', '[']:
            self.feed.write_text(invalid)
            result = self.sync()
            self.assertIn("error", result)
            self.assertEqual(result["rows"], first["rows"])
            self.assertEqual(result["checked"], first["checked"])
        self.feed.write_text('[]')
        self.assertEqual(self.sync()["rows"], [])

    def test_fallback_identity_retains_duplicate_occurrences(self):
        del self.spec["identity"]
        self.configure()
        self.feed.write_text('[{"id":"x","price":1},{"id":"x","price":1}]')
        self.assertEqual(len(self.sync()["rows"]), 2)
        self.feed.write_text('[{"id":"x","price":1}]')
        self.assertEqual(len(self.sync()["rows"]), 1)

    def test_late_result_cannot_overwrite_a_new_checkpoint(self):
        self.feed.write_text('[{"id":"x","price":1}]')
        job = self.registry.request(["prices"])["prices"]
        batch = collect(*job)
        self.feed.write_text('[{"id":"x","price":2}]')
        self.open().fetch(["prices"])
        self.registry.store.apply("prices", *job, batch)
        self.assertEqual(self.sync(False)["rows"][0]["price"], 2)

    def test_removed_source_purges_rows_and_metadata(self):
        self.feed.write_text('[{"id":"x","price":1}]')
        self.sync()
        self.path.write_text("{}")
        self.registry.fetch([])
        self.assertIsNone(self.registry.store.db.execute("SELECT 1 FROM sources").fetchone())
        self.assertIsNone(self.registry.store.db.execute("SELECT 1 FROM records").fetchone())

    def test_invalid_configuration_fails_before_fetch(self):
        for invalid in [{"identity": ["missing"]}, {"ttl": -1}, {"delta": {}}]:
            self.path.write_text(json.dumps({"prices": dict(self.spec, **invalid)}))
            self.assertIn("error", self.registry.fetch([]))

    def test_boolean_projection_and_schema_change(self):
        self.spec["fields"]["listed"] = "boolean"
        self.configure()
        self.feed.write_text('[{"id":"a","price":3,"listed":"false"}]')
        self.assertIs(self.sync()["rows"][0]["listed"], False)
        self.feed.write_text('[{"id":"a","price":3,"listed":"perhaps"}]')
        self.assertIn("error", self.sync())
        self.spec["fields"]["listed"] = "text"
        self.configure()
        self.assertEqual(self.sync(False)["rows"][0]["listed"], "perhaps")


class Feed(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        # A read-only MCP server exposing this feed over Streamable HTTP.
        message = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        method = message["method"]
        self.server.requests.append((method, self.headers))
        if self.path == "/busy" and method == "resources/read":
            self.send_response(503)
            self.send_header("Retry-After", "900")
            self.end_headers()
            return
        if method == "initialize":
            result = {"protocolVersion": "2025-06-18", "capabilities": {"resources": {}},
                      "serverInfo": {"name": "price-feed", "version": "1"}}
        elif (self.headers.get("Mcp-Session-Id") != "feed" or
              self.headers.get("MCP-Protocol-Version") != "2025-06-18"):
            self.send_error(400)
            return
        elif method == "notifications/initialized":
            self.send_response(202)
            self.end_headers()
            return
        elif method == "resources/read" and message["params"]["uri"] == "feed://prices":
            result = {"contents": [{"uri": "feed://prices", "text": json.dumps(self.server.payload)}]}
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Mcp-Session-Id", "feed")
        self.end_headers()
        self.wfile.write(json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": result}).encode())

    def do_GET(self):
        server = self.server
        server.requests.append((self.path, self.headers))
        url = urlsplit(self.path)
        if url.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/snapshot")
            self.end_headers()
            return
        if url.path == "/slow":
            server.release.wait(4)
        if url.path == "/limited":
            self.send_response(429)
            self.send_header("Retry-After", "600")
            self.end_headers()
            return
        if url.path == "/delta":
            token = parse_qs(url.query).get("since", [None])[0]
            if token and token != server.expected:
                self.send_error(410)
                return
        if self.headers.get("If-None-Match") == server.etag or self.headers.get("If-Modified-Since") == server.date:
            self.send_response(304)
            self.end_headers()
            return
        if url.path == "/table":
            body = (b'<meta http-equiv="refresh" content="0;url=/snapshot"><script>location="/snapshot"</script>'
                    b'<img src="/snapshot"><table><tr><th>id</th></tr><tr><td>sample</td></tr></table>')
        else:
            body = json.dumps(server.payload).encode()
        self.send_response(200)
        if server.etag:
            self.send_header("ETag", server.etag)
        self.send_header("Last-Modified", server.date)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class Remote(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        root = Path(folder.name)
        cert, key = root / "cert.pem", root / "key.pem"
        config = root / "server.cnf"
        config.write_text("[req]\ndistinguished_name=dn\nx509_extensions=ext\nprompt=no\n"
                          "[dn]\nCN=localhost\n[ext]\nsubjectAltName=IP:127.0.0.1\n"
                          "basicConstraints=critical,CA:TRUE\nsubjectKeyIdentifier=hash\n")
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                        "-days", "1", "-keyout", str(key), "-out", str(cert), "-config", str(config)],
                       check=True, capture_output=True, timeout=10)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        server = ThreadingHTTPServer(("127.0.0.1", 0), Feed)
        server.socket = context.wrap_socket(server.socket, server_side=True)
        cls.server = server
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        cls.addClassCleanup(server.server_close)
        cls.addClassCleanup(server.shutdown)
        for name, value in {"SSL_CERT_FILE": str(cert), "no_proxy": "127.0.0.1"}.items():
            if name in os.environ:
                cls.addClassCleanup(os.environ.__setitem__, name, os.environ[name])
            else:
                cls.addClassCleanup(os.environ.pop, name)
            os.environ[name] = value

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.path = self.root / "sources.json"
        self.db = self.root / "data.sqlite"
        self.url = f"https://127.0.0.1:{self.server.server_port}"
        self.server.requests = []
        self.server.etag = '"rev1"'
        self.server.date = "Wed, 21 Oct 2015 07:28:00 GMT"
        self.server.payload = {"items": [{"id": "one", "price": 1}], "next": "a+b /?"}
        self.spec = {"kind": "https", "title": "Prices", "fields": {"id": "text", "price": "number"},
                     "identity": ["id"], "key": "items", "url": self.url + "/snapshot"}
        self.registry = Registry(self.path, self.db)
        self.addCleanup(self.registry.close)

    def sync(self, refresh=True):
        self.path.write_text(json.dumps({"feed": self.spec}))
        return self.registry.fetch(["feed"], refresh)["results"]["feed"]

    def test_conditional_requests_survive_restart(self):
        first = self.sync()
        self.assertEqual(first.get("bytes"), len(json.dumps(self.server.payload).encode()), first)
        self.registry.close()
        self.registry = Registry(self.path, self.db)
        self.addCleanup(self.registry.close)
        self.assertEqual(self.sync(False), first)
        second = self.sync()
        self.assertEqual(second["mode"], "unchanged")
        self.assertEqual(second["bytes"], first["bytes"])
        self.assertEqual(second["revision"], first["revision"])
        self.assertEqual(second["requests"], 2)
        self.assertEqual(self.server.requests[-1][1]["If-None-Match"], self.server.etag)
        self.server.etag = '"rev2"'
        self.server.payload["items"] = []
        self.assertEqual(self.sync()["rows"], [])

    def test_local_change_and_trace_do_not_refetch_remote_join_input(self):
        quantities = self.root / "quantities.csv"
        quantities.write_text("id,qty\none,3\n")
        self.path.write_text(json.dumps({
            "feed": self.spec,
            "orders": {"kind": "csv", "title": "Orders", "path": str(quantities), "ttl": 0,
                       "fields": {"id": "text", "qty": "number"}},
            "totals": {"kind": "derived", "title": "Totals", "from": "orders",
                       "join": {"source": "feed", "on": {"id": "id"}},
                       "select": {"amount": {"multiply": ["orders.qty", "feed.price"]}}},
        }))
        first = self.registry.fetch(["totals", "feed"])
        self.assertEqual(first["results"]["totals"]["rows"], [{"amount": 3}])
        quantities.write_text("id,qty\none,5\n")
        second = self.registry.fetch(["totals"])
        self.assertEqual(second["results"]["totals"]["rows"], [{"amount": 5}])
        trace = self.registry.snapshot(inspect={"source": "totals", "row": 1})["trace"]
        self.assertEqual(trace["steps"][-1]["source"], "feed")
        self.assertEqual(len(self.server.requests), 1)
        validated = self.registry.fetch(["totals"], refresh=True)
        self.assertEqual(validated["catalog"]["feed"]["sync"]["mode"], "unchanged")
        self.assertEqual(validated["results"]["totals"], second["results"]["totals"])

    def test_last_modified_fallback(self):
        self.server.etag = ""
        self.sync()
        self.assertEqual(self.sync()["mode"], "unchanged")
        self.assertEqual(self.server.requests[-1][1]["If-Modified-Since"], self.server.date)

    def test_mcp_reads_only_declared_resource_and_reuses_it(self):
        self.spec.update(kind="mcp", resource="feed://prices")
        result = self.sync()
        self.assertEqual(result["rows"], self.server.payload["items"])
        self.assertEqual(self.sync(False), result)
        self.assertEqual([method for method, _ in self.server.requests],
                         ["initialize", "notifications/initialized", "resources/read"])
        self.assertEqual(result["requests"], 3)

    def test_mcp_retry_after_prevents_new_handshake_on_refresh(self):
        self.spec.update(kind="mcp", resource="feed://prices", url=self.url + "/busy")
        failed = self.sync()
        self.assertIn("503", failed["error"])
        self.assertEqual(self.sync(True), failed)
        self.assertEqual(len(self.server.requests), 3)

    def test_bearer_binding_is_host_only_and_endpoint_specific(self):
        path = self.root / "bindings.json"
        path.write_text(json.dumps({self.spec["url"]: "STUDIO_TEST_KEY"}))
        for key, value in {"STUDIO_BINDINGS": str(path), "STUDIO_TEST_KEY": "test-only-credential"}.items():
            if key in os.environ:
                self.addCleanup(os.environ.__setitem__, key, os.environ[key])
            else:
                self.addCleanup(os.environ.pop, key)
            os.environ[key] = value
        self.sync()
        self.assertEqual(self.server.requests[0][1]["Authorization"], "Bearer test-only-credential")
        self.assertNotIn("test-only-credential", json.dumps(self.registry.snapshot()))
        self.spec["url"] += "/other"
        self.sync()
        self.assertNotIn("Authorization", self.server.requests[-1][1])

    def test_cursor_reconciliation_failure_and_expiration(self):
        self.spec.update(url=self.url + "/delta?region=us",
                         delta={"param": "since", "next": "next", "deleted": "deleted"})
        first = self.sync()
        self.server.expected = "a+b /?"
        self.server.payload = {"items": [{"id": "two", "price": 2}], "next": "b", "deleted": [{"id": "one"}]}
        second = self.sync()
        self.assertEqual(second["mode"], "delta")
        self.assertEqual(second["rows"], [{"id": "two", "price": 2}])
        self.assertEqual(second["revision"], first["revision"] + 1)
        self.assertIn("region=us&since=a%2Bb+%2F%3F", self.server.requests[-1][0])
        self.server.expected = "b"
        self.server.payload = {"items": [{"id": "two", "price": 4}], "next": "c", "deleted": [{"id": "two"}]}
        bad = self.sync()
        self.assertIn("error", bad)
        self.assertEqual(bad["rows"], second["rows"])
        self.server.expected = "expired"
        self.server.payload = {"items": [{"id": "three", "price": 3}], "next": "d"}
        reset = self.sync()
        self.assertIn("since=b", self.server.requests[-2][0])
        self.assertEqual(reset["mode"], "snapshot")
        self.assertEqual(reset["rows"], self.server.payload["items"])
        self.assertEqual(reset["requests"], bad["requests"] + 2)

    def test_browser_reads_only_the_approved_response_and_revalidates(self):
        self.spec = {"kind": "browser", "title": "Table", "fields": {"id": "text"},
                     "table": 1, "url": self.url + "/table"}
        first = self.sync()
        self.assertEqual(first["rows"], [{"id": "sample"}])
        self.assertGreater(first["bytes"], 0)
        self.assertEqual(self.sync()["mode"], "unchanged")
        self.spec["url"] = self.url + "/redirect"
        self.assertIn("302", self.sync()["error"])
        self.assertEqual([path for path, _ in self.server.requests], ["/table", "/table", "/redirect"])

    def test_retry_after_caps_seconds_and_http_dates(self):
        self.assertEqual(retry_seconds("99999999"), 86400)
        self.assertEqual(retry_seconds("Thu, 01 Jan 2099 00:00:00 GMT"), 86400)
        self.assertEqual(retry_seconds("Thu, 01 Jan 1970 00:00:00 GMT"), 0)
        self.assertEqual(retry_seconds("600"), 600)

    def test_server_backoff_applies_to_manual_refresh(self):
        self.spec["url"] = self.url + "/limited"
        self.assertIn("429", self.sync()["error"])
        self.assertEqual(self.sync()["requests"], 1)
        self.assertEqual(len(self.server.requests), 1)

    def test_unchanged_snapshot_without_validators_still_downloads(self):
        self.server.etag = ""
        self.server.date = ""
        self.spec["ttl"] = 0
        first = self.sync()
        second = self.sync(False)
        self.assertEqual(second["bytes"], 2 * first["bytes"])
        self.assertEqual(second["revision"], first["revision"])
        self.assertEqual(second["mode"], "snapshot")

    def test_delta_keeps_untouched_rows_and_rejects_missing_deletions(self):
        self.spec.update(url=self.url + "/delta",
                         delta={"param": "since", "next": "next", "deleted": "deleted"})
        first = self.sync()
        self.server.expected = "a+b /?"
        self.server.payload = {"items": [{"id": "two", "price": 2}], "next": "b", "deleted": []}
        second = self.sync()
        self.assertEqual(second["rows"], first["rows"] + self.server.payload["items"])
        self.server.expected = "b"
        self.server.payload = {"items": [], "next": "c"}
        bad = self.sync()
        self.assertIn("error", bad)
        self.assertEqual(bad["rows"], second["rows"])
        self.assertEqual(bad["revision"], second["revision"])

    def test_process_coalesces_overlapping_reads_and_publishes_fast_source(self):
        self.server.release = threading.Event()
        self.path.write_text(json.dumps({"slow": dict(self.spec, url=self.url + "/slow"), "fast": self.spec}))
        script = "import sys; from pathlib import Path; from data import Registry, serve; serve(Registry(Path(sys.argv[1])), owner='studio')"
        process = subprocess.Popen([sys.executable, "-B", "-c", script, str(self.path)],
                                   cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        def message(names):
            return json.dumps({"from": "studio", "message": {"sources": names}}) + "\n"
        def read_until_fast():
            for line in process.stdout:
                results = json.loads(line)["results"]
                if "rows" in results.get("fast", {}):
                    return results
            self.fail("No fast source result")

        with process, ThreadPoolExecutor(max_workers=1) as reader:
            try:
                process.stdin.write(message(["slow"]) + message(["slow", "fast"]))
                process.stdin.flush()
                partial = reader.submit(read_until_fast).result(timeout=8)
                self.assertNotIn("rows", partial["slow"])
                self.server.release.set()
                process.stdin.close()
                process.wait(timeout=8)
                replies = [json.loads(line)["results"] for line in process.stdout]
            finally:
                self.server.release.set()
                if process.poll() is None:
                    process.kill()
        self.assertEqual(process.returncode, 0)
        self.assertEqual(replies[-1]["slow"]["rows"], replies[-1]["fast"]["rows"])
        self.assertEqual([path for path, _ in self.server.requests].count("/slow"), 1)
