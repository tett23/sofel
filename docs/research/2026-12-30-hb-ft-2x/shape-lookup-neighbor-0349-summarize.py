#!/usr/bin/env python3
from pathlib import Path
from statistics import median
from math import exp, log

raw = Path(__file__).parent / 'raw'
rows = {}
for rep in (1, 2, 3):
    for side in ('base', 'trial'):
        path = raw / f'shape-0349-{side}-paired-{rep}.tsv'
        for line in path.read_text().splitlines():
            fields = line.split('\t')
            key = (fields[0], fields[1])
            rows.setdefault(key, {})[(rep, side)] = {
                'ns': float(fields[3]),
                'cycles': float(fields[4]),
                'instructions': float(fields[5]),
                'hb_ns': float(fields[9]),
                'hb_cycles': float(fields[10]),
                'hb_instructions': float(fields[11]),
            }
print('font\titem\tbase_cycles\ttrial_cycles\ttrial/base_cycles\ttrial/base_instructions\tbase/HB_cycles\ttrial/HB_cycles\ttrial/base_ns\ttrial/HB_all_reps_le_0.5')
warm_ratios = []
for (font, item), samples in rows.items():
    assert len(samples) == 6, (font, item, len(samples))
    base = [samples[(r, 'base')] for r in (1, 2, 3)]
    trial = [samples[(r, 'trial')] for r in (1, 2, 3)]
    bc = median(x['cycles'] for x in base)
    tc = median(x['cycles'] for x in trial)
    bi = median(x['instructions'] for x in base)
    ti = median(x['instructions'] for x in trial)
    bn = median(x['ns'] for x in base)
    tn = median(x['ns'] for x in trial)
    bhr = median(x['cycles'] / x['hb_cycles'] for x in base)
    thr = median(x['cycles'] / x['hb_cycles'] for x in trial)
    all2x = all(x['cycles'] / x['hb_cycles'] <= 0.5 for x in trial)
    if item.startswith('shaping '):
        warm_ratios.append(tc / bc)
    print(f'{font}\t{item}\t{bc:.0f}\t{tc:.0f}\t{tc / bc:.4f}\t{ti / bi:.4f}\t{bhr:.4f}\t{thr:.4f}\t{tn / bn:.4f}\t{int(all2x)}')
print(f'GEOMEAN warm trial/base cycles\t{exp(sum(log(x) for x in warm_ratios) / len(warm_ratios)):.4f}')
