"""Connector permissions, persistent local inference state and export policy."""

import json
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Queue

from data import ROOT, Registry
from moondata import connectors, reviews
from moondata.provider import validate_catalog
from moondata.store import digest


class StudioFeatures(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.path = self.root / "sources.json"
        self.path.write_text("{}")
        self.feed = self.root / "feed.json"
        self.rows = json.loads((ROOT / "listings.json").read_text())
        self.feed.write_text(json.dumps(self.rows))
        self.spec = json.loads((ROOT / "sources.json").read_text())["listings"]
        self.spec["path"] = str(self.feed)
        self.registry = self.open()

    def open(self):
        registry = Registry(self.path, self.root / "sources.sqlite")
        self.addCleanup(registry.close)
        return registry

    def install(self):
        self.registry.manage({"install": json.dumps({"cameras": self.spec})})
        return self.registry.packages.items["cameras"]["fingerprint"]

    def grant(self, fingerprint, allow=True):
        self.registry.manage({"grant": "cameras", "fingerprint": fingerprint, "allow": allow})

    def test_manifest_permissions_and_cache_lifetime(self):
        fingerprint = self.install()
        self.assertNotIn("cameras", self.registry.fetch(["cameras"])["catalog"])
        self.grant(fingerprint)
        self.assertEqual(self.open().fetch(["cameras"])["results"]["cameras"]["rows"][0]["listing"], "Harbor")
        self.grant(fingerprint, False)
        self.assertNotIn("cameras", self.registry.snapshot()["catalog"])
        self.assertFalse(self.registry.store.db.execute("SELECT 1 FROM records").fetchone())
        self.grant(fingerprint)
        self.spec["path"] = str(self.root / "other.json")
        (self.root / "connectors/cameras.json").write_text(json.dumps(self.spec))
        self.assertNotIn("cameras", self.registry.fetch([])["catalog"])
        self.grant(fingerprint)
        self.assertIn("changed", self.registry.notice)
        self.assertNotIn("cameras", self.registry.snapshot()["catalog"])

    def test_revoke_then_delete_retires_dependent_boards_across_restart(self):
        fingerprint = self.install()
        self.grant(fingerprint)
        other = dict(self.spec)
        del other["review"]
        self.path.write_text(json.dumps({
            "other": other,
            "joined": {"kind": "derived", "title": "Join", "from": "other",
                       "join": {"source": "cameras", "on": {"listing": "listing"}},
                       "select": {"price": "cameras.price"}},
            "summary": {"kind": "derived", "title": "Summary", "from": "joined",
                        "select": {"price": "joined.price"}},
        }))
        self.assertTrue(self.registry.fetch(["summary"])["results"]["summary"]["rows"])
        self.grant(fingerprint, False)
        (self.root / "connectors/cameras.json").unlink()
        reopened = self.open()
        payload = reopened.fetch(["other"])
        self.assertEqual(set(payload["catalog"]), {"other"})
        self.assertTrue(payload["results"]["other"]["rows"])
        self.assertEqual(reopened.store.db.execute("SELECT name FROM sources").fetchall(), [("other",)])

    def test_deleted_grant_does_not_reactivate_on_reinstallation(self):
        self.grant(self.install())
        (self.root / "connectors/cameras.json").unlink()
        self.assertNotIn("cameras", self.registry.fetch([])["catalog"])
        self.install()
        self.assertFalse(self.registry.packages.items["cameras"]["allowed"])

    def test_grants_from_the_old_message_handler_are_not_trusted(self):
        self.install()
        with self.registry.store.db as db:
            db.execute("INSERT OR REPLACE INTO grants VALUES (?, ?)", ("cameras", digest(self.spec)))
        reopened = self.open().fetch(["cameras"])
        self.assertFalse(reopened["packages"]["cameras"]["allowed"])
        self.assertNotIn("cameras", reopened["catalog"])

    def test_reject_commands_disguised_targets_and_external_headers(self):
        for extra in ({"command": "anything"}, {"url": "https://example.org"}, {"headers": {}},
                      {"kind": "browser", "url": "http://example.org", "table": 1}, {"path": "relative"}):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                connectors.validate(dict(self.spec, **extra))
        for url in ["file:///tmp/table", "https://user:pwd@example.org", "https://host/\n"]:
            with self.assertRaises(ValueError):
                connectors.endpoint(url)

    def test_rendered_table(self):
        table = "<table><tr><th>Name</th></tr><tr><td><b>A &amp; B</b></td></tr></table>"
        self.assertEqual(connectors.table_rows("<table></table>" + table, 2, ["Name"]), [{"Name": "A & B"}])
        with self.assertRaises(ValueError):
            connectors.table_rows(table, 1, ["Missing"])
        with self.assertRaises(ValueError):
            connectors.table_rows(table.replace("</td>", "</td><td>extra</td>"), 1, ["Name"])

    def configure(self):
        self.path.write_text(json.dumps({"cameras": self.spec}))
        self.registry.fetch(["cameras"])
        info, jobs = self.registry.review_jobs["cameras"]
        self.assertFalse(info["allowed"])
        self.registry.reviews.authorize("cameras", info, {"action": "allow", "grant": info["grant"]})
        return next(iter(jobs.values()))

    def save(self, job):
        answer = reviews.validate_answer({"verdict": "keep", "reason": "Included", "evidence": "charger"},
                                         job["record"])
        self.registry.reviews.save(job, answer)

    def test_cache_uses_selected_inputs_and_policy(self):
        job = self.configure()
        self.assertEqual(set(job["record"]), {"listing", "description"})
        self.save(job)
        result = self.registry.snapshot()["results"]["cameras"]
        self.assertEqual(result["review"]["pending"], 2)
        self.assertEqual(result["rows"][0]["$review"], "keep")
        self.assertNotIn("$review", result["rows"][-1])
        trace = self.registry.snapshot(inspect={"source": "cameras", "row": 1})["trace"]["steps"][0]
        self.assertEqual(trace["review"]["verdict"], "keep")
        self.assertNotIn("$review", trace["values"])
        self.rows[0]["price"] += 1
        self.feed.write_text(json.dumps(self.rows))
        fresh = self.open()
        result = fresh.fetch(["cameras"], True)["results"]["cameras"]
        self.assertTrue(result["review"]["allowed"])
        self.assertEqual(result["review"]["pending"], 2)
        self.rows[0]["description"] = "Sold"
        self.feed.write_text(json.dumps(self.rows))
        result = fresh.fetch(["cameras"], True)["results"]["cameras"]
        self.assertEqual(result["review"]["pending"], 3)
        self.spec["review"]["prompt"] = "A different policy"
        self.configure()
        self.assertFalse(self.registry.store.db.execute("SELECT 1 FROM assessments").fetchone())

    def test_every_sync_only_reuses_same_snapshot(self):
        self.spec["review"]["mode"] = "every_sync"
        self.save(self.configure())
        def pending(refresh):
            return self.registry.fetch(["cameras"], refresh)["results"]["cameras"]["review"]["pending"]
        self.assertEqual(pending(False), 2)
        self.assertEqual(pending(True), 3)

    def test_export_needs_current_approval_and_revocation_discards_late_answers(self):
        self.save(self.configure())
        self.registry.snapshot()
        info, jobs = self.registry.review_jobs["cameras"]
        job = next(iter(jobs.values()))
        engine = self.registry.reviews
        self.assertEqual(list(engine.approved(jobs)), [])
        engine.decide(job, "approve")
        self.assertEqual(next(engine.approved(jobs))["decision"], "keep")
        engine.decide(job, "skip")
        self.assertEqual(list(engine.approved(jobs)), [])
        engine.decide(job, "approve")
        self.assertEqual(next(engine.approved(jobs))["decision"], "skip")
        engine.decide(job, "withdraw")
        self.assertEqual(list(engine.approved(jobs)), [])
        engine.decide(job, "approve")
        self.save(job)
        self.assertEqual(list(engine.approved(jobs)), [])
        engine.authorize("cameras", info, {"action": "revoke", "grant": info["grant"]})
        self.save(job)
        self.assertFalse(self.registry.store.db.execute("SELECT 1 FROM assessments").fetchone())

    def test_failed_recheck_clears_export_before_any_model_work(self):
        self.save(self.configure())
        self.registry.snapshot()
        info, jobs = self.registry.review_jobs["cameras"]
        job = next(iter(jobs.values()))
        engine = self.registry.reviews
        engine.decide(job, "approve")
        self.assertTrue(list(engine.approved(jobs)))
        for _ in range(info["daily"]):
            engine.reserve("cameras", info["daily"])
        with ThreadPoolExecutor(max_workers=1) as pool:
            assistant = reviews.Assistant(self.registry, pool, Queue())
            assistant.handle({"name": "cameras", "key": job["key"], "action": "rerun"})
            self.assertTrue(assistant.failure)
            self.assertIsNone(assistant.future)
        self.assertEqual(list(self.open().reviews.approved(jobs)), [])

    def test_budget_survives_restart_and_includes_drafts(self):
        self.registry.reviews.reserve("@draft", 1)
        engine = self.open().reviews
        with self.assertRaises(ValueError):
            engine.reserve("@draft", 1)
        for _ in range(reviews.DAILY - 1):
            engine.reserve("cameras", reviews.DAILY)
        with self.assertRaises(ValueError):
            self.registry.reviews.reserve("other", 1)

    def test_reject_invalid_policy_and_unverified_evidence(self):
        for invalid in ({"daily": True}, {"daily": 0}, {"fields": ["undeclared"]},
                        {"where": {"other": True}}, {"mode": "always"}, {"shell": "command"}):
            policy = dict(self.spec["review"], **invalid)
            with self.subTest(policy=policy), self.assertRaises(ValueError):
                validate_catalog({"cameras": dict(self.spec, review=policy)})
        answer = {"verdict": "keep", "reason": "Included", "evidence": "invented"}
        self.assertEqual(reviews.validate_answer(answer, self.rows[0])["verdict"], "check")

    def test_large_review_set_does_not_trigger_partial_evaluation(self):
        self.feed.write_text(json.dumps([dict(self.rows[0], listing=str(i)) for i in range(25)]))
        self.path.write_text(json.dumps({"cameras": self.spec}))
        result = self.registry.fetch(["cameras"])["results"]["cameras"]
        self.assertIn("24", result["review"]["error"])
        self.assertFalse(self.registry.review_jobs["cameras"][1])
        self.assertEqual(len(result["rows"]), 25)
