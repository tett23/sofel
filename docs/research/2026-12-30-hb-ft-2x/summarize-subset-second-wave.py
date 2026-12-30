#!/usr/bin/env python3
"""Summarize fixed root ADR 0347 paired subset runs without altering raw TSV."""

import csv
import math
import statistics
from pathlib import Path


RAW = Path(__file__).with_name("raw")
RUNS = (1, 2, 3)
SIDES = ("control", "trial")
data = {}
keys = None
for side in SIDES:
    for run in RUNS:
        path = RAW / f"subset-second-wave-{side}-{run}.tsv"
        with path.open(newline="") as source:
            rows = list(csv.reader(source, delimiter="\t"))
        assert len(rows) == 75, (path, len(rows))
        current = [tuple(row[:2]) for row in rows]
        if keys is None:
            keys = current
        assert current == keys, path
        for row in rows:
            assert len(row) == 12, (path, row)
            assert all(float(row[i]) > 0 for i in (3, 4, 5, 9, 10, 11)), row
            data[side, run, tuple(row[:2])] = row


def geo(values):
    return math.exp(statistics.mean(math.log(value) for value in values))


def value(side, run, key, column):
    return float(data[side, run, key][column])


items = [key for key in keys if key[1] != "preprocess"]
assert len(items) == 72, len(items)
summary = {}
for label, column, reference in (
    ("ns", 3, 9),
    ("cycles", 4, 10),
    ("instructions", 5, 11),
):
    before = []
    after = []
    delta = []
    for key in items:
        before.append(statistics.median(value("control", run, key, column) / value("control", run, key, reference) for run in RUNS))
        after.append(statistics.median(value("trial", run, key, column) / value("trial", run, key, reference) for run in RUNS))
        delta.append(statistics.median(value("trial", run, key, column) for run in RUNS) / statistics.median(value("control", run, key, column) for run in RUNS))
    summary[label] = (geo(before), geo(after), geo(delta))
    print(f"METRIC\t{label}\tcontrol_hb={summary[label][0]:.4f}\ttrial_hb={summary[label][1]:.4f}\ttrial_control={summary[label][2]:.4f}")

strong_before = 0
strong_after = 0
large_regressions = 0
for key in items:
    before = [value("control", run, key, 4) / value("control", run, key, 10) for run in RUNS]
    after = [value("trial", run, key, 4) / value("trial", run, key, 10) for run in RUNS]
    own = statistics.median(value("trial", run, key, 4) for run in RUNS) / statistics.median(value("control", run, key, 4) for run in RUNS)
    strong_before += max(before) <= 0.5
    strong_after += max(after) <= 0.5
    large_regressions += own > 1.1
    print(f"ITEM\t{key[0]}\t{key[1]}\tcontrol_hb={statistics.median(before):.6f}\ttrial_hb={statistics.median(after):.6f}\ttrial_range={min(after):.6f}..{max(after):.6f}\ttrial_control={own:.6f}")
print(f"THRESHOLD\tall_runs_le_half_control={strong_before}\tall_runs_le_half_trial={strong_after}\tlarge_own_regressions={large_regressions}")
for run in RUNS:
    hb = geo(value("trial", run, key, 4) / value("trial", run, key, 10) for key in items)
    print(f"RUN\t{run}\ttrial_hb_cycles={hb:.4f}")
