from collections import defaultdict
from pathlib import Path
from statistics import median
import sys

raw = Path(sys.argv[1])
rows = defaultdict(list)
for kind in ('control', 'trial'):
    for rep in (1, 2, 3):
        log = raw / f'plan-feature-in-place-{kind}-{rep}.txt'
        seen = set()
        for line in log.read_text().splitlines():
            if not line.startswith(('PAIRED ', 'MEASURE ')):
                continue
            measure, *fields = line.split()
            values = dict(field.split('=', 1) for field in fields)
            key = measure, values['case'], values['variant'], values['route']
            assert key not in seen, key
            seen.add(key)
            rows[(kind, *key)].append(values)
        assert len(seen) == 64, (log, len(seen))

def med(kind, record, case, variant, route, field):
    values = rows[(kind, record, case, variant, route)]
    assert len(values) == 3
    return median(int(row[field]) for row in values)

print('case\tvariant\troute\tequal_to_hb\tcontrol_warm_cycles\ttrial_warm_cycles\ttrial_control_cycles\tcontrol_hb_cycles\ttrial_hb_cycles\ttrial_control_ins\tcontrol_cold_cycles\ttrial_cold_cycles\ttrial_control_cold_cycles')
for case in ('roboto', 'devanagari', 'gulzar', 'duployan'):
    for variant in ('base', 'alternate'):
        equal = case != 'gulzar' or variant != 'alternate'
        for route in ('U', 'T', 'B', 'HB'):
            control = med('control', 'PAIRED', case, variant, route, 'cycles')
            trial = med('trial', 'PAIRED', case, variant, route, 'cycles')
            hb_control = med('control', 'PAIRED', case, variant, 'HB', 'cycles')
            hb_trial = med('trial', 'PAIRED', case, variant, 'HB', 'cycles')
            ci = med('control', 'PAIRED', case, variant, route, 'instructions')
            ti = med('trial', 'PAIRED', case, variant, route, 'instructions')
            ccold = med('control', 'MEASURE', case, variant, route, 'cold_cycles_per_call')
            tcold = med('trial', 'MEASURE', case, variant, route, 'cold_cycles_per_call')
            print(case, variant, route, equal, control, trial, f'{trial/control:.6f}',
                  f'{control/hb_control:.6f}' if equal else '',
                  f'{trial/hb_trial:.6f}' if equal else '', f'{ti/ci:.6f}',
                  ccold, tcold, f'{tcold/ccold:.6f}', sep='\t')
