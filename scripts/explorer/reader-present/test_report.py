"""No windows, hardware or injected presentation timestamps. Mutate real records only."""
import csv
from copy import deepcopy
import gzip
from io import StringIO
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HERE, RAW, manifest, regenerate, series
from receipts import buffers, checked, decode, link


def control():
    items = []
    for line in (RAW/"detached.trace").read_text().splitlines():
        _,tag,*rest = line.split()
        items.append([tag,*map(int,rest)])
    return items


class Present(unittest.TestCase):
    def test_reconstruct(self):
        manifest(RAW)
        tables = regenerate(RAW)
        for name,body in tables.items():
            self.assertEqual((RAW/name).read_bytes(),body.encode())
        def rows(key):
            return list(csv.DictReader(StringIO(tables[key+".csv"])))

        self.assertEqual(len(rows("historical")),216)
        self.assertEqual([int(r["draw"]) for r in rows("detached")], list(range(12))*2)
        if "initial-states.csv" in tables:
            initial = rows("initial-states")
            self.assertEqual(len(initial),23)
            self.assertTrue(all(r["batch"]=="first-pilot" for r in initial))
        if "pairs.csv" in tables:
            self.assertEqual(len(rows("pairs")),32)
            self.assertEqual(len(rows("samples")),120)
            for pair in rows("pairs"):
                gpui,rune = sorted([row for row in rows("samples") if row["launch"] == pair["launch"]
                                   and row["draw"] == pair["draw"]],key=lambda row:row["host"])
                self.assertEqual((gpui["arm"],gpui["selected"]),(rune["arm"],rune["selected"]))
                self.assertGreaterEqual(int(pair["draw"]),4)
                self.assertAlmostEqual(float(pair["rune_minus_gpui_us"]),
                                       float(rune["read_commit_us"])-float(gpui["read_commit_us"]))
                self.assertFalse(pair["present_delta_us"])
            for row in rows("samples"):
                self.assertEqual(int(row["draw"])%2+1,int(row["selected"]))
                if row["status"] != "positive":
                    self.assertFalse(row["view_present_us"])
                else:
                    self.assertEqual((int(row["presented_ns"])-int(row["view_ns"]))/1000,
                                     float(row["view_present_us"]))

    def test_code_damage(self):
        count = 0
        for op,seq,_,word,location in control():
            if op != "code":
                continue
            self.assertEqual(decode(word,location),(seq-1)%12)
            for bit in range(36):
                with self.assertRaises(AssertionError):
                    decode(word^(1<<bit),location)
            with self.assertRaises(AssertionError):
                decode(word,0)
            count += 1
        self.assertEqual(count,24)

    def test_drawable_receipts(self):
        for kind,idx in [("shown",3),("direct",3),("request",3),("complete",3),
                         ("code",2),("commit",3),("calibrate",3)]:
            with self.subTest(kind=kind):
                data = control()
                item = next(e for e in data if e[0]==kind)
                item[idx] += 100 if kind != "calibrate" else 1000000000
                if kind=="commit":
                    item[idx] = 0
                with self.assertRaises(AssertionError):
                    buffers(data,True)
        evidence = control()
        with self.assertRaises(AssertionError):
            buffers(evidence+[evidence[-1]],True)
        filtered = [e for e in evidence if e[:2]!=["shown",1]]
        rows = buffers(filtered,True)[2]
        self.assertEqual(rows[0][5:8],["","","missing"])
        self.assertEqual(rows[1][6:8],[0,"zero"])

    def test_previous_live_state(self):
        raw = gzip.decompress((RAW/"historical.jsonl.gz").read_bytes())
        hosts = set()
        for trial in map(json.loads,raw.splitlines()):
            num,den = trial["ready"][:2]
            views = trial["all"]
            self.assertEqual(len(checked(views,trial["first"],num,den,1397)),28)
            for i in (0,1,2,3,4,5,7,11):
                changed = deepcopy(views)
                changed[2][i] ^= 1 if i < 6 else 1<<40
                with self.assertRaises(AssertionError):
                    checked(changed,trial["first"],num,den,1397)
            hosts.add(trial["host"])
        self.assertEqual(hosts,{"gpui","rune"})

    def test_new_live_state(self):
        if not (RAW/"paired.jsonl").exists():
            self.skipTest("operator has not supplied a completed paired capture")
        for event in series(RAW,"paired"):
            samples,frames = link("paired",event)
            self.assertEqual(len(samples),12)
            for s in samples:
                buffer, = [r for r in frames if r[3] == s[6]]
                self.assertEqual((s[7],s[3],s[10],s[11]),tuple(buffer[4:8]))
                self.assertEqual(s[14],(s[10]-s[9])/1000)
            for i in (2,3,5):
                trial = deepcopy(event)
                trial["views"][4][i] ^= 1
                with self.assertRaises(AssertionError):
                    link("paired",trial)
            trial = deepcopy(event)
            for item in trial["events"]:
                if item[0]=="code" and decode(item[3],item[4])==5:
                    item[3:] = [0,0]
            with self.assertRaises(AssertionError):
                link("paired",trial)

    def test_extracted(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ZipFile(root/"kit.zip","w") as z:
                for folder in [HERE,RAW]:
                    for path in folder.iterdir():
                        if path.is_file():
                            z.write(path,path.relative_to(HERE.parent))
            with ZipFile(root/"kit.zip") as z:
                z.extractall(root)
            command = [sys.executable,"-IB","reader-present/report.py"]
            subprocess.run(command,cwd=root,capture_output=True,check=True,timeout=15)
            target = root/"raw"/"reader-present"
            for name in regenerate(target):
                path = target/name
                original = path.read_bytes()
                path.write_bytes(original[:-1])
                self.assertNotEqual(path.read_bytes(),regenerate(target)[name].encode())
                result = subprocess.run(command,cwd=root,capture_output=True,timeout=15)
                self.assertNotEqual(result.returncode,0)
                path.write_bytes(original)


if __name__=="__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    unittest.main()
