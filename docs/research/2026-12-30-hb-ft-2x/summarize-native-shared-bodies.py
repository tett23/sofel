#!/usr/bin/env python3
"""Summarize the three paired root ADR 0343 runs without changing their raw data."""

import csv
import math
import statistics
from pathlib import Path

RAW = Path(__file__).with_name("raw")
RUNS = (1, 2, 3)
FLAVORS = ("base", "trial")
METRICS = ("ns", "cycles", "instructions")
data = {}
keys = None

for flavor in FLAVORS:
    for run in RUNS:
        path = RAW / f"native-shared-bodies-{flavor}-{run}.tsv"
        with path.open(newline="") as source:
            rows = list(csv.reader(source, delimiter="\t"))
        assert len(rows) == 25, (path, len(rows))
        current = [tuple(row[:2]) for row in rows]
        if keys is None:
            keys = current
        assert current == keys, path
        for row in rows:
            assert len(row) == 12, (path, row)
            values = tuple(float(value) if value else None for value in row[3:9])
            assert all(value is not None and value > 0 for value in values[:3]), row
            if "first load" not in row[1]:
                assert all(value is not None and value > 0 for value in values[3:]), row
            data[flavor, run, tuple(row[:2])] = values


def section(key):
    item = key[1]
    if "cold face" in item:
        return "cold face"
    if "first load" in item:
        return "first load"
    return "warm"


def geometric(values):
    return math.exp(statistics.mean(math.log(value) for value in values))


for group in ("warm", "cold face", "first load"):
    selected = [key for key in keys if section(key) == group]
    print(f"GROUP\t{group}\titems={len(selected)}")
    for metric, index in enumerate(METRICS):
        baseline = []
        trial = []
        relative = []
        for key in selected:
            before = statistics.median(data["base", run, key][metric] for run in RUNS)
            after = statistics.median(data["trial", run, key][metric] for run in RUNS)
            relative.append(after / before)
            if group != "first load":
                baseline.append(
                    statistics.median(
                        data["base", run, key][metric]
                        / data["base", run, key][metric + 3]
                        for run in RUNS
                    )
                )
                trial.append(
                    statistics.median(
                        data["trial", run, key][metric]
                        / data["trial", run, key][metric + 3]
                        for run in RUNS
                    )
                )
        print(
            "METRIC\t"
            + "\t".join(
                [
                    group,
                    index,
                    f"base_ft={geometric(baseline):.4f}" if baseline else "base_ft=NA",
                    f"trial_ft={geometric(trial):.4f}" if trial else "trial_ft=NA",
                    f"trial_base={geometric(relative):.4f}",
                ]
            )
        )
    if group == "first load":
        continue
    print("ITEM\tfont\ttarget\tbase_ft_cycles\ttrial_ft_cycles\ttrial_range\ttrial_base_cycles")
    for key in selected:
        before = [data["base", run, key][1] / data["base", run, key][4] for run in RUNS]
        after = [data["trial", run, key][1] / data["trial", run, key][4] for run in RUNS]
        base_cycles = statistics.median(data["base", run, key][1] for run in RUNS)
        trial_cycles = statistics.median(data["trial", run, key][1] for run in RUNS)
        target = "light" if key[1].endswith("light") else "normal"
        print(
            f"ITEM\t{key[0]}\t{target}\t{statistics.median(before):.4f}"
            f"\t{statistics.median(after):.4f}\t{min(after):.4f}..{max(after):.4f}"
            f"\t{trial_cycles / base_cycles:.4f}"
        )
    print(
        "THRESHOLD\t"
        + group
        + f"\tmedian_le_half={sum(statistics.median(data['trial', run, key][1] / data['trial', run, key][4] for run in RUNS) <= 0.5 for key in selected)}"
        + f"\tall_runs_le_half={sum(all(data['trial', run, key][1] / data['trial', run, key][4] <= 0.5 for run in RUNS) for key in selected)}"
    )
