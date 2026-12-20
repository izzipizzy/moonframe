"""Guest boundaries. Keep incomplete observer spans and missing exact color explicit."""
from pathlib import Path
import runpy

ROOT = Path(__file__).resolve().parent.parent
route = runpy.run_path(str(ROOT / "input-route/report.py"))
frame, require, one = route["frame"], route["require"], route["one"]
timing = runpy.run_path(str(ROOT / "first-click/report.py"))["timing"]


def boundaries(row):
    p, events, mode = row["post"], row["route"], row["mode"]
    renderer = row["arm"].split("-")[0]
    frame["linked"](row)
    click = timing(dict(row, arm=renderer))
    require(click["first_count"] == 85 and click["first"] == click["broad"], "partial patch")
    require(row["exit"][:2] == [row["pid"], -15], "unexpected termination")
    require(row["request"][0] - row["marker_memory"][1] >= row["delay_ms"] * 1000, "short delay")
    index = next(i for i, f in enumerate(row["frames"]) if i and f[7])
    callback = row["samples"][index][7] - p
    require(callback >= click["dispatch"], "changed sample before send")
    m = {k: click[k] for k in ("dispatch", "first", "near", "threshold", "bracket", "drift")}
    if click["exact"] is not None:
        m["exact"] = click["exact"]
    m.update(shell_settle=click["settle"], first_callback=callback,
             dispatch_to_callback=callback - m["dispatch"], dispatch_to_first=m["first"] - m["dispatch"])
    detail = dict(callback_id=row["samples"][index][0])
    sent = p + m["dispatch"]

    receipts = row["receipts"]
    require(len(receipts) == 4, "receipt count")
    offsets = []
    for i, (pid, layer, up, count, _, start, wall, bracket, end) in enumerate(receipts):
        require(pid == row["pid"] and count == 1 and (layer, up) == divmod(i, 2), "event ID")
        require(p <= start <= bracket <= end <= row["end"][0], "receipt interval")
        offsets.append(wall - (start + bracket) / 2)
    a, b, c = row["request"]
    m["offset_error"] = max(abs(o - (b - (a + c) / 2)) for o in offsets)
    down, up, w_down, w_up = receipts
    require(down[8] <= up[5], "overlapping down and up")
    for kind, app, win in (("down", down, w_down), ("up", up, w_up)):
        require(app[4] == win[4] and app[5] <= win[5] <= win[8] <= app[8], "window scope")
        _, end, begin, number = one(events, kind)
        require(number == app[4] and begin <= end <= app[5] and end >= p, "dequeue " + kind)
        m["dequeue_" + kind] = end - p
        m["app_" + kind] = app[8] - app[5]
    m.update(post_to_down=down[5] - p, down_to_up=up[5] - down[5],
             up_to_dispatch=sent - up[5], up_return_to_dispatch=sent - up[8])
    if renderer == "gpui":
        require(w_up[5] <= sent <= w_up[8], "GPUI send outside up")
        return m, detail

    require(sent >= up[8], "Rune sent during up")
    m["prev_submit_age"] = route["submit_age"](row)
    require(one(events, "observer")[2] == 160, "observer mask")
    one(events, "registered")
    for kind, t, end, code in events:
        require(kind != "fallback", "unplanned global fallback")
        if kind in ("clear", "start", "stop", "tick", "withheld", "wake"):
            require(t <= end, "negative span")
        if kind in ("tick", "start", "stop"):
            require(not code, "unexpected display link error")
    for kind, app in (("down", down), ("up", up)):
        wakes = [t for k, t, a, main in events if k == "wake" and main and app[5] <= t <= a <= app[8]]
        detail[kind + "_wakes"] = len(wakes)
    clears = sorted((t, a) for k, t, a, b in events if k == "clear" and b == 32 and t >= up[8])
    detail["clears"] = len(clears)
    if clears:
        detail["first_clear"] = clears[0][0] - p
        inside = [t for t, a in clears if t <= sent <= a]
        if inside:
            detail["send_clear"] = inside[0] - p
    ticks = sorted(t for k, t, _, _ in events if k == "tick" and t >= up[8])
    require(ticks, "missing tick")
    m["up_return_to_tick"] = ticks[0] - up[8]
    m["tick_to_dispatch"] = sent - ticks[0]
    detail["tick"] = ticks[0] - p
    if mode == "skip":
        _, withheld, _, _ = one(events, "withheld")
        require(w_up[5] <= withheld < ticks[0], "skip order")
        detail["withheld"] = withheld - p
        m["withheld_to_dispatch"] = sent - withheld
    else:
        require(all(k != "withheld" for k, *_ in events), "unexpected skip")
    return m, detail
