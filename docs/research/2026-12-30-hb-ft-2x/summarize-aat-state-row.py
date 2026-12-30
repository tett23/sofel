#!/usr/bin/env python3
"""Summarize paired root ADR 0353 runs without changing their raw output."""

import re
import statistics
import sys
from pathlib import Path


RAW = Path(__file__).with_name("raw")
SIZES = (100, 1000, 10000)
ROUNDS = range(12)
METRICS = ("ns", "cycles", "instructions")


def read(mode, variant, rep):
    path = RAW / f"aat-state-row-{mode}-{variant}-{rep}.out"
    rows = {}
    for line in path.read_text().splitlines():
        if not line.startswith("FT_INTEGRATED_PAIR "):
            continue
        fields = dict(re.findall(r"([A-Za-z_]+)=([^ ]+)", line))
        if fields.get("phase") != mode:
            continue
        key = (int(fields["N"]), int(fields["round"]), fields["side"])
        assert key not in rows, (path, key)
        rows[key] = fields
    assert len(rows) == 72, (path, len(rows))
    return rows


print("kind\tmode\tsize\trep\tmetric\tbase_hb\ttrial_hb\ttrial_base\tbase_max\ttrial_max")
for mode in (sys.argv[1:] or ("fresh", "warm")):
    for size in SIZES:
        all_ratios = {"base": [], "trial": []}
        summary = {metric: [] for metric in METRICS}
        for rep in (1, 2, 3):
            versions = {variant: read(mode, variant, rep) for variant in ("base", "trial")}
            round_numbers = ROUNDS if mode == "fresh" else range(1, 13)
            for metric in METRICS:
                column = {}
                for variant in ("base", "trial"):
                    rows = versions[variant]
                    own = []
                    reference = []
                    ratios = []
                    for round_number in round_numbers:
                        self_row = rows[size, round_number, "sofel"]
                        hb_row = rows[size, round_number, "hb_ft"]
                        assert all(self_row[field] == hb_row[field] for field in ("ok", "fb", "err", "px", "pixel_sum"))
                        left = int(self_row[metric])
                        right = int(hb_row[metric])
                        assert left > 0 and right > 0
                        own.append(left)
                        reference.append(right)
                        ratios.append(left / right)
                    column[variant] = (statistics.median(own), statistics.median(ratios), max(ratios))
                    if metric == "cycles":
                        all_ratios[variant].extend(ratios)
                relative = column["trial"][0] / column["base"][0]
                summary[metric].append((column["base"][1], column["trial"][1], relative))
                print(f"PAIR\t{mode}\t{size}\t{rep}\t{metric}\t{column['base'][1]:.4f}\t{column['trial'][1]:.4f}\t{relative:.4f}\t{column['base'][2]:.4f}\t{column['trial'][2]:.4f}")
        for metric in METRICS:
            medians = [statistics.median(x) for x in zip(*summary[metric])]
            print(f"SUMMARY\t{mode}\t{size}\tall\t{metric}\t{medians[0]:.4f}\t{medians[1]:.4f}\t{medians[2]:.4f}\t-\t-")
        print(f"THRESHOLD\t{mode}\t{size}\tall\tcycles\t{sum(x <= 0.5 for x in all_ratios['base'])}/36\t{sum(x <= 0.5 for x in all_ratios['trial'])}/36\t-\t-\t-")
