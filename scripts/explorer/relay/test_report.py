"""Offline checks for the original headless host runs and three-consumer review."""
import json
from pathlib import Path
import unittest

from report import RAW, report, rows


class RelayTests(unittest.TestCase):
    def test_rows(self):
        self.assertEqual(Path(__file__).with_name("rows.csv").read_bytes(), report().encode())

    def test_shared_review(self):
        proof = (RAW / "relay-preview/preview-static.log").read_text()
        self.assertIn("relay_preview widths=260,280,320 peer_stale=finish,display,approve "
                      "apply=below,inline,inline undo_stale=rejected undo=inline,inline,inline "
                      "search=kept selection=kept source=restored", proof)
        self.assertIn("test result: ok.", proof)
        self.assertIn("0 failed;", proof)

    def test_discovery(self):
        log = (RAW / "relay-offer/offer-final.log").read_text().splitlines()
        visits = [json.loads(line.split("layout_discovery ")[1]) for line in log if "layout_discovery " in line]
        apply, undo = visits
        for visit, minimum, shown, comparison, method, mode, target in (
            (apply, 0, True, ">=", "propose_site", "apply", 280),
            (undo, 280, False, "<", "propose_site_undo", "undo", 0),
        ):
            offer = dict(field="threshold", method=method, mode=mode, next=target, site="time_inline")
            if mode == "apply":
                offer.update(choices=["threshold"], intents={"threshold": "Move time below the name under 280 points"})
            layout = dict(comparison=comparison, feature="time_inline", input="prop", minimum=minimum,
                          shown=shown, width=260)
            self.assertEqual(visit, dict(layout=layout, offer=offer, permission="none", scope="picked_layout"))
            self.assertIn(f"layout_offer undo={str(mode == 'undo').lower()} action_permission=none "
                          "feature=time_inline width=260 queued=true checked=true written=true "
                          "loaded=true private_fields=absent", log)

    def test_focus_out(self):
        for arm, active, lost, paints in (("inactive", "false", 0, 2), ("active", "true", 1, 0)):
            data = (RAW / "relay-idle" / (arm + ".log")).read_text().splitlines()
            records = [r for r in data if r.startswith("relay_motion,")]
            self.assertEqual(records, [
                f"relay_motion,GPUI,{width},{trace},active={active},focus_out={lost},untouched=0,"
                f"focused=2,after_blur={paints},second_interval={paints}"
                for width in (260, 280, 320) for trace in ("false", "true")
            ])

    def test_independent_control(self):
        proof = (RAW / "relay-transfer/repeat.log").read_text()
        self.assertIn("accordion stale inverse refused", proof)
        self.assertIn("accordion height=1 checks=true files=true inert=true actions=0 spinning=false", proof)
        self.assertIn("accordion source restored, latest state equal", proof)
        self.assertIn("test result: ok.", proof)

    def test_missing_or_corrupt_pairs(self):
        log = (RAW / "relay-native/GPUI.log").read_text()
        for old, new in (("260,true,initial", "260,false,initial"),
                         ("time=[58.0, 237.0", "time=[58.0, 238.0"),
                         ("changed=35180", "changed=0"),
                         ("relay_ax,GPUI,inverse,[", "relay_ax,GPUI,inverse,[true, ")):
            with self.subTest(old=old), self.assertRaises(ValueError):
                list(rows("GPUI", log.replace(old, new, 1)))


if __name__ == "__main__":
    unittest.main()
