#!/usr/bin/env python3
"""Summarize fresh integrated draws from paired one-run rounds."""

import argparse
import csv
import sys
from pathlib import Path
from statistics import median


def read_rounds(path: Path) -> dict:
    rounds = {}
    for line in path.read_text().splitlines():
        if not line.startswith("FT_INTEGRATED_PAIR "):
            continue
        row = dict(field.split("=", 1) for field in line.split() if "=" in field)
        if row["phase"] != "fresh" or row["batch"] != "1":
            raise ValueError(f"Incorrect measurement scope in {path}: {line}")
        sides = rounds.setdefault(int(row["N"]), {}).setdefault(int(row["round"]), {})
        side = row["side"]
        if side in sides:
            raise ValueError(f"Duplicate side in {path}: {line}")
        sides[side] = row

    for size in (100, 1000, 10000):
        if set(rounds[size]) != set(range(12)):
            raise ValueError(f"Expected 12 rounds in {path} for {size} characters")
        for sides in rounds[size].values():
            ours, ref = sides["sofel"], sides["hb_ft"]
            fields = ("seed", "ok", "fb", "err", "px", "pixel_sum")
            if any(ours[key] != ref[key] for key in fields):
                raise ValueError(f"Output summary differs in {path}: {sides}")
    return rounds


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prefix", type=Path)
    args = parser.parse_args()

    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(
        (
            "characters", "process", "metric", "sofel_median", "hb_ft_median",
            "pair_ratio_median", "pair_ratio_min", "pair_ratio_max",
        )
    )
    processes = [
        read_rounds(Path(f"{args.prefix}-{index}.out"))
        for index in range(1, 4)
    ]
    for size in (100, 1000, 10000):
        for metric in ("cycles", "instructions", "ns"):
            for index, process in enumerate(processes, start=1):
                pairs = [
                    (int(sides["sofel"][metric]), int(sides["hb_ft"][metric]))
                    for sides in process[size].values()
                ]
                ratios = [ours / ref for ours, ref in pairs]
                writer.writerow(
                    (
                        size, index, metric,
                        median(ours for ours, _ in pairs),
                        median(ref for _, ref in pairs),
                        f"{median(ratios):.6f}",
                        f"{min(ratios):.6f}",
                        f"{max(ratios):.6f}",
                    )
                )


if __name__ == "__main__":
    main()
