#!/usr/bin/env python3
"""Compare the geometries of all fixed native loads within each process pair."""

import csv
from pathlib import Path
from statistics import geometric_mean
import sys


def read_rows(path):
    with path.open(newline="") as stream:
        rows = list(csv.reader(stream, delimiter="\t"))
    entries = {(row[0], row[1]): row for row in rows}
    if len(entries) != len(rows) or len(entries) != 25:
        raise ValueError(f"{path} must contain 25 distinct native loads")
    return entries


def group(item):
    if "cold face" in item:
        return "cold"
    if "first load" in item:
        return "first"
    return "warm"


def main(raw):
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(("pair", "group", "n", "self_cycles_trial_base", "self_instructions_trial_base",
                     "self_elapsed_trial_base", "trial_ft_cycles", "base_ft_cycles",
                     "trial_ft_half", "base_ft_half"))
    for rep in (1, 2, 3):
        base, trial = (
            read_rows(raw / f"native-geometry-lazy-{side}-{rep}.tsv")
            for side in ("base", "trial")
        )
        if base.keys() != trial.keys():
            raise ValueError(f"Benchmark keys differ in pair {rep}")
        for name in ("warm", "cold", "first"):
            keys = [key for key in base if group(key[1]) == name]
            own = [
                geometric_mean(float(trial[key][column]) / float(base[key][column]) for key in keys)
                for column in (4, 5, 3)
            ]
            references = [
                [float(rows[key][4]) / float(rows[key][7]) for key in keys]
                for rows in (trial, base)
            ] if name != "first" else []
            ratios = own + [geometric_mean(values) for values in references]
            half = [sum(value <= 0.5 for value in values) for values in references]
            writer.writerow((rep, name, len(keys), *(f"{value:.6f}" for value in ratios), *half))


if __name__ == "__main__":
    main(Path(__file__).with_name("raw"))
