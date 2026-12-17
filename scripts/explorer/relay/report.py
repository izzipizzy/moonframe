"""Reconstruct row geometry and pixel pairs from the two original native runs."""
import csv
from io import StringIO
from itertools import product
import json
from pathlib import Path
import re

RAW = Path(__file__).resolve().parents[1] / "raw"
STAGES = ("initial", "preview", "apply", "work", "inverse", "undo")
CASES = tuple(product((260, 280, 320), ("false", "true")))


def geometry(line, host, width, trace, stage):
    prefix = f"relay,{host},{width},{trace},{stage},"
    match = re.fullmatch(r"draw=([1-9]\d*),name=(\[.+\]),time=(\[.+\])", line.removeprefix(prefix))
    if not line.startswith(prefix) or not match:
        raise ValueError(f"missing {prefix}")
    _, name, time = match.groups()
    x, y, w, h = json.loads(name)
    tx, ty, tw, th = json.loads(time)
    for left, top, wide, high in ((x, y, w, h), (tx, ty, tw, th)):
        if not (0 <= left < left + wide <= width and 0 <= top < top + high <= 600):
            raise ValueError(f"box outside viewport at {prefix}")
    below = width < 280 and stage in ("preview", "apply", "work")
    if below:
        if tx != x or ty < y + h:
            raise ValueError("expected timestamp on a new line")
    elif tx < x + w or abs(ty + th / 2 - y - h / 2) >= 3:
        raise ValueError("expected inline timestamp")
    return (x, w, h, tx, ty - y, tw, th), y


def rows(host, log, *, adapter=False, blocked=False, tests=1):
    """The six stages share a row anchor. Absolute header height can change."""
    lines = iter(log.splitlines())

    def take(prefix):
        line = next(lines, "")
        if not line.startswith(prefix):
            raise ValueError(f"missing {prefix}")
        return line[len(prefix):]

    def count(prefix):
        tail = take(prefix)
        if not tail.isdecimal():
            raise ValueError(f"invalid {prefix}")
        return int(tail)

    for width, trace in CASES:
        boxes, tops, pixels = {}, {}, []
        case = f"{host},{width},{trace},"
        for stage in STAGES:
            boxes[stage], tops[stage] = geometry(next(lines, ""), host, width, trace, stage)
            ax = take(f"relay_ax,{host},{stage},")
            if stage in ("preview", "inverse"):
                if "true" in ax or "TextInput" in ax:
                    raise ValueError("interactive preview")
            elif "B Bea 9:42 Bye" not in ax or "true" not in ax:
                raise ValueError("missing live row")
            if stage in ("apply", "undo"):
                if adapter and width < 280:
                    take("relay_client," + case + f"undo={str(stage == 'undo').lower()},"
                         "permission=none,queued=true,loaded=true")
                source = "GPUI-replay" if host == "GPUI" else host
                undo = str(stage == "undo").lower()
                changed = count(f"relay_pixels,{source},{width},{trace},undo={undo},changed=")
                if (changed > 0) != (width < 280):
                    raise ValueError("pixel change disagrees with breakpoint")
                pixels.append(changed)
            if stage == "apply":
                count("relay_input," + case + "settled_us=")
        if not (boxes["initial"] == boxes["inverse"] == boxes["undo"]
                and boxes["preview"] == boxes["apply"] == boxes["work"]):
            raise ValueError("relative preview and live boxes disagree")
        motion = take("relay_motion," + case)
        if blocked:
            if not re.fullmatch(r"[1-9]\d*,status=waiting", take("relay_peer,blocked=true,padding=")):
                raise ValueError("missing blocked writer")
        idle = take("relay_idle," + case)
        if host == "GPUI" and adapter:
            expected = ("active=true,focus_out=1,untouched=0,focused=2,after_blur=0,second_interval=0",
                        "default_cursor,drains=16,draws=0,views=0")
        elif host == "GPUI":
            expected = ("untouched=0,focused=2,after_blur=2", "steady_cursor,drains=8,draws=0,views=0")
        else:
            expected = ("untouched=0,focused=1,after_blur=0",
                        "polls=8,frames=8,animating=0,commits=0,views=0,deadline=none")
        if (motion, idle) != expected:
            raise ValueError("unexpected motion or idle records")
        yield (host, width, trace, *boxes["apply"], tops["apply"] - tops["preview"], *pixels)
    take(f"test result: ok. {tests} passed; 0 failed;")
    if any(lines):
        raise ValueError("extra cases")


def report():
    stream = StringIO()
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("host", "width_pt", "trace", "name_x", "name_w", "name_h", "time_x", "time_dy",
                     "time_w", "time_h", "header_delta_pt", "apply_pixels", "undo_pixels"))
    for host in ("GPUI", "Rune"):
        original = list(rows(host, (RAW / "relay-native" / (host + ".log")).read_text()))
        for suffix in ("-silent", "", "-repeat"):
            log = (RAW / "relay-integrated" / (host + suffix + ".log")).read_text()
            if list(rows(host, log, adapter=True, blocked=suffix != "-silent")) != original:
                raise ValueError(f"layout or pixel count changed for {host}{suffix}")
        previous = None
        for row in original:
            if row[2] == "true" and row[3:] != previous:
                raise ValueError("tracing changed the layout or pixel count")
            previous = row[3:]
            writer.writerow(row)
    return stream.getvalue()


if __name__ == "__main__":
    print(report(), end="")
