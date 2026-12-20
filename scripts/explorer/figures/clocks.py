"""Show per-launch timing and direction without stacking independent medians."""
from collections import defaultdict
from pathlib import Path
from statistics import median
import sys

from dispatch import INK, MUTED, POST, rect, text

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from reader_timing import HERE, matched_clicks

ROWS = (("post_view","Post to view start"),("view","Luau view"),("read","Checked traversal"),
        ("post_end","Post to traversal end"),("read_marker","Traversal end to display label"),
        ("total","Post to display label"),("post_callback","Post to observer receipt"))


def chart():
    cells = defaultdict(lambda: defaultdict(list))
    for (host, launch, *_), (a,b) in matched_clicks(HERE / "raw/reader-display/samples.csv", "reader-display"):
        for metric, _ in ROWS:
            cells[host,metric][launch].append((a[metric], b[metric], b[metric]-a[metric]))
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="940" role="img" aria-labelledby="title desc">')
    print('<title id="title">From click to display label</title>'
          '<desc id="desc">Every row measures its own interval for the same matched clicks. '
          'Colored squares show whether the new reader arm had a shorter interval in each launch.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0,0,1080,940,"#f9faf8")
    text(42,40,"MOONFRAME / LUAU / GUEST TIMELINE",14,POST,700)
    text(40,88,"Following the same click past the reader",36,INK,700)
    text(42,126,"Twelve matched pairs per launch. Times are medians in milliseconds. Each square represents one launch.",17)
    for j, host in enumerate(("gpui","rune")):
        y = 181+j*342
        text(42,y,("GPUI","Rune")[j],23,INK,700)
        for x, title in zip((469,601,785,1032),("Previous","Current","Paired change","Launch order"),strict=True):
            text(x,y,title,16,MUTED,600,"end")
        for i, (metric, title) in enumerate(ROWS):
            yy = y+42+i*41
            weight = 700 if metric in ("read","total") else 400
            rect(42,yy-26,990,1,"#d7e0e1")
            text(42,yy,title,17,INK,weight)
            triples = [tuple(median(xs)/1000 for xs in zip(*pairs, strict=True))
                       for _,pairs in sorted(cells[host,metric].items())]
            for k, x in enumerate((469,601,785)):
                value = median(t[k] for t in triples)
                text(x,yy,f"{value:+.3f}" if k==2 else f"{value:.3f}",17,INK,weight,"end")
            for n, (_,_,d) in enumerate(triples):
                rect(845+24*n,yy-14,19,15,POST if d<0 else "#b35a33" if d>0 else "#bcc9cf")
    rect(42,840,990,1,"#d7e0e1")
    for x, color, label in ((42,POST,"Shorter"),(171,"#b35a33","Longer")):
        rect(x,863,16,14,color)
        text(x+23,876,label,16)
    text(1032,876,"Compare the same selection before taking the median. Rows do not add.",16,MUTED,400,"end")
    text(42,913,"Receipt follows the color check. The display label comes from stream metadata and can fall after receipt.",16,MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
