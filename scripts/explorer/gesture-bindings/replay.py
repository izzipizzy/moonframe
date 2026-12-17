"""Check both GPUI matrices and reconstruct the final CSV without a Rust toolchain."""
import csv
import hashlib
import io
from pathlib import Path
import re
import sys
import unittest

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
CSV = RAW / "samples.csv"
CHECKS = RAW / "checksums.sha256"
ARMS = ("stock", "prior", "revised")
COLUMNS = "arm case input down middle up expected observed passed".split()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest():
    paths = [p for root in (HERE, RAW) for p in root.iterdir()
             if p.suffix in {".log", ".rs", ".py", ".patch", ".csv"}]
    return "".join(f"{digest(p)}  {p.relative_to(HERE.parent)}\n" for p in sorted(paths))


def log(name):
    return (RAW / (name + ".log")).read_text()


def hashes(name):
    return dict(re.findall(r"^(\S+) ([a-f0-9]{64})$", log(name), re.M))


def fixture(path):
    rows = re.findall(r"case!\(\s*(\w+),([^)]*)\);", path.read_text())
    return {name: re.findall(r'"([^"]+)"', fields) for name, fields in rows}


def samples(name):
    return [line.split() for line in re.findall(r"BIND ([^\n]+)", log(name))]


def report():
    text = io.StringIO()
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(COLUMNS)
    for arm in ARMS:
        source = "clean" if arm == "stock" else arm
        for row in sorted(samples(source + "-final")):
            writer.writerow([arm, *row, int(row[-1] == row[-2])])
    return text.getvalue().encode()


class Replay(unittest.TestCase):
    def check_suite(self, name, cases):
        rows = samples(name)
        self.assertEqual(len(rows), len(cases))
        self.assertEqual({row[0]: row[1:-1] for row in rows}, cases)
        failed = {row[0] for row in rows if row[-1] != row[-2]}
        self.assertEqual(set(re.findall(r"^    (\w+)$", log(name), re.M)), failed)
        status = "FAILED" if failed else "ok"
        self.assertIn(f"test result: {status}. {len(rows)-len(failed)} passed; "
                      f"{len(failed)} failed; 0 ignored; 0 measured; 0 filtered out", log(name))
        return failed

    def test_original_trials(self):
        cases = fixture(RAW / "first-bindings.rs")
        self.assertEqual(len(cases), 38)
        for name, count in zip(ARMS, (21, 17, 0)):
            self.assertEqual(len(self.check_suite(name, cases)), count)
            self.assertEqual(hashes("link-" + name)["bindings.rs"], digest(RAW / "first-bindings.rs"))
        self.assertEqual(hashes("stage-revised")["gpui.patch"], digest(RAW / "first-gpui.patch"))

    def test_clean_control(self):
        clean = hashes("stage-clean")
        self.assertEqual(clean["stock"], hashes("stage-final")["stock"])
        self.assertEqual(clean["stock"], clean["cached"])
        self.assertEqual(sorted(samples("clean-final")), sorted(samples("stock-final")))
        self.assertEqual(len(self.check_suite("clean-final", fixture(HERE / "bindings.rs"))), 25)
        linked = hashes("link-clean-final")
        self.assertEqual(linked["bindings.rs"], digest(HERE / "bindings.rs"))
        lib, = [key for key in linked if key.startswith("libgpui-")]
        self.assertEqual(linked[lib], hashes("compile-clean")[lib])
        self.assertNotEqual(linked[lib], hashes("link-stock-final")[lib])

    def test_expanded_trials(self):
        cases = fixture(HERE / "bindings.rs")
        self.assertEqual(len(cases), 46)
        self.assertTrue(fixture(RAW / "first-bindings.rs").items() <= cases.items())
        failures = {a: self.check_suite(a + "-final", cases) for a in (*ARMS, "initial")}
        self.assertEqual(failures["revised"], set())
        self.assertEqual(failures["initial"], {"other_repeat_cancels", "modified_repeat_cancels"})
        earlier = {row[0] for row in samples("prior") if row[-1] != row[-2]}
        self.assertEqual(failures["prior"], earlier | {
            "repeat_after_refocus", "repeat_without_first_down",
            "other_repeat_cannot_arm", "other_repeat_cancels",
        })
        self.assertEqual(failures["stock"], failures["prior"] | {
            "primary_removed", "keyboard_removed", "aux_removed", "drag_removed",
        })

    def test_controls(self):
        for arm in (*ARMS, "initial"):
            actual = {row[0]: row[-1] for row in samples(arm + "-final")}
            for name in ("active_replaced", "active_removed", "active_mixed", "active_to_inert"):
                self.assertEqual(actual[name], "drag-old+drop-old")
            for name in ("focus_lost", "focus_returned"):
                self.assertEqual(actual[name], "none")
            for family, receipt in (("primary", "click-new"), ("keyboard", "click-new"),
                                    ("aux", "aux-new"), ("drag", "drag-new+drop-new")):
                for suffix in ("kept", "replace"):
                    self.assertEqual(actual[family + "_" + suffix], receipt)
            self.assertEqual(actual["repeat_kept"], "click-new")

    def test_changed_input(self):
        for arm in ARMS:
            actual = {row[0]: row[-1] for row in samples(arm + "-final")}
            revised = arm == "revised"
            self.assertEqual(actual["drag_to_click"], "none" if revised else "click-new")
            self.assertEqual(actual["click_to_drag"], "none" if revised else "drag-new+drop-new")
            self.assertEqual(actual["aux_gap_drag"], "none" if revised else "aux-new")
            self.assertEqual(actual["mismatched_mouse"], "matching-up+aux-new" if revised
                             else "aux-new+matching-up")

    def test_patch_and_builds(self):
        stage = hashes("stage-final")
        self.assertEqual(stage["stock"], hashes("stage-revised")["stock"])
        self.assertEqual(stage["prior"], hashes("stage-prior")["src/elements/div.rs"])
        self.assertEqual(len({stage[a] for a in ARMS}), len(ARMS))
        for name in ("bindings.rs", "gpui.patch"):
            self.assertEqual(stage[name], digest(HERE / name))
        patch = (HERE / "gpui.patch").read_text()
        self.assertEqual(re.findall(r"^\+\+\+ b/(.+)$", patch, re.M),
                         ["src/elements/div.rs", "src/elements/div/bindings.rs"])
        added = patch.split("+++ b/src/elements/div/bindings.rs\n")[1].splitlines(True)[1:]
        self.assertTrue(all(line.startswith("+") for line in added))
        self.assertEqual("".join(line[1:] for line in added), (HERE / "bindings.rs").read_text())
        libraries, binaries = set(), set()
        for arm in (*ARMS, "initial"):
            linked = hashes(f"link-{arm}-final")
            self.assertEqual(linked["bindings.rs"], stage["bindings.rs"])
            lib, = [name for name in linked if name.startswith("libgpui-")]
            source = {"prior": "compile-prior", "initial": "compile-revised",
                      "stock": "link-stock", "revised": "compile-final"}[arm]
            self.assertEqual(linked[lib], hashes(source)[lib])
            libraries.add(linked[lib])
            binaries.add(linked[arm + "-tests"])
        self.assertEqual(len(libraries), 4)
        self.assertEqual(len(binaries), 4)

    def test_rebuilt_csv(self):
        self.assertEqual(report(), CSV.read_bytes())

    def test_manifest(self):
        self.assertEqual(manifest(), CHECKS.read_text())


if __name__ == "__main__":
    if sys.argv[1:] == ["--record"]:
        CSV.write_bytes(report())
        CHECKS.write_text(manifest())
    else:
        unittest.main()
