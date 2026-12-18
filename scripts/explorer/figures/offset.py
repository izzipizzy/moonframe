"""Plot measured input times against the signed change in capture latency."""
from collections import defaultdict
from math import ceil
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from reader_timing import HERE, STUDIES, matched_clicks


def cells():
    cells = defaultdict(list)
    for study in STUDIES:
        for (host, launch, _, _, target), (a, b) in matched_clicks(HERE / "raw" / study / "samples.csv", study):
            x = (b["post_gap"] - a["post_gap"]) / 1000
            y = (b["total"] - a["total"]) / 1000
            same = abs(a["marker_gap"] - b["marker_gap"]) <= 2
            cells[host, study].append((launch, x, y, same))
    return cells


def chart():
    groups = cells()
    limit = 5 * ceil(max(abs(v) for group in groups.values() for _, x, y, _ in group for v in (x,y)) / 5)
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="950" '
          'role="img" aria-labelledby="title desc">')
    print('<title id="title">How much did the timing of the click matter?</title>'
          '<desc id="desc">Every point is one pair of draws with the same selection. '
          'When both markers are spaced equally, a later click has a shorter measured latency.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0,0,1120,950,"#f9faf8")
    text(40,38,"MOONFRAME / TIMING THE OBSERVER",14,POST,700)
    text(38,85,"A later click can look faster",37,INK,700)
    text(40,121,"Each dot compares two clicks with the same selection. Both axes show new reader minus previous, in ms.",17)
    text(40,152,"Right means the click came later after the prior marker. Down means a shorter delay from click to display label.",16,MUTED)
    for i, (study, title) in enumerate(zip(STUDIES, ("Original run", "With stage clocks", "Scheduled clicks"), strict=True)):
        x = 213 + i*352
        text(x,204,title,20,INK,700,"middle")
        for j, host in enumerate(("gpui","rune")):
            y = 349 + j*330
            size = 112
            rows = groups[host,study]
            for v in (-1, 0, 1):
                c = "#93acb5" if not v else "#d8e2e4"
                rect(x+size*v, y-size, 1, 2*size, c)
                rect(x-size, y-size*v, 2*size, 1, c)
                label = f"{v*limit:+g}" if v else "0"
                text(x+size*v,y+size+19,label,14,MUTED,400,"middle")
                text(x-size-10,y-size*v+5,label,14,MUTED,400,"end")
            print(f'<path d="M{x-size} {y-size}l224 224" stroke="{MUTED}" stroke-dasharray="4 4" fill="none"/>')
            for _, dx, dy, same in rows:
                color = POST if same else "#ba542b"
                print(f'<circle cx="{x+size*dx/limit:.2f}" cy="{y-size*dy/limit:.2f}" r="3.4" fill="{color}" opacity=".65"/>')
            count = sum(same for _, _, _, same in rows)
            text(x,y+size+48, f"{host.upper() if j == 0 else 'Rune'}   ·   {count}/{len(rows)} equal intervals",16,INK,600,"middle")
            deltas = [median(dy for launch,_,dy,_ in rows if launch == k) for k in sorted({r[0] for r in rows})]
            text(x,y+size+71,f"Paired latency {median(deltas):+.3f} ms",15,MUTED,400,"middle")
    rect(40,884,1040,1,"#d8e2e4")
    rect(40,906,14,14,POST)
    text(63,919,"Time between marker labels matched within 2 µs",16)
    rect(485,906,14,14,"#ba542b")
    text(508,919,"Different interval",16)
    text(1080,919,"Median across eight launches per cell",15,MUTED,400,"end")
    print('</g></svg>')


if __name__ == "__main__":
    chart()
