"""Replay the additional point, animation and focus observations on top of Relay."""
import json
import re
import unittest

from report import CASES, RAW, rows


def positions(host, log):
    records = log.splitlines()
    controls = (f"visible_controls,{host},wrong_owner=denied,copy=missing,reorder=stale,"
                "reenable=empty,clipped=rejected")
    if records[0] != controls:
        raise ValueError("missing negative controls")
    baseline = (RAW / "relay-integrated" / f"{host}.log").read_text()
    retained = "\n".join(line for line in records if not line.startswith("visible_"))
    if list(rows(host, retained, adapter=True, blocked=True, tests=2)) != list(
        rows(host, baseline, adapter=True, blocked=True)
    ):
        raise ValueError("relative layout or pixels changed")
    points = {}
    expected = [controls]
    for width, trace in CASES:
        for stage, undo in (("initial", "false"), ("work", "true")):
            prefix = f"relay,{host},{width},{trace},{stage},"
            index, = [i for i, line in enumerate(records) if line.startswith(prefix)]
            frame, ax, request, response = records[index:index+4]
            if host == "GPUI" and '("TextInput", "Search people or messages…",' not in ax:
                raise ValueError("missing named search field")
            box = json.loads(frame.split("name=")[1].split(",time")[0])
            left, top, w, h = box
            gesture = f"visible_pick,width={width},trace={trace},undo={undo},point="
            if not request.startswith(gesture):
                raise ValueError("unexpected request")
            result = re.fullmatch(
                rf"visible_hit,{host},draw=(\d+),point=\((\d+),(\d+)\),miss_rejected=true", response
            )
            if not result:
                raise ValueError("missing renderer hit")
            draw, x, y = map(int, result.groups())
            if request != f"{gesture}({x:.1f}, {y:.1f})" or not (left <= x < left+w and top <= y < top+h):
                raise ValueError("point outside measured label or wrong response")
            if draw <= int(frame.split("draw=")[1].split(",")[0]):
                raise ValueError("stale recording")
            points[width, trace, stage] = (box, x, y)
            expected.extend([request, response])
            if host == "Rune":
                expected.append(f"visible_pixels,Rune,{width},{trace},undo={undo},pick_changes=0")
        if host == "GPUI":
            prefix = f"visible_caret,GPUI,{width},{trace},ticks="
            line, = [line for line in records if line.startswith(prefix)]
            ticks = json.loads(line.removeprefix(prefix))
            if (len(ticks) != 16 or sum(ticks[:8]) != 2 or sum(ticks[8:]) != 2
                    or ticks[8:12] != ticks[12:]):
                raise ValueError("wrong focused cadence")
            expected.append(line)
    if expected != [line for line in records if line.startswith("visible_")]:
        raise ValueError("extra or missing measurements")
    return points


class VisibleTests(unittest.TestCase):
    def test_pairs(self):
        for host in ("Rune", "GPUI"):
            first, repeat = [positions(host, (RAW / f"visible-integrated/{host}{suffix}.log").read_text())
                             for suffix in ("", "-repeat")]
            self.assertEqual(first, repeat)

    def test_corruption(self):
        log = (RAW / "visible-integrated/Rune.log").read_text()
        for old, new in (("pick_changes=0", "pick_changes=1"), ("point=(70,210)", "point=(71,210)"),
                         ("miss_rejected=true", "miss_rejected=false"), ("clipped=rejected", "clipped=allowed")):
            self.assertIn(old, log)
            with self.assertRaises(ValueError):
                positions("Rune", log.replace(old, new, 1))


if __name__ == "__main__":
    unittest.main()
