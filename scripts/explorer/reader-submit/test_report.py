"""Corrupt real records to exercise identity and timing checks without a VM."""
import copy
import csv
import io
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, batches, link, records, regenerate
from metal import decode


class Submission(unittest.TestCase):
    def setUp(self):
        self.event = records(RAW, "first")[0]
        rows = link("first", self.event)[0]
        self.index = next(i for i,row in enumerate(rows) if i >= 4 and row[23] != "")
        self.number = rows[self.index][21]

    def test_csv_ticks_and_decomposition(self):
        tables = regenerate(RAW)
        for name, text in tables.items():
            self.assertEqual(text, (RAW/name).read_text())
        samples = list(csv.DictReader(io.StringIO(tables["samples.csv"])))
        self.assertEqual(len(samples), 16*28)
        lookup = {(s["host"],int(s["launch"]),int(s["draw"])):s for s in samples}
        for batch in ("first", "second"):
            for e in records(RAW, batch):
                numerator, denominator = e["ready"][:2]
                commits = {seq: tick for op,seq,tick,_,_ in e["metal"] if op=="commit"}
                for i,(receipt, reads) in enumerate(e["clicks"],1):
                    row = lookup[e["host"], e["launch"], i]
                    if not row["commit_us"]:
                        self.assertFalse(row["post_commit_us"])
                        continue
                    seq = decode(e["tags"][i])
                    self.assertEqual(int(row["sequence"]),seq)
                    tick = commits[seq]
                    for key, delta in [("read_commit_us",tick-reads[0][11]),
                                       ("post_commit_us",tick-receipt[2]),
                                       ("commit_marker_us",receipt[4]-tick),
                                       ("commit_callback_us",receipt[6]-tick)]:
                        self.assertAlmostEqual(float(row[key]),delta*numerator/denominator/1000)
        for row in csv.DictReader(io.StringIO(tables["deltas.csv"])):
            self.assertAlmostEqual(float(row["total_us"]),
                                   float(row["post_commit_us"])+float(row["commit_marker_us"]))
            self.assertAlmostEqual(float(row["post_commit_us"]),
                                   float(row["post_end_us"])+float(row["read_commit_us"]))
            self.assertEqual(abs(int(row["a_draw"])-int(row["b_draw"])),2)

    def test_intervening_commits(self):
        windows = list(csv.DictReader(io.StringIO(regenerate(RAW)["intervening.csv"])))
        self.assertEqual(len(windows), 16 * 27)
        for batch in ("first", "second"):
            for event in records(RAW, batch):
                ticks = {seq: t for k, seq, t, _, _ in event["metal"] if k == "commit"}
                group = [s for s in windows if s["host"] == event["host"]
                         and int(s["launch"]) == event["launch"]]
                for row, (receipt, logs) in zip(group, event["clicks"], strict=True):
                    if not row["end_to_tag"]:
                        self.assertFalse(row["post_to_end"])
                        continue
                    end = logs[0][11]
                    commit = ticks[int(row["sequence"])]
                    earlier = [t for t in ticks.values() if receipt[2] <= t < commit]
                    self.assertEqual(int(row["post_to_end"]), sum(t < end for t in earlier))
                    self.assertEqual(int(row["end_to_tag"]), sum(t >= end for t in earlier))

    def test_reject_tag_damage_and_reuse(self):
        for field in range(4):
            with self.subTest(field=field):
                e = copy.deepcopy(self.event)
                e["tags"][self.index][field] ^= (1 if not field else 1024)
                with self.assertRaises(AssertionError):
                    link("first",e)
        e = copy.deepcopy(self.event)
        e["tags"][self.index+1] = e["tags"][self.index]
        with self.assertRaises(AssertionError):
            link("first",e)

    def test_reject_bad_command(self):
        for kind, field, bad in [("commit",2,0), ("commit",3,10**18), ("commit",4,1),
                                 ("request",2,1), ("direct",2,1), ("complete",3,5),
                                 ("complete",4,0), ("acquire",4,0)]:
            with self.subTest(kind=kind,field=field):
                e = copy.deepcopy(self.event)
                item, = [v for v in e["metal"] if v[:2]==[kind,self.number]]
                item[field] = bad
                with self.assertRaises(AssertionError):
                    link("first",e)
        e = copy.deepcopy(self.event)
        e["metal"].append(e["metal"][0])
        e["metal_lines"] += 1
        with self.assertRaises(AssertionError):
            link("first",e)

    def test_missing_links_do_not_borrow_times(self):
        intact = link("first",self.event)[2]
        for kind in ("tag","commit","complete"):
            with self.subTest(kind=kind):
                e = copy.deepcopy(self.event)
                if kind=="tag":
                    e["tags"][self.index] = [0]*4
                else:
                    e["metal"] = [v for v in e["metal"] if v[:2] != [kind,self.number]]
                    e["metal_lines"] -= 1
                rows, _, coverage = link("first",e)
                self.assertTrue(all(x=="" for x in rows[self.index][23:]))
                self.assertEqual(coverage[14], intact[14]+1)
                self.assertEqual(coverage[15], intact[15]+1)
        control = records(RAW,"control")[0]
        control["tags"][self.index] = self.event["tags"][self.index]
        with self.assertRaises(AssertionError):
            link("control",control)

    def test_reject_wrong_arm_state_or_clock(self):
        for field in (0,1,2,3,4,5,7,8,11,12):
            with self.subTest(field=field):
                e = copy.deepcopy(self.event)
                log = e["clicks"][self.index-1][1][0]
                log[field] = -1
                e["all"][self.index+1] = log
                with self.assertRaises(AssertionError):
                    link("first",e)
        e = copy.deepcopy(self.event)
        e["clicks"][self.index-1][0][5] = 3
        with self.assertRaises(AssertionError):
            link("first",e)

    def test_standalone_zip(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root/"kit.zip","w") as z:
                for directory in (HERE,RAW):
                    for path in directory.iterdir():
                        if path.is_file():
                            z.write(path,path.relative_to(HERE.parent))
            with ZipFile(root/"kit.zip") as z:
                z.extractall(root)
            command = [sys.executable,"-IB","reader-submit/report.py"]
            subprocess.run(command,cwd=root,check=True,timeout=15)
            inputs = [name+".jsonl" for name in batches(RAW)]
            for pattern in ("payload*.sha256", "sources*.json.gz"):
                inputs.extend(path.name for path in RAW.glob(pattern))
            for name in [*regenerate(RAW), *inputs]:
                with self.subTest(file=name):
                    path = root/"raw/reader-submit"/name
                    data = path.read_bytes()
                    path.write_bytes(data[1:])
                    result = subprocess.run(command,cwd=root,capture_output=True,timeout=15)
                    self.assertNotEqual(result.returncode,0)
                    path.write_bytes(data)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
