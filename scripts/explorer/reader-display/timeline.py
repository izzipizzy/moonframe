"""Join a single checked traversal to each verified display receipt in Mach ticks."""
from collections import Counter
import math

METRICS = ("post_view", "view", "read", "combined", "read_marker", "total")
HEADER = ("host launch draw arm selected phase first post_us view_start_us read_end_us display_us "
          "post_view_us view_us read_us combined_us read_marker_us total_us switch_us callback_us callback_display_us")
CALIBRATION = "host launch draw source numerator denominator lo_tick media_ns hi_tick width_ns outside_ns"


def timeline(event):
    host, launch, first = event["host"], event["launch"], event["first"]
    assert host in ("gpui", "rune") and first in "AB" and len(first) == 1
    assert event["complete"] and "failure" not in event and event["exit_before_stop"] is None
    assert len(event["load"]) == 3 and all(math.isfinite(x) and x >= 0 for x in event["load"])
    x, y = event["point"]
    assert x == 640 and 36 <= y < 712
    num, den, *ready = event["ready"]
    assert type(num) is type(den) is int and min(num, den) > 0
    rows, clocks = [], []

    def us(ticks):
        return ticks*num/(1000*den)

    def calibrate(index, source, raw):
        lo, media, hi = raw
        assert all(type(v) is int and v > 0 for v in raw)
        assert lo <= hi
        outside = max(lo*num-media*den, media*den-hi*num, 0)
        # One native tick plus two ns of integer/float conversion allowance.
        assert outside <= num + 2*den, (index, source, outside/den)
        clocks.append([host, launch, index, source, num, den, lo, media, hi,
                       (hi-lo)*num/den, outside/den])

    def checked(log, index):
        assert all(type(v) is int for v in log)
        nodes, errors, draw, old, count, selected, left, ca0, start, view, read, end, ca1, right = log
        assert left <= start < view <= read < end <= right and errors == 0
        calibrate(index, "view", [left, ca0, start])
        calibrate(index, "read", [end, ca1, right])
        if index < 0:
            assert (nodes, draw, old, count, selected) == (1, 0, int(first == "A"), 0, 0)
            return
        cycle = "ABBABAAB" if first == "A" else "BAABABBA"
        arm = cycle[index % 8]
        assert (nodes, draw, old, count, selected) == (1397, index, int(arm == "A"), 96, 1 + index%2)
        return arm, selected, start, view, read, end

    calibrate(-1, "ready", ready)
    calibrate(0, "callback", event["marker_clock"])
    visible = event["visible"]
    assert us(ready[2]) <= event["start"]+1 < us(visible)
    shell, cold = event["initial"]
    checked(shell, -1)
    assert shell[11] <= cold[8]
    traces = [shell, cold]
    assert len(event["clicks"]) == 27
    for index in range(28):
        post = None
        if index == 0:
            log = cold
        else:
            receipt, logs = event["clicks"][index-1]
            assert all(type(v) is int for v in receipt)
            lo, media, post, posted, display, color, *callback = receipt
            calibrate(index, "post", [lo, media, post])
            calibrate(index, "callback", callback)
            assert callback_end < lo <= post <= posted <= callback[0]
            assert visible < display and post < display and color == 1 + index%2
            visible = display
            log, = logs
            traces.append(log)
        arm, selected, start, view, read, end = checked(log, index)
        # The display label may be in the future at callback time.
        witness, _, callback_end = event["marker_clock"] if not index else callback
        assert end < witness and (post is None or post < start)
        phase = "cold" if index == 0 else "settle" if index < 4 else "warm"
        combined = view-start + end-read
        if post is not None:
            assert (start-post) + combined + (read-view) + (visible-end) == visible-post
        rows.append([host, launch, index, arm, selected, phase, first,
                     us(post) if post else "", us(start), us(end), us(visible),
                     us(start-post) if post else "", us(view-start), us(end-read),
                     us(combined), us(visible-end), us(visible-post) if post else "", us(read-view),
                     us(witness), us(witness-visible)])
    assert traces == event["all"]
    assert Counter((r[3], r[4]) for r in rows[4:]) == {
        (arm, selected): 6 for arm in "AB" for selected in (1, 2)}
    return rows, clocks
