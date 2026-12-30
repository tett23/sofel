#!/usr/bin/env python3
"""Summarize combined runs over the original benchmark keys and native v40 keys."""

import csv
from pathlib import Path
from statistics import geometric_mean, median
import sys


def read_tsv(path):
    with path.open(newline="") as stream:
        rows = list(csv.reader(stream, delimiter="\t"))
    entries = {(row[0], row[1]): row for row in rows}
    if len(entries) != len(rows):
        raise ValueError(f"{path} contains duplicate benchmark keys")
    return entries


def reference(results, key, column):
    values = []
    for rep in results:
        row = rep[key]
        if not row[column] or float(row[column]) <= 0:
            raise ValueError(f"missing reference {column} for {key}")
        values.append(float(row[4]) / float(row[column]))
    return values


def compare_groups(label, keys, results, baseline, native=False):
    print(label, len(keys))
    for column, name in [(3, "ns"), (4, "cycles"), (5, "instructions")]:
        change = [
            median(float(right[key][column]) / float(left[key][column])
                   for left, right in zip(*results, strict=True))
            for key in keys
        ]
        print(name, f"geo={geometric_mean(change):.6f}",
              f"improved={sum(value < 1 for value in change)}",
              f"regressed_gt_10pct={sum(value > 1.1 for value in change)}")
        if name == "cycles":
            for k, ratio in sorted(zip(keys, change, strict=True), key=lambda x: -x[1])[:5]:
                print("worst_cycles", f"{ratio:.6f}", *k, sep="\t")
    for column, name in [(7, "ft"), (10, "hb")]:
        eligible = [key for key in keys if (native and column == 7)
                    or (not native and baseline[key][column])]
        if not eligible:
            continue
        for kind, reps in zip(("control", "trial"), results, strict=True):
            ratios = [reference(reps, k, column) for k in eligible]
            print(name, kind, f"n={len(eligible)}",
                  f"geo={geometric_mean(median(r) for r in ratios):.6f}",
                  f"half_median={sum(median(r) <= .5 for r in ratios)}",
                  f"half_all={sum(max(r) <= .5 for r in ratios)}")


def main(raw, prefix="stacked-native-subset"):
    baseline = read_tsv(raw / "sofel-0309-all-trial-1.tsv")
    assert len(baseline) == 387
    results = [
        [read_tsv(raw / f"{prefix}-{kind}-{rep}.tsv") for rep in (1, 2, 3)]
        for kind in ("control", "trial")
    ]
    keys = sorted(baseline)
    all_keys = results[0][0].keys()
    assert all(rep.keys() == all_keys and baseline.keys() <= rep.keys()
               for side in results for rep in side)
    compare_groups("fixed_387", keys, results, baseline)
    for label, pick in [
        ("raster", lambda item: item.startswith("raster ")),
        ("autohint", lambda item: item.startswith("autohint ")),
        ("subset_output", lambda item: item.startswith("subset")),
        ("preprocess", lambda item: item == "preprocess"),
    ]:
        selected = [k for k in keys if pick(k[1])]
        if selected:
            compare_groups(label, selected, results, baseline)
    if prefix == "cff1-subset-native-composition":
        with (raw / "subset-second-wave-control-1.tsv").open(newline="") as stream:
            subset = [tuple(row[:2]) for row in csv.reader(stream, delimiter="\t")
                      if row[1] != "preprocess"]
        assert len(subset) == 72 and set(subset) <= all_keys
        fonts = ("SourceSansPro-Regular", "NotoSerifMyanmar-Regular",
                 "SourceHanSans-Regular_subset")
        items = ("outline unscaled", "outline 48px", "raster 48px")
        cff_eligible = [(font, item) for font in fonts for item in items]
        assert set(cff_eligible) <= all_keys
        for label, group, column in [
            ("subset_exact", subset, 10), ("cff1_exact", cff_eligible, 7),
        ]:
            compare_groups(label, group, results, baseline)
            for kind, reps in zip(("control", "trial"), results, strict=True):
                ratios = [reference(reps, key, column) for key in group]
                print("per_process_reference_geo", label, kind,
                      *(f"{geometric_mean(per_process):.6f}"
                        for per_process in zip(*ratios, strict=True)))
                if label == "cff1_exact":
                    for key, ratio in zip(group, ratios, strict=True):
                        print("cff1_item", kind, *key,
                              *(f"{value:.6f}" for value in ratio), sep="\t")
    native = sorted(k for k in all_keys if k[1].startswith("native hint")
                    and not k[1].endswith(("first load", "matched")))
    for cold in (False, True):
        group = [k for k in native if (" cold face " in k[1]) == cold]
        assert len(group) == 10
        compare_groups("native_cold" if cold else "native_warm", group,
                       results, baseline, native=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]), *sys.argv[2:])
