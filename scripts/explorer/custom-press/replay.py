"""Replay the four saved GPUI arms with the standard library only."""
import hashlib
import json
from pathlib import Path
import re
import sys
import unittest

from cases import tests

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/custom-press"
OLD = HERE.parent / "listener-press"
ARMS = ("stock", "visible", "listener", "revised")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def read(name):
    return (RAW / f"{name}.log").read_text()


def checksums():
    files = [*HERE.glob("*.py"), *HERE.glob("*.sh"), *HERE.glob("*.rs"),
             HERE / "gpui.patch", *RAW.glob("*.log"), RAW / "summary.json",
             OLD / "listener_press.rs", OLD / "stage.py", OLD / "build.sh",
             HERE.parent / "visible-press/gpui-full.patch", HERE.parent / "presentation/clang"]
    return "".join(f"{digest(path.read_bytes())}  {path.relative_to(HERE.parent)}\n"
                   for path in sorted(files))


def matrix():
    result = {}
    for name in ARMS:
        log = read(name)
        cases = re.findall(r"^test (\w+) \.\.\. (ok|FAILED)$", log, re.M)
        match = re.search(r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; 0 ignored;", log)
        passed, failed = map(int, match.groups()[1:])
        if not cases or len(cases) != passed + failed or len(dict(cases)) != len(cases):
            raise ValueError(f"incomplete run for {name}")
        result[name] = {"passed": passed, "failed": failed,
                        "failures": sorted(k for k, v in cases if v == "FAILED")}
    return result


def names(source):
    return set(re.findall(r"#\[gpui::test\]\nfn (\w+)", source))


class Evidence(unittest.TestCase):
    def test_same_cases(self):
        summary = matrix()
        self.assertEqual(summary, json.loads((RAW / "summary.json").read_text()))
        custom = names((HERE / "custom.rs").read_text())
        original = names((OLD / "listener_press.rs").read_text())
        self.assertEqual(names(tests()), original | custom)
        self.assertEqual(len(custom), 8)
        self.assertEqual(len(original), 12)
        for arm in ARMS:
            self.assertEqual(set(re.findall(r"^test (\w+) \.\.\. ", read(arm), re.M)), names(tests()))
            self.assertEqual(summary[arm]["failed"], len(summary[arm]["failures"]))
        self.assertEqual(set(summary["listener"]["failures"]), custom)
        self.assertEqual(summary["revised"]["failures"], [])

    def test_controls(self):
        cases = names(tests())
        summary = matrix()
        stock_ok = {"stale_id_at_reused_position", "custom_hook_reads_layout_and_overrides"}
        visible_ok = stock_ok | {"button_listener", "button_fallback", "disabled_button", "moved_to_neighbor"}
        for arm, success in [("stock", stock_ok), ("visible", visible_ok)]:
            self.assertEqual(cases - set(summary[arm]["failures"]), success)
            self.assertIn('left: ["neighbor"]', read(arm))
        self.assertIn('left: None', read("listener"))
        self.assertIn('left: [[], [], [], [], [], [], []]', read("listener"))
        self.assertIn('left: [["listener"], ["listener"], ["listener"], ["listener"], [], [], ["listener"]]',
                      read("listener"))

    def test_matching_builds(self):
        link = read("link").splitlines()
        revised = read("link-revised").splitlines()
        self.assertNotEqual(link[0], revised[0])
        self.assertIn(revised[0], read("compile2"))
        self.assertEqual(link[1], revised[1])
        external = tests().replace("window.handle_a11y_action(", "window.probe_action(").replace(
            "window.a11y.debug.last_tree_update.clone().unwrap()", "window.probe_tree()")
        self.assertEqual(link[1], "listener_press.rs " + digest(external.encode()))
        self.assertIn("exit 124", read("build"))
        self.assertIn("no method named", read("compile"))

    def test_clean_patch(self):
        patch = (HERE / "gpui.patch").read_bytes()
        self.assertIn(digest(patch), read("apply"))
        self.assertIn(digest(tests().encode()), read("apply"))
        self.assertIn(digest((HERE / "press.rs").read_bytes()), read("apply"))
        for line in read("stage2").splitlines():
            self.assertIn(line, read("patch"))
            self.assertIn(line, read("apply"))
        self.assertNotIn(b"LISTENER_ARM", patch)
        self.assertNotIn(b"probe_action(", patch)
        self.assertNotIn("Diff in", read("rustfmt-workspace"))

    def test_integrity(self):
        self.assertEqual((RAW / "checksums.sha256").read_text(), checksums())
        for path in RAW.glob("*.log"):
            self.assertNotRegex(path.read_text(), r"/Users/|/private/|/var/folders/|/tmp/|\x1b")


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        (RAW / "summary.json").write_text(json.dumps(matrix(), indent=2) + "\n")
        (RAW / "checksums.sha256").write_text(checksums())
    else:
        unittest.main()

