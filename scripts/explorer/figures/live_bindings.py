"""Compare the observed result of releasing a held gesture after two redraws."""
from collections import defaultdict
from csv import DictReader
from pathlib import Path

from dispatch import INK, MUTED, POST, rect, text

RAW = Path(__file__).resolve().parents[1] / "raw/binding-window/samples.csv"
CASES = {"redraw": "Same handler", "replace": "Replaced handler",
         "interrupt": "Disabled, then enabled", "repeat": "Held with a repeat",
         "repeat_gap": "Repeat after re-enabling", "repeat_only": "Repeat without key down"}
BUILDS = ("stock", "prior", "revised")


def chart():
    groups = defaultdict(lambda: defaultdict(dict))
    with RAW.open() as f:
        for row in DictReader(f):
            stages = groups[row["input"], row["case"]][row["arm"]]
            if row["step"] in stages:
                raise ValueError("duplicate observation")
            stages[row["step"]] = row
    print('<svg xmlns="http://www.w3.org/2000/svg" width="1050" height="775" role="img" '
          'aria-labelledby="title desc">')
    print('<title id="title">Which Luau action fired on release?</title>'
          '<desc id="desc">The same button keeps a drag listener during changes to its click handler. '
          'Each cell reports the actual action received in a guest window.</desc>')
    print('<g font-family="Helvetica Neue, Arial, sans-serif">')
    rect(0,0,1050,775,"#f9faf8")
    text(42,40,"MOONFRAME / GPUI / LIVE LUAU BUTTON",14,POST,700)
    text(40,90,"Which action fired on release?",38,INK,700)
    text(42,128,"The button kept its identity and drag listener through two redraws during each gesture.",17)
    for x, name in zip((43,159,545,735,914),("Input","During the hold","Stock GPUI","First fix","Revised fix"),strict=True):
        text(x,185,name,15,MUTED,600,"start" if x<500 else "middle")
    fresh = 0
    for i, ((kind, case), arms) in enumerate(groups.items()):
        y = 223+i*51
        rect(42,y-26,966,1,"#d7e0e1")
        text(43,y+6,"Mouse" if kind == "pointer" else "Space",16,MUTED)
        text(159,y+6,CASES[case],17,INK,500)
        for j, arm in enumerate(BUILDS):
            stages = arms[arm]
            count = lambda step: int(stages[step]["count"])
            calls = count("up") - count("seed")
            fresh += count("again") - count("up")
            expected = case not in ("interrupt", "repeat_gap", "repeat_only")
            ok = calls == int(expected) and (not calls or stages["up"]["last"] == stages["ready"]["bound"])
            x = (545,735,914)[j]
            rect(x-82,y-18,164,36,"#e2f0ef" if ok else "#f9e2d6")
            label = {0:"Canceled", 1:stages["up"]["last"].capitalize()}[calls]
            text(x,y+6,label,16,POST if ok else "#9d401e",600,"middle")
    text(42,694,"Old and New identify the Luau handler. Orange marks a callback that should have been suppressed.",16,MUTED)
    text(42,736,f"After release, {fresh} of {len(groups)*len(BUILDS)*2} fresh presses reached the current handler.",18,INK,600)
    print('</g></svg>')


if __name__ == "__main__":
    chart()
