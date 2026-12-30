from collections import Counter
from pathlib import Path
import re
import sys

source = Path(sys.argv[1])
counts = Counter()
seen = set()
ints = re.compile(r'-?\d+')
extract_our_advance = re.compile(r', (-?\d+)\)\)$')
extract_ft = re.compile(r'^ft=Ok\(FtNativeSnapshot \{ advance: (-?\d+), points: (\[.*?\]), raw_tags: (\[.*?\]), ends: (\[.*?\]) \}\)$')
for line in source.open():
    if not line.startswith('NATIVE_GLYPH\t'):
        continue
    _, font, light, glyph, ours, points, tags, ends, ft = line.rstrip().split('\t')
    identity = font, light, glyph
    assert identity not in seen
    seen.add(identity)
    group = font, light
    counts[group, 'total'] += 1
    parsed = extract_ft.fullmatch(ft)
    assert parsed, identity
    ft_advance, ft_points, ft_tags, ft_ends = parsed.groups()
    our_advance = extract_our_advance.search(ours).group(1)
    equal_geometry = (our_advance == ft_advance and
        ints.findall(points) == ints.findall(ft_points) and
        ints.findall(ends) == ints.findall(ft_ends))
    our_tags = list(map(int, ints.findall(tags)))
    their_tags = list(map(int, ints.findall(ft_tags)))
    equal_normalized = [tag & 3 for tag in our_tags] == [tag & 3 for tag in their_tags]
    if equal_geometry and equal_normalized:
        counts[group, 'exact'] += 1
    if equal_geometry and our_tags == their_tags:
        counts[group, 'exact_raw_tag'] += 1
    if not (equal_geometry and equal_normalized):
        counts[group, 'different'] += 1

assert len(seen) == 15498
columns = ('total', 'exact', 'exact_raw_tag', 'different')
print('font', 'light', *columns, sep='\t')
for group in sorted({group for group, _ in counts}):
    print(*group, *(counts[group, col] for col in columns), sep='\t')
