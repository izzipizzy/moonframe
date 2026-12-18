"""Bind each observed color transition to its independently decoded drawable."""
from collections import defaultdict
from timeline import HEADER as READER_HEADER, timeline

COLUMNS = ("target_ns sequence drawable commit_us read_commit_us post_commit_us commit_marker_us "
           "commit_callback_us hook_us call_us complete_us presented_us")
HEADER = READER_HEADER + " " + COLUMNS
COVERAGE = ("batch host launch pid tagged acquisitions commits shown nonzero_shown draws "
            "decoded linked warm linked_warm missing missing_warm linked_shown linked_nonzero_shown")


def decode(tag, bits=12):
    code, x, y, step = tag
    assert all(type(value) is int for value in tag)
    if not code:
        assert x == y == step == 0
        return 0
    mask = (1 << bits)-1
    number = (code >> bits) & mask
    assert code >> (bits*2) == 0xd3 and number and code & mask == mask-number
    steps = (3,6) if bits == 12 else (4,8)
    center = 640 + (64 if step == steps[0] else 128) + step//2
    assert step in steps and x in (center, center-1) and x+(7+bits*2)*step < 1280
    assert 180 <= y < 540 and y % 2 == 0
    return number


def commands(event):
    buffers = defaultdict(dict)
    assert len(event["metal"]) == event["metal_lines"]
    for kind, seq, tick, a, b in event["metal"]:
        assert kind in ("acquire", "request", "commit", "direct", "complete", "shown")
        assert all(type(v) is int and v >= 0 for v in (seq, tick, a, b))
        assert seq > 0 and tick > 0 and kind not in buffers[seq]
        buffers[seq][kind] = (tick, a, b)
    assert sorted(buffers) == list(range(1, len(buffers)+1))
    for cmd in buffers.values():
        assert "acquire" in cmd
        if "shown" in cmd:
            assert cmd["shown"][1] == cmd["acquire"][1]
    return buffers


def target_ns(launch, draw):
    if draw < 4:
        return ""
    return 100_000_000 + (((draw-4)//4 % 2) ^ (launch > 4))*8_333_333


def link(batch, event):
    rows, clocks = timeline(event)
    tagged = not batch.startswith("control")
    assert event["tagged"] is tagged and event["pid"] > 0
    buffers = commands(event)
    assert bool(buffers) == tagged
    num, den = event["ready"][:2]

    def us(ticks):
        return ticks*num/(den*1000)

    output = []
    previous = 0
    decoded = shown = positive = 0
    for i, (row, tag) in enumerate(zip(rows, event["tags"], strict=True)):
        number = decode(tag, 8 if batch.endswith("8") else 12)
        gap = target_ns(event["launch"], i)
        if i:
            receipt = event["clicks"][i-1][0]
            post, display, callback = receipt[2], receipt[4], receipt[6]
            if gap:
                assert (post-event["clicks"][i-2][0][4])*num >= gap*den
        else:
            post, display, callback = None, event["visible"], event["marker_clock"][0]
        end = event["all"][i+1][11]
        if not number:
            output.append([*row, gap] + [""]*11)
            continue
        assert tagged and previous < number and number in buffers
        previous = number
        decoded += 1
        cmd = buffers[number]
        if not {"acquire", "commit", "request", "direct", "complete"} <= cmd.keys():
            output.append([*row, gap, number] + [""]*10)
            continue
        acquire, identifier, fmt = cmd["acquire"]
        request = cmd["request"][0]
        commit, entry, returned = cmd["commit"]
        complete, status, size = cmd["complete"]
        assert fmt == 80 and status == 4 and size == 192*16*4
        assert acquire <= request <= entry <= commit <= returned
        assert end <= request and commit <= cmd["direct"][0] <= callback
        assert commit <= complete and (post is None or post < end)
        presented = ""
        if "shown" in cmd:
            shown += 1
            presented = cmd["shown"][2]
            positive += presented > 0
        output.append([*row, gap, number, identifier, us(commit), us(commit-end),
                       us(commit-post) if i else "", us(display-commit), us(callback-commit),
                       us(commit-entry), us(returned-commit), us(complete-commit), presented])
    linked = sum(row[23] != "" for row in output)
    warm = sum(row[23] != "" for row in output[4:])
    all_shown = [c["shown"][2] for c in buffers.values() if "shown" in c]
    coverage = [batch, event["host"], event["launch"], event["pid"], int(tagged), len(buffers),
                sum("commit" in c for c in buffers.values()), len(all_shown), sum(t > 0 for t in all_shown),
                len(rows), decoded, linked, len(rows)-4, warm, len(rows)-linked if tagged else "",
                len(rows)-4-warm if tagged else "", shown, positive]
    return output, clocks, coverage
