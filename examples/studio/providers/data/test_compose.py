"""Composition against real files and the same persistent store Studio uses."""

import json
import tempfile
import unittest
from pathlib import Path

from data import ROOT, Registry
from moondata.provider import catalog, collect


class Composition(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.path = self.root / "sources.json"
        self.rates = self.root / "rates.json"
        self.usage = self.root / "usage.csv"
        self.usage.write_text("day,model,requests,cost\nMon,A,5,12\nTue,B,2,10\n")
        self.prices = [{"model": "B", "rate": 3}, {"model": "A", "rate": 2}]
        self.rates.write_text(json.dumps(self.prices))
        self.specs = json.loads((ROOT / "sources.json").read_text())
        self.specs["rates"]["path"] = str(self.rates)
        self.specs["usage"]["path"] = str(self.usage)
        self.specs["counts"] = {
            "title": "Requests", "kind": "derived", "from": "usage",
            "select": {"model": "usage.model", "requests": "usage.requests"},
        }
        self.configure()
        self.registry = self.open()

    def configure(self):
        # Definitions can refer to other datasets in any order.
        self.path.write_text(json.dumps(dict(reversed(self.specs.items()))))

    def open(self):
        registry = Registry(self.path, self.root / "store.sqlite")
        self.addCleanup(registry.close)
        return registry

    def sync(self, *names, refresh=True):
        return self.registry.fetch(names or ["comparison"], refresh)["results"]

    def trace(self, row=1, revision=1):
        return self.registry.snapshot(inspect={"source": "comparison", "row": row, "revision": revision})["trace"]

    def test_shared_inputs_and_persistent_row_trace(self):
        jobs = self.registry.request(["quotes", "usage", "comparison", "counts"])
        self.assertEqual(set(jobs), {"usage", "rates"})
        result = self.sync()["comparison"]
        self.assertEqual([r["savings"] for r in result["rows"]], [2, 4])
        self.assertEqual(set(self.registry.snapshot()["results"]), {"comparison"})
        self.registry.close()
        self.registry = self.open()
        self.assertEqual(self.registry.request(["comparison"]), {})
        self.usage.unlink()
        self.rates.unlink()
        changes = self.registry.store.db.total_changes
        steps = self.trace()["steps"]
        self.assertEqual(self.registry.store.db.total_changes, changes)
        self.assertEqual([s["source"] for s in steps], ["comparison", "quotes", "usage", "rates"])
        self.assertEqual(steps[-1]["row"], 2)
        self.assertEqual(steps[-1]["values"]["rate"], 2)
        self.assertEqual(steps[1]["formulas"]["quoted"], "multiply(usage.requests, rates.rate)")
        self.assertIn("error", self.trace(0))
        self.assertIn("error", self.trace(3))
        self.assertIn("error", self.trace(revision=999))

    def test_selective_recomputation_and_unchanged_output_boundary(self):
        names = ["counts", "quotes", "comparison"]
        first = self.sync(*names)
        db = self.registry.store.db
        changes = db.total_changes
        self.assertEqual(self.sync(*names), first)
        # A full refresh checks both inputs but writes no derived checkpoints.
        self.assertEqual(db.total_changes - changes, 2)
        self.rates.write_text(json.dumps(self.prices[::-1]))
        reordered = self.sync(*names)
        self.assertEqual(reordered["quotes"]["revision"], first["quotes"]["revision"])
        self.assertEqual(reordered["comparison"], first["comparison"])
        self.assertEqual(self.trace()["steps"][-1]["row"], 1)
        self.prices[1]["rate"] = 1
        self.rates.write_text(json.dumps(self.prices))
        changed = self.sync(*names)
        self.assertEqual(changed["counts"], first["counts"])
        self.assertEqual(changed["comparison"]["rows"][0]["savings"], 7)
        self.assertEqual(changed["comparison"]["revision"], 2)
        self.assertIn("error", self.trace())

    def test_inactive_dependents_wait_until_requested(self):
        first = self.sync()["comparison"]
        self.prices[1]["rate"] = 1
        self.rates.write_text(json.dumps(self.prices))
        self.sync("rates")
        items = self.registry.snapshot()["catalog"]
        self.assertTrue(items["quotes"]["sync"]["outdated"])
        self.assertTrue(items["comparison"]["sync"]["outdated"])
        self.assertEqual(items["quotes"]["sync"]["revision"], 1)
        refreshed = self.sync(refresh=False)["comparison"]
        self.assertGreater(refreshed["revision"], first["revision"])

    def test_failed_input_retains_previous_result_without_mixing_versions(self):
        first = self.sync()["comparison"]
        self.rates.unlink()
        self.usage.write_text("day,model,requests,cost\nMon,A,8,20\n")
        failed = self.sync()["comparison"]
        self.assertIn("rates", failed["error"])
        self.assertEqual(first["rows"], failed["rows"])
        self.assertIn("error", self.trace())
        self.rates.write_text(json.dumps(self.prices))
        recovered = self.sync()["comparison"]
        self.assertNotIn("error", recovered)
        self.assertEqual(recovered["rows"][0]["savings"], 4)

    def test_pending_inputs_do_not_publish_a_partial_join(self):
        first = self.sync()["comparison"]
        self.usage.write_text("day,model,requests,cost\nMon,A,9,21\n")
        jobs = self.registry.request(["comparison"], refresh=True)
        job = jobs["usage"]
        self.registry.store.apply("usage", *job, collect(*job))
        partial = self.registry.snapshot(pending={"rates"})["results"]["comparison"]
        self.assertTrue(partial["updating"])
        self.assertEqual(partial["rows"], first["rows"])
        job = jobs["rates"]
        self.registry.store.apply("rates", *job, collect(*job))
        self.assertEqual(self.registry.snapshot()["results"]["comparison"]["rows"][0]["savings"], 3)

    def test_join_policies_and_null_propagation(self):
        self.rates.write_text(json.dumps(self.prices[:1]))
        self.assertIn("No rates match", self.sync()["comparison"]["error"])
        self.specs["quotes"]["join"]["how"] = "inner"
        self.configure()
        inner = self.sync()["comparison"]
        self.assertEqual([row["model"] for row in inner["rows"]], ["B"])
        self.assertEqual(self.trace()["steps"][2]["row"], 2)
        self.specs["quotes"]["join"]["how"] = "left"
        self.configure()
        left = self.sync()["comparison"]
        self.assertNotIn("savings", left["rows"][0])
        self.assertEqual(self.trace()["steps"][1]["unmatched"], "rates")

    def test_ambiguous_join_cannot_inflate_totals(self):
        del self.specs["rates"]["identity"]
        self.configure()
        self.rates.write_text(json.dumps(self.prices + [self.prices[0]]))
        self.assertIn("Duplicate join key", self.sync()["comparison"]["error"])

    def test_replacing_source_invalidates_even_at_same_revision(self):
        self.sync()
        self.specs["rates"]["path"] = str(self.root / "not-found.json")
        self.configure()
        self.assertNotIn("rows", self.sync()["comparison"])
        self.specs["rates"]["path"] = str(self.rates)
        self.configure()
        self.assertEqual(self.sync()["comparison"]["revision"], 1)

    def test_arithmetic_errors_keep_last_good_output(self):
        self.specs["quotes"]["select"]["quoted"] = {"divide": ["usage.cost", "rates.rate"]}
        self.configure()
        first = self.sync()["comparison"]
        self.prices[0]["rate"] = 0
        self.rates.write_text(json.dumps(self.prices))
        failed = self.sync()["comparison"]
        self.assertIn("Division by zero", failed["error"])
        self.assertEqual(failed["rows"], first["rows"])
        self.prices[0]["rate"] = 5
        self.rates.write_text(json.dumps(self.prices))
        self.assertNotIn("error", self.sync()["comparison"])

    def test_bad_graphs_rejected_before_acquisition(self):
        for update in [
            {"from": "missing"}, {"from": "comparison"}, {"select": {"a": "usage.unknown"}},
            {"select": {"bad": {"multiply": ["usage.day", "rates.rate"]}}},
            {"select": {"bad": {"eval": ["usage.cost", "rates.rate"]}}},
            {"join": {"source": "rates", "on": {"day": "rate"}}},
            {"join": {"source": "rates", "on": {}}},
        ]:
            bad = dict(self.specs, quotes=dict(self.specs["quotes"], **update))
            self.path.write_text(json.dumps(bad))
            with self.subTest(update=update), self.assertRaises(ValueError):
                catalog(self.path)
