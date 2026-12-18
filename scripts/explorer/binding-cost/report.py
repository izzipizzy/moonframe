"""Derive per-sample work and time, then compare independent launches."""
import csv
import io
import json
from pathlib import Path
from statistics import median, quantiles

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw" / HERE.name
MODES = ("ordinary", "pointer", "space")
SAMPLES = ("pair order arm mode round warmup draws cells prepainted edges clicks first_ns "
           "second_ns down_ns up_ns first_hash second_hash").split()
PAIRS = "pair order mode metric stock_us revised_us delta_us delta_pct".split()
SUMMARY = ("mode metric n stock_us revised_us delta_us delta_pct q1_us q3_us "
           "lo_us hi_us ab_us ba_us slower").split()


def launches(phase="main"):
    return [json.loads(line) for line in (RAW / (phase + ".jsonl")).read_text().splitlines()]


def samples(run):
    for line in run["stdout"].splitlines():
        if line.startswith("ROW "):
            mode, *fields = line[4:].split(",")
            values = [run[key] for key in SAMPLES[:3]] + [mode, *map(int, fields)]
            yield dict(zip(SAMPLES, values, strict=True))


def metrics(run):
    data = list(samples(run))
    for mode in MODES:
        group = [x for x in data if x["mode"] == mode and not x["warmup"]]
        draws = sorted(d for x in group for d in (x["first_ns"], x["second_ns"]))
        yield (mode, "draw"), median(draws) / 1000
        yield (mode, "draw_p95"), draws[(95 * len(draws) + 99) // 100 - 1] / 1000
        if mode != "ordinary":
            yield (mode, "dispatch"), median(x["down_ns"] + x["up_ns"] for x in group) / 1000
        yield (mode, "cycle"), median(
            x["first_ns"] + x["second_ns"] + x["down_ns"] + x["up_ns"] for x in group
        ) / 1000


def pairs():
    runs = launches()
    for a, b in zip(runs[::2], runs[1::2], strict=True):
        values = {run["arm"]: dict(metrics(run)) for run in (a, b)}
        for key, stock in values["stock"].items():
            revised = values["revised"][key]
            diff = revised - stock
            fields = [a["pair"], a["order"], *key, stock, revised, diff, 100 * diff / stock]
            yield dict(zip(PAIRS, fields, strict=True))


BALANCED = "block mode metric ab_pair ba_pair ab_us ba_us delta_us".split()


def balanced():
    groups = {}
    for row in pairs():
        key = row["pair"] // 2, row["mode"], row["metric"]
        groups.setdefault(key, {})[row["order"]] = row
    for key, group in groups.items():
        ab, ba = group["AB"], group["BA"]
        diff = (ab["delta_us"] + ba["delta_us"]) / 2
        fields = [*key, ab["pair"], ba["pair"], ab["delta_us"], ba["delta_us"], diff]
        yield dict(zip(BALANCED, fields, strict=True))


def summaries():
    groups = {}
    for row in pairs():
        groups.setdefault((row["mode"], row["metric"]), []).append(row)
    for key, group in groups.items():
        deltas = sorted(x["delta_us"] for x in group)
        assert len(deltas) == 24
        q1, _, q3 = quantiles(deltas, n=4, method="inclusive")
        centers = [median(x[col] for x in group) for col in PAIRS[4:]]
        orders = [median(x["delta_us"] for x in group if x["order"] == o) for o in ("AB", "BA")]
        fields = [*key, len(group), *centers, q1, q3, deltas[6], deltas[-7], *orders,
                  sum(v > 0 for v in deltas)]
        yield dict(zip(SUMMARY, fields, strict=True))


def table(columns, rows):
    output = io.StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(columns)
    for row in rows:
        writer.writerow([f"{v:.6f}" if isinstance(v, float) else v for v in map(row.get, columns)])
    return output.getvalue().encode()


def tables():
    return {
        "samples.csv": table(SAMPLES, (item for run in launches() for item in samples(run))),
        "pairs.csv": table(PAIRS, pairs()),
        "summary.csv": table(SUMMARY, summaries()),
        "balanced.csv": table(BALANCED, balanced()),
    }
