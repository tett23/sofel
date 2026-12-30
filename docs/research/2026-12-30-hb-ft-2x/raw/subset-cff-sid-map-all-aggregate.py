from collections import defaultdict
from pathlib import Path
from statistics import median

raw = Path(__file__).parent
items = defaultdict(lambda: {"base": {}, "trial": {}})
for route in ("base", "trial"):
    for round_number in (1, 2, 3):
        path = raw / f"subset-cff-sid-map-all-{route}-{round_number}.tsv"
        lines = path.read_text().splitlines()
        assert len(lines) == 75, path
        for line in lines:
            col = line.split("\t")
            assert len(col) == 12, (path, line)
            items[(col[0], col[1])][route][round_number] = col
assert len(items) == 75

head = (
    "font", "item", "eligible", "cycles_trial_base", "instructions_trial_base",
    "ns_trial_base", "cycles_hb_base", "cycles_hb_trial", "cycles_hb_trial_all_le_half",
)
rows = []
groups = defaultdict(list)
for (font, item), record in items.items():
    assert len(record["base"]) == len(record["trial"]) == 3
    ratios = {}
    for name, index in (("ns", 3), ("cycles", 4), ("instructions", 5)):
        base = [float(record["base"][i][index]) for i in (1, 2, 3)]
        trial = [float(record["trial"][i][index]) for i in (1, 2, 3)]
        ratios[name] = median(t / b for b, t in zip(base, trial))
    hb_base = [float(record["base"][i][4]) / float(record["base"][i][10]) for i in (1, 2, 3)]
    hb_trial = [float(record["trial"][i][4]) / float(record["trial"][i][10]) for i in (1, 2, 3)]
    eligible = not item.startswith("preprocess")
    row = (
        font, item, str(int(eligible)), f"{ratios['cycles']:.6f}",
        f"{ratios['instructions']:.6f}", f"{ratios['ns']:.6f}",
        f"{median(hb_base):.6f}", f"{median(hb_trial):.6f}",
        str(int(all(x <= 0.5 for x in hb_trial))),
    )
    rows.append(row)
    if eligible:
        groups[font].append(row)

rows.sort()
out = raw / "subset-cff-sid-map-all-summary.tsv"
out.write_text("\t".join(head) + "\n" + "\n".join("\t".join(row) for row in rows) + "\n")
print(f"items={len(rows)} eligible={sum(int(r[2]) for r in rows)}")
eligible_rows = [r for r in rows if int(r[2])]
print(f"cycles_ratio_median={median(float(r[3]) for r in eligible_rows):.6f}")
print(f"instructions_ratio_median={median(float(r[4]) for r in eligible_rows):.6f}")
print(f"hb_at_most_half_base_median={sum(float(r[6]) <= .5 for r in eligible_rows)}")
print(f"hb_at_most_half_median={sum(int(r[2]) and float(r[7]) <= .5 for r in rows)}")
print(f"hb_at_most_half_all_three={sum(int(r[2]) and int(r[8]) for r in rows)}")
print(f"cycles_regressions_over_five_percent={sum(float(r[3]) > 1.05 for r in eligible_rows)}")
for font, group in sorted(groups.items()):
    print(
        f"font={font} n={len(group)} "
        f"cycles_ratio_median={median(float(r[3]) for r in group):.6f} "
        f"regressions={sum(float(r[3]) > 1 for r in group)} "
        f"worst={max(float(r[3]) for r in group):.6f}"
    )
