from pathlib import Path
from statistics import median

raw = Path(__file__).parent
out = raw / "subset-small-0329-summary.tsv"
head = [
    "case",
    "metric",
    "control_median",
    "trial_median",
    "trial_control_ratio",
    "paired_ratio_median",
    "hb_ratio_control_median",
    "hb_ratio_trial_median",
]
rows = []
for case in ("sans10", "han10", "roboto42"):
    control = []
    trial = []
    for i in (1, 2, 3):
        values = []
        for route in ("control", "trial"):
            path = raw / f"subset-small-0329-{route}-{case}-measure-{i}.tsv"
            lines = path.read_text().splitlines()
            assert len(lines) == 1, path
            cols = lines[0].split("\t")
            assert len(cols) == 12, path
            values.append(cols)
        control.append(values[0])
        trial.append(values[1])
    for metric, index in (("ns", 3), ("cycles", 4), ("instructions", 5)):
        c = [float(cols[index]) for cols in control]
        t = [float(cols[index]) for cols in trial]
        paired = [y / x for x, y in zip(c, t)]
        hc = [float(cols[index]) / float(cols[index + 6]) for cols in control]
        ht = [float(cols[index]) / float(cols[index + 6]) for cols in trial]
        rows.append(
            [
                case,
                metric,
                f"{median(c):.1f}",
                f"{median(t):.1f}",
                f"{median(t) / median(c):.6f}",
                f"{median(paired):.6f}",
                f"{median(hc):.6f}",
                f"{median(ht):.6f}",
            ]
        )
out.write_text("\t".join(head) + "\n" + "\n".join("\t".join(row) for row in rows) + "\n")
print(f"wrote={out} rows={len(rows)}")
