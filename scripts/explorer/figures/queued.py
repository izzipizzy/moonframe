"""Show the guard observed at each actual mouse release in posting order."""
from collections import Counter
from csv import DictReader
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

SOURCE = Path(__file__).resolve().parents[1] / "drain-identity/events.csv"
COLORS = ("#dbe4e7", POST, "#ce601e", "#7853a3")
LABELS = ("Other opportunity", "Press alone", "Press then hover", "Physical key then press")


def decision(row):
    if row["decision"] != "10":
        if row["early"] != "0":
            raise ValueError("unexpected early press")
        return 0
    return {("PressPrimary", "", "1"): 1, ("PressPrimary", "Hover", "0"): 2,
            ("Physical", "PressPrimary", "0"): 3}[row["first"], row["second"], row["early"]]


def chart():
    with SOURCE.open() as file:
        rows = list(DictReader(file))
    cells = {(int(r["service_ms"]), int(r["motion"]), int(r["block"]), int(r["seq"])):decision(r)
             for r in rows}
    if len(cells) != len(rows):
        raise ValueError("repeated release")
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1050" height="697" role="img" aria-labelledby="title desc">')
    print('<title id="title">What else was waiting with the press?</title>'
          '<desc id="desc">Each square represents a release in a guest window. Only lone presses '
          'were eligible for early processing. Queued hover events followed the press.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0,0,1050,697,"#f9faf8")
    text(42,39,"MOONFRAME / RUNE / RESTARTING THE DISPLAY LINK",14,POST,700)
    text(40,86,"What else was waiting with the press?",37,INK,700)
    text(42,126,"Each square is one click. Each row is a fresh window with two bursts of eight clicks.",17)
    for j, motion in enumerate((0,1)):
        x = 42 + j*505
        text(x,184,("No added moves", "Four moves between clicks")[j],22,INK,700)
        for i, service in enumerate((8,65)):
            y = 217 + 180*i
            counts = Counter()
            text(x,y,f"{service} ms worker target",16,MUTED,600)
            for block in range(4):
                for n in range(16):
                    outcome = cells[service,motion,block,n+1]
                    counts[outcome]+=1
                    rect(x+28*n+14*(n//8), y+15+27*block,24,22,COLORS[outcome])
            text(x,y+144,f"{counts[1]} early    ·    {counts[2]} press + hover    ·    {counts[3]} key + press",16)
    rect(42,580,959,1,"#d7e0e1")
    totals = Counter(cells.values())
    for i, x in enumerate((42,304,514,758)):
        rect(x,604,15,15,COLORS[i])
        text(x+24,617,f"{LABELS[i]} ({totals[i]})",16,INK,500)
    text(42,663,"Only a lone press could run early. All two-action queues waited for a frame and kept their order.",16,MUTED)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
