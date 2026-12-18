"""Draw a timeline for every immediate first click. No smoothing or interpolation."""
from math import ceil

from report import ARMS, order, series


def timeline():
    samples = series("now.jsonl", [order(i) for i in range(10)])
    longest = max(trial["exact"] or trial["near"] for arm in samples.values() for trial in arm.values())
    limit = 100 * ceil(longest / 100000)
    labels = ["GPUI", "Rune", "Rune deferred", "Control · default", "Control · instant"]

    def x(us):
        return 188 + 745 * us / (limit * 1000)

    yield '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 980 884" role="img" aria-labelledby="title desc">'
    yield '<title id="title">First click on the guest display</title>'
    yield ('<desc id="desc">Ten launches per condition in paired block order. '
           'Dots show first observed change, diamonds show the original green '
           'threshold, and vertical ticks show lasting exact green.</desc>')
    yield '<rect width="980" height="884" fill="#f9fafb"/>'
    yield '<g font-family="system-ui,sans-serif" fill="#192435" font-size="13">'
    yield '<text x="24" y="32" font-size="21" font-weight="650">First click on the guest display</text>'
    yield '<text x="24" y="55">Milliseconds from event post. Each group runs from block 1 at the top to block 10 at the bottom.</text>'

    def symbols(a, b, c, y):
        yield f'<circle cx="{a:.1f}" cy="{y}" r="5" fill="#3248b1"/>'
        yield f'<path d="M {b:.1f} {y-3.5} l 3.5 3.5 -3.5 3.5 -3.5 -3.5 Z" fill="#ffae35" stroke="#753e00" stroke-width=".6"/>'
        if c is not None:
            yield f'<path d="M {c:.1f} {y-6} v 12" stroke="#006651" stroke-width="2"/>'

    yield from symbols(30, 233, 422, 83)
    for left, label in ((44, "First changed sample"), (246, "Green threshold"), (434, "Lasting exact green"),
                        (641, "Overlapping symbols share a sample")):
        yield f'<text x="{left}" y="87">{label}</text>'
    for ms in range(0, limit + 1, 100):
        left = x(ms * 1000)
        yield f'<text text-anchor="middle" x="{left:.1f}" y="115">{ms}</text>'
        yield f'<path d="M {left:.1f} 123 V 857" stroke="#d6dde4"/>'
    for i, (arm, label) in enumerate(zip(ARMS, labels)):
        top = 135 + i * 149
        yield f'<text x="24" y="{top + 63}" font-size="15" font-weight="600">{label}</text>'
        for block, trial in samples[arm].items():
            y = top + block * 13
            a, b = x(trial["first"]), x(trial["threshold"])
            c = x(trial["exact"]) if trial["exact"] is not None else None
            yield f'<path d="M {a:.1f} {y} H {c or b:.1f}" stroke="#8b9aaa" stroke-width="1.5"/>'
            yield from symbols(a, b, c, y)
    yield "</g></svg>"


if __name__ == "__main__":
    print("\n".join(timeline()))
