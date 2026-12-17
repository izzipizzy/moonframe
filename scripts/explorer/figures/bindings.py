"""Summarize callback agreement by the kind of change during a press."""
from collections import defaultdict
from csv import DictReader
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

SOURCE = Path(__file__).resolve().parents[1] / "raw/gesture-bindings/samples.csv"
BUILDS = ("stock", "prior", "revised")
GROUPS = ("Redraw or replace a handler", "Remove all handlers", "Remove one handler, keep others",
          "Switch to a different action", "Keep the original action", "Continue an active drag",
          "Focus, repeats and release keys")


def category(row):
    case = row["case"]
    if case.startswith("active_"):
        return 5
    if case.startswith(("mismatched_", "focus_")) or "repeat" in case:
        return 6
    if case.endswith(("_replace", "_redraw")):
        return 0
    if case.endswith("_removed"):
        return 1
    if "_gap_" in case:
        return 2
    if "_to_" in case or "_from_" in case:
        return 3
    if case.endswith("_kept"):
        return 4
    raise ValueError(f"unclassified case {case}")


def chart():
    cases = defaultdict(dict)
    with SOURCE.open() as file:
        for row in DictReader(file):
            entries = cases[row["arm"], category(row)]
            if row["case"] in entries:
                raise ValueError("repeated binding test")
            entries[row["case"]] = row["expected"] == row["observed"]
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="792" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">Press ownership across redraws</title>'
          '<desc id="desc">Passing headless GPUI tests per group. Each test checks the '
          'callbacks that ran when a press overlapped a change to the control.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0, 0, 1100, 792, "#f9faf8")
    text(40, 38, "MOONFRAME / GPUI / HEADLESS TESTS", 14, POST, 700)
    text(38, 84, "Which action owns the release?", 37, INK, 700)
    text(40, 122, "A control keeps its identity while its handlers change. Each cell counts tests with the expected callbacks.", 17)
    text(40, 181, "What happened while held", 17, MUTED, 600)
    for j, label in enumerate(("Stock 0.3.0", "First patch", "Revised patch")):
        text(531+211*j, 181, label, 17, INK, 600, "middle")
    for i, label in enumerate(GROUPS):
        y = 226+i*58
        text(40, y+6, label, 18)
        for j, build in enumerate(BUILDS):
            records = cases[build, i]
            if not records or records.keys() != cases["stock", i].keys():
                raise ValueError("binding cohort mismatch")
            hits, total = sum(records.values()), len(records)
            x = 531+211*j
            ok = hits == total
            rect(x-97, y-24, 194, 48, "#e2f1ed" if ok else "#fbe5d7")
            text(x, y+6, f"{hits} / {total}", 18, POST if ok else "#a14620", 600, "middle")
    rect(40, 621, 1020, 1, "#d5e0e1")
    text(40, 664, "All cases", 21, INK, 600)
    for j, arm in enumerate(BUILDS):
        results = [v for (build, _), group in cases.items() if build == arm for v in group.values()]
        text(531+211*j, 664, f"{sum(results)} / {len(results)}", 22, INK, 700, "middle")
    text(40, 721, "The first patch cancels a press when all handlers disappear. The revision tracks each input separately.", 17, MUTED)
    text(40, 752, "A handler that stays available can change. An active drag keeps the payload it started with.", 17, MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
