"""Split a joined Explorer interaction at the native host's passive trace points."""

import argparse
import csv
from pathlib import Path
import sys

from windows import HOSTS, clicks, collect, events, join, only


def intervals(row, log):
    start = row["posted_us"]
    host = row["host"]
    records = [r for r in log if r.get("renderer") == host
               and 0 <= int(r["at_us"]) - start <= row["visible_us"]]

    def offset(event):
        return int(event["at_us"]) - start

    if host == "gpui":
        window = [r for r in records if r.get("window") == row["window"]]
        done = only([r for r in window if r.get("scope") == "files"], "delivery_done")
        if any(done[key] != row[key] for key in ("dispatch", "worker", "generation", "request")):
            raise ValueError("unrelated delivery")
        end = offset(done)
        # Input may also cause an earlier build with the folder still closed.
        build = offset(only([r for r in window if end <= offset(r) <= row["built"]], "build_entry"))
        if int(done["drawn"]) < 1 or end < row["applied"]:
            raise ValueError("missing winner evaluation")
        return dict(accept_to_apply=row["applied"] - row["accepted"],
                    apply_to_delivery=end - row["applied"], delivery_to_build=build - end,
                    build_to_built=row["built"] - build)

    # Newest reaches the queue before the wake call. A poll already in
    # progress can drain it. Keep this case distinct from a later poll.
    files = [r for r in records if r.get("provider") == "files"]
    wake = offset(only(files, "wake_request"))
    drain = offset(only(files, "mailbox_drain"))
    polls = [offset(r) for r in records if r["stage"] == "poll_entry" and offset(r) <= drain]
    if not polls or wake < row["published"] or not row["published"] <= drain <= row["accepted"]:
        raise ValueError("missing poll or unrelated wake")
    poll = max(polls)
    return dict(publish_to_wake=wake - row["published"], wake_to_poll=poll - wake,
                poll_to_drain=drain - poll, drain_to_accept=row["accepted"] - drain)


def split(folder):
    logs = {host: list(events((folder / f"{host}.log").read_text().splitlines()))
            for host in HOSTS}
    for row in collect(folder, trace=True):
        yield {**row, **intervals(row, logs[row["host"]])}


def frame_starts(folder):
    """The separate Rune run also reports events leading up to the drawn frame."""
    log = list(events((folder / "rune-early.log").read_text().splitlines()))
    workers = set()
    previous = -1
    for batch in ("a", "b"):
        samples = list(clicks(folder / f"rune-early-{batch}.txt"))
        if len(samples) != 6:
            raise ValueError("incomplete frame sample")
        group = set()
        for sample in samples:
            row = dict(host="rune", batch=batch, **sample, **join(sample, log, "rune"))
            group.add(row["worker"])
            stages = intervals(row, log)
            start = row["posted_us"]
            frame = only([r for r in log if row["built"] <= int(r["at_us"]) - start
                          <= row["observed_draw"]], "frame_start")
            seq = int(frame["seq"])
            if (seq <= previous or frame["outcome"] != "Drawn" or frame["renderer"] != "rune"
                    or int(frame["wakes"]) < 1):
                raise ValueError("missing or out-of-order frame")
            previous = seq
            wake = start + row["published"] + stages["publish_to_wake"]
            poll = wake + stages["wake_to_poll"]
            event, draw, acquiring, acquired = (
                int(frame[k]) for k in ("app_event", "draw", "acquiring", "acquired"))
            if not wake <= event <= draw <= acquiring <= acquired <= poll:
                raise ValueError("cannot partition overlapping frame events")
            yield dict(**row, **stages, seq=seq, wakes=int(frame["wakes"]), paced=int(frame["paced"]),
                       wake_to_last_event=event - wake, last_event_to_draw=draw - event,
                       draw_to_acquire=acquiring - draw, acquire=acquired - acquiring,
                       acquired_to_poll=poll - acquired)
        if len(group) != 1 or group & workers:
            raise ValueError("expected one new Rune worker")
        workers.update(group)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--frame-starts", action="store_true")
    args = parser.parse_args()
    rows = list(frame_starts(args.folder) if args.frame_starts else split(args.folder))
    fields = dict.fromkeys(k for row in rows for k in row)
    writer = csv.DictWriter(sys.stdout, fieldnames=list(fields), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
