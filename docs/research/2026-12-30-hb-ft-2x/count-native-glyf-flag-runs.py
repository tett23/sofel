#!/usr/bin/env python3
"""Count compressed flag runs for the five fixed native v40 benchmark fonts."""

from collections import Counter
from pathlib import Path
import struct
import sys


def u16(data, at):
    return struct.unpack_from(">H", data, at)[0]


def i16(data, at):
    return struct.unpack_from(">h", data, at)[0]


def u32(data, at):
    return struct.unpack_from(">I", data, at)[0]


def tables(sfnt):
    result = {}
    for i in range(u16(sfnt, 4)):
        at = 12 + 16 * i
        name, _, start, length = struct.unpack_from(">4sIII", sfnt, at)
        assert start + length <= len(sfnt)
        result[name] = memoryview(sfnt)[start:start + length]
    return result


def counts(sfnt):
    by_tag = tables(sfnt)
    num_glyphs = u16(by_tag[b"maxp"], 4)
    long_loca = i16(by_tag[b"head"], 50) == 1
    loca, glyf = by_tag[b"loca"], by_tag[b"glyf"]
    slots = [u32(loca, i * 4) if long_loca else 2 * u16(loca, i * 2)
             for i in range(num_glyphs + 1)]
    stats = Counter(total_glyphs=num_glyphs)
    for start, end in zip(slots, slots[1:], strict=False):
        assert 0 <= start <= end <= len(glyf)
        if start == end:
            continue
        data = glyf[start:end]
        contours = i16(data, 0)
        if contours <= 0:
            continue
        cursor = 10 + contours * 2
        points = 1 + u16(data, cursor - 2)
        instructions = u16(data, cursor)
        cursor += 2 + instructions
        stats["simple_glyphs"] += 1
        stats["simple_points"] += points
        stats["no_instructions_points"] += points if instructions == 0 else 0
        covered = x_bytes = y_bytes = 0
        while covered < points:
            flag = data[cursor]
            cursor += 1
            length = 1
            if flag & 0x08:
                length += data[cursor]
                cursor += 1
            covered += length
            x_width = 1 if flag & 0x02 else (0 if flag & 0x10 else 2)
            y_width = 1 if flag & 0x04 else (0 if flag & 0x20 else 2)
            x_bytes += length * x_width
            y_bytes += length * y_width
            stats["runs"] += 1
            stats["long_runs"] += length > 1
            stats["long_run_points"] += length if length > 1 else 0
            stats[f"width_{x_width}_{y_width}"] += length
        assert covered == points and cursor + x_bytes + y_bytes <= len(data)
    return stats


root = Path(sys.argv[1])
fonts = [
    "harfbuzz/perf/fonts/Roboto-Regular.ttf",
    "harfbuzz/test/subset/data/fonts/Comfortaa-Regular-new.ttf",
    "harfbuzz/perf/fonts/NotoNastaliqUrdu-Regular.ttf",
    "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
    "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
]
keys = ["total_glyphs", "simple_glyphs", "simple_points", "no_instructions_points",
        "runs", "long_runs", "long_run_points"]
keys += [f"width_{x}_{y}" for x in range(3) for y in range(3)]
total = Counter()
print("font", *keys, "long_run_point_share", sep="\t")
for path in fonts:
    stats = counts((root / path).read_bytes())
    total.update(stats)
    print(Path(path).name, *(stats[k] for k in keys),
          f"{stats['long_run_points'] / stats['simple_points']:.6f}", sep="\t")
assert total["total_glyphs"] == 7749
print("total", *(total[k] for k in keys),
      f"{total['long_run_points'] / total['simple_points']:.6f}", sep="\t")
