"""Summarize paired Files controls. Independent author attempts belong elsewhere."""

import json
import math
import statistics
import sys
from pathlib import Path

ARMS = ("ordinary", "declarative")


def samples(data):
    if data["version"] != 1 or data["kind"] != "mechanical_controls":
        raise ValueError("expected a Files v1 mechanical control run")
    widths = data["initial"]["width_messages"]
    if (
        not {239, 240, 241}.issubset(widths)
        or data["initial"]["sizes"] != [True] * len(widths)
        or data["accepted"]["width_messages"] != widths
        or data["accepted"]["sizes"] != [width >= 240 for width in widths]
    ):
        raise ValueError("invalid initial or accepted behavior")

    reloads = {arm: [] for arm in ARMS}
    sends = {arm: [] for arm in ARMS}
    for i, pair in enumerate(data["pairs"]):
        order = ARMS[::-1] if i % 2 else ARMS
        if tuple(row["arm"] for row in pair) != order:
            raise ValueError(f"pair {i + 1} has missing or out-of-order arms")
        for row in pair:
            timing = row["timing"]
            if len(timing["width_message_ns"]) != len(widths):
                raise ValueError(f"missing width timing in pair {i + 1}")
            reloads[row["arm"]].append(timing["reload_ns"])
            sends[row["arm"]].append(sum(timing["width_message_ns"]))

    return reloads, sends


def summary(data):
    reloads, sends = samples(data)

    def compare(values):
        result = {}
        for arm, times in values.items():
            result[arm] = {
                "median": statistics.median(times) / 1000,
                "p95": sorted(times)[math.ceil(len(times) * 0.95) - 1] / 1000,
            }
        changes = [b - a for a, b in zip(values["ordinary"], values["declarative"], strict=True)]
        result["paired_median_delta"] = statistics.median(changes) / 1000
        return result

    return {
        "pairs": len(data["pairs"]),
        "reload_us": compare(reloads),
        "width_sequence_us": compare(sends),
    }


if __name__ == "__main__":
    print(json.dumps(summary(json.loads(Path(sys.argv[1]).read_text())), indent=2))
