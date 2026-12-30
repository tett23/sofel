#!/usr/bin/env python3
"""Compare equally populated paired benchmark repetitions."""

import argparse
import csv
from pathlib import Path
from statistics import median


def load_repetitions(prefix):
    files = [Path(f"{prefix}-{index}.tsv") for index in range(1, 4)]
    repetitions = []
    for path in files:
        with path.open(newline="") as stream:
            rows = list(csv.reader(stream, delimiter="\t"))
        values = {(row[0], row[1]): row for row in rows}
        if not values or len(values) != len(rows):
            raise ValueError(f"{path}: expected nonempty unique benchmark rows")
        repetitions.append(values)
    if any(values.keys() != repetitions[0].keys() for values in repetitions):
        raise ValueError(f"{prefix}: repetitions cover different workloads")
    return repetitions


def paired_ratios(rows, changes, numerator, denominator):
    ratios = []
    for before, after in zip(rows, changes, strict=True):
        if after[numerator] and before[denominator]:
            ratios.append(float(after[numerator]) / float(before[denominator]))
    return ratios


def render(value):
    return f"{value:.6f}" if value is not None else ""


def summarize(baseline, trial):
    if baseline[0].keys() != trial[0].keys():
        raise ValueError("baseline and trial cover different workloads")
    yield (
        "font", "item", "cycles_after_before", "cycles_min", "cycles_max",
        "instructions_after_before", "ft_before", "ft_after", "hb_before", "hb_after",
    )
    for font, item in sorted(baseline[0]):
        rows = [values[font, item] for values in baseline]
        changes = [values[font, item] for values in trial]
        cycle_ratios = paired_ratios(rows, changes, 4, 4)
        instruction_ratios = paired_ratios(rows, changes, 5, 5)
        reference_ratios = [
            paired_ratios(side, side, 4, column)
            for column in (7, 10)
            for side in (rows, changes)
        ]
        yield (
            font, item, render(median(cycle_ratios)), render(min(cycle_ratios)),
            render(max(cycle_ratios)), render(median(instruction_ratios)),
            *(render(median(ratios) if ratios else None) for ratios in reference_ratios),
        )


if __name__ == "__main__":
    import sys

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline_prefix")
    parser.add_argument("trial_prefix")
    arguments = parser.parse_args()
    csv.writer(sys.stdout, delimiter="\t", lineterminator="\n").writerows(
        summarize(load_repetitions(arguments.baseline_prefix), load_repetitions(arguments.trial_prefix))
    )
