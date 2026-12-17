"""Summarize the two click experiments without pooling different experiments."""

import csv
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[2] / 'website/site/benchmarks/finder'


def summarize(name, key, order):
    with (ROOT / name).open(encoding='utf-8') as file:
        rows = list(csv.DictReader(file))
    groups = {label: [] for label in order}
    for block, label in enumerate(order, start=1):
        samples = [r for r in rows if int(r['block']) == block]
        if [int(r['sample']) for r in samples] != list(range(1, 31)):
            raise ValueError(f'{name}: incomplete block {block}')
        for row in samples:
            if not (row[key] == label and 3 < float(row['changed_percent']) <= 100
                    and 0 < float(row['ms']) < float('inf')):
                raise ValueError(f'{name}: invalid sample {row}')
            groups[label].append(float(row['ms']))
    if sum(map(len, groups.values())) != len(rows):
        raise ValueError(f'{name}: unexpected block')
    for label, values in groups.items():
        # Nearest-rank p95; the median averages the two middle observations.
        rank = (95 * len(values) + 99) // 100
        print(f'{name} {label}: n={len(values)}, median {median(values):.3f} ms, '
              f'p95 {sorted(values)[rank - 1]:.2f} ms')


if __name__ == '__main__':
    summarize('selection.csv', 'app', ['macOS Finder', 'Moonframe'])
    summarize('before-after.csv', 'revision', ['7d94d312', '6ce0929f', '6ce0929f', '7d94d312'])
