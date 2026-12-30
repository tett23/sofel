#!/usr/bin/env python3
"""Summarize fixed workspace pairs without pooling unmatched rounds."""

import argparse
import csv
import sys
from pathlib import Path
from statistics import median


def read_pairs(path, ft_size):
    pairs = {}
    prefix = "FT_INTEGRATED_PAIR " if ft_size else "WORKSPACE_PAIR "
    for line in path.read_text().splitlines():
        if not line.startswith(prefix):
            continue
        row = dict(field.split("=", 1) for field in line.split() if "=" in field)
        if ft_size and int(row["N"]) != ft_size:
            continue
        side = row["side"] + "_reuse" if ft_size else row["side"]
        if side in {"sofel_reuse", "hb_ft_reuse"}:
            pairs.setdefault(row["phase"], {}).setdefault(side, {})[int(row["round"])] = row
    return pairs


def metrics(sides, include_reference):
    sofel = sides["sofel_reuse"]
    reference = sides["hb_ft_reuse"]
    if sofel.keys() != reference.keys():
        raise ValueError("Unmatched sofel and HB+FT rounds")
    for round_id, row in sofel.items():
        ref = reference[round_id]
        if any(row[key] != ref[key] for key in ("N", "seed", "ok", "fb", "err", "px", "pixel_sum")):
            raise ValueError(f"Correctness summaries differ during round {round_id}")
    result = [median(int(row[key]) for row in sofel.values()) for key in ("cycles", "instructions", "ns")]
    result.append(median(int(row["cycles"]) / int(reference[i]["cycles"]) for i, row in sofel.items()))
    if include_reference:
        result.extend(median(int(row[key]) for row in reference.values()) for key in ("cycles", "instructions", "ns"))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log_prefix", type=Path)
    parser.add_argument("--warm-rounds", type=int, default=5)
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--ft-size", type=int)
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    headers = ("mode", "phase", "process", "sofel_cycles", "sofel_instructions", "ns", "hb_ft_cycle_ratio")
    if args.reference:
        headers += ("hb_ft_cycles", "hb_ft_instructions", "hb_ft_ns")
    writer.writerow(headers)
    for mode in ("control", "trial"):
        by_phase = {}
        for process in range(1, 4):
            pairs = read_pairs(Path(f"{args.log_prefix}-{mode}-{process}.out"), args.ft_size)
            for phase, expected_count in (("cold", 1), ("warm", args.warm_rounds)):
                sides = pairs[phase]
                if any(len(side) != expected_count for side in sides.values()):
                    raise ValueError(f"Unexpected round count for {mode}/{process}/{phase}")
                values = metrics(sides, args.reference)
                by_phase.setdefault(phase, []).append(values)
                writer.writerow((mode, phase, process, *values[:3], f"{values[3]:.6f}", *values[4:]))
        for phase, processes in by_phase.items():
            values = [median(column) for column in zip(*processes)]
            writer.writerow((mode, phase, "median", *values[:3], f"{values[3]:.6f}", *values[4:]))


if __name__ == "__main__":
    main()
