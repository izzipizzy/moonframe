"""Validate archived test results and controls without Rust, GPUI or a display."""
import hashlib
import json
from pathlib import Path
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/listener-press"
ARMS = ("stock", "previous", "candidate")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def report():
    results = {}
    for arm in ARMS:
        log = (RAW / f"{arm}-final.log").read_text()
        match = re.search(r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; 0 ignored;", log)
        passed, failed = map(int, match.groups()[1:])
        failures = sorted(re.findall(r"^thread '([a-z_]+)' .* panicked at", log, re.M))
        assert len(failures) == failed
        results[arm] = {"passed": passed, "failed": failed, "failures": failures}
    return results


def checksums():
    inputs = [*HERE.glob("*.py"), *HERE.glob("*.sh"), HERE / "listener_press.rs",
              HERE / "gpui.patch", *RAW.glob("*.log"), RAW / "summary.json",
              HERE.parent / "visible-press/gpui-full.patch", HERE.parent / "presentation/clang"]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(inputs))


class Evidence(unittest.TestCase):
    def test_matrix(self):
        names = set(re.findall(r"#\[gpui::test\]\nfn (\w+)", (HERE / "listener_press.rs").read_text()))
        matrix = report()
        self.assertEqual(matrix, json.loads((RAW / "summary.json").read_text()))
        for arm in ARMS:
            log = (RAW / f"{arm}-final.log").read_text()
            self.assertEqual(set(re.findall(r"^test (\w+) \.\.\.", log, re.M)), names)
            self.assertEqual(matrix[arm]["passed"] + matrix[arm]["failed"], len(names))
        self.assertEqual(matrix["candidate"]["failures"], [])
        self.assertEqual(set(matrix["stock"]["failures"]), names - {"stale_id_at_reused_position"})
        self.assertEqual(set(matrix["previous"]["failures"]), {
            "disabled_link", "hidden_link_retains_focus_action", "link_fallback",
            "link_listener", "missing_bounds", "stale_listener_without_advertised_click",
            "withdrawn_click_does_not_fall_through",
        })

    def test_negative_controls(self):
        for arm in ("stock", "previous"):
            log = (RAW / f"{arm}-final.log").read_text()
            for receipt in ("orphan", "stale", "neighbor", "explicit"):
                self.assertIn(f'left: ["{receipt}"]', log)
            self.assertIn('(96.0, ["neighbor"]), (96.0, ["neighbor"])', log)
            self.assertIn('(96.0, ["explicit"]), (96.0, ["explicit"])', log)
        self.assertIn("left: 192.0", (RAW / "pilot.log").read_text())

    def test_patch_matches_tested_sections(self):
        applied = (RAW / "apply.log").read_text()
        staged = (RAW / "stage2.log").read_text()
        for line in staged.splitlines():
            if " candidate " in line:
                self.assertIn(line.split()[0] + " " + line.split()[-1], applied)
        self.assertIn(digest(HERE / "listener_press.rs"), applied)
        self.assertIn(digest(HERE / "gpui.patch"), (RAW / "patch.log").read_text())
        external = (HERE / "listener_press.rs").read_text().replace(
            "window.handle_a11y_action(", "window.probe_action("
        ).replace("window.a11y.debug.last_tree_update.clone().unwrap()", "window.probe_tree()")
        self.assertIn(hashlib.sha256(external.encode()).hexdigest(), (RAW / "link4.log").read_text())

    def test_integrity(self):
        self.assertEqual(checksums(), (RAW / "checksums.sha256").read_text())


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        (RAW / "summary.json").write_text(json.dumps(report(), indent=2) + "\n")
        (RAW / "checksums.sha256").write_text(checksums())
    else:
        unittest.main()

