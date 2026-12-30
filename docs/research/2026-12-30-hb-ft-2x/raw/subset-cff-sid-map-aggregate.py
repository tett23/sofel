from pathlib import Path
from statistics import median

raw = Path(__file__).parent
table = raw / "subset-cff-sid-map-summary.tsv"
rows = []
for metric, index in (("ns", 3), ("cycles", 4), ("instructions", 5)):
    base, trial = [], []
    for number in (1, 2, 3):
        values = []
        for route in ("base", "trial"):
            path = raw / f"subset-cff-sid-map-{route}-measure-{number}.tsv"
            lines = path.read_text().splitlines()
            assert len(lines) == 1, path
            cols = lines[0].split("\t")
            assert len(cols) == 12, path
            values.append(cols)
        base.append(values[0])
        trial.append(values[1])
    b = [float(cols[index]) for cols in base]
    t = [float(cols[index]) for cols in trial]
    hb_b = [float(cols[index + 6]) for cols in base]
    hb_t = [float(cols[index + 6]) for cols in trial]
    rows.append(
        (
            metric,
            f"{median(b):.1f}",
            f"{median(t):.1f}",
            f"{median(y / x for x, y in zip(b, t)):.6f}",
            f"{median(x / y for x, y in zip(b, hb_b)):.6f}",
            f"{median(x / y for x, y in zip(t, hb_t)):.6f}",
        )
    )
head = ("metric", "base_median", "trial_median", "paired_trial_base_ratio", "base_hb_ratio", "trial_hb_ratio")
table.write_text("\t".join(head) + "\n" + "\n".join("\t".join(r) for r in rows) + "\n")
print(f"wrote={table} rows={len(rows)}")
