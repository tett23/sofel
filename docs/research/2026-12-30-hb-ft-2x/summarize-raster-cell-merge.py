from pathlib import Path
from statistics import median
from sys import argv

for n in (int(value) for value in argv[1:]) if len(argv) > 1 else (100, 1000, 10000):
    values = {}
    for kind in ('baseline', 'trial'):
        for run in (1, 2, 3):
            path = Path(f'/private/tmp/sofel-0307-{kind}-{n}-{run}.out')
            lines = path.read_text().splitlines()
            pre = [line for line in lines if line.startswith(('FT_INTEGRATED_INPUT', 'FT_INTEGRATED_VERIFY'))]
            assert len(pre) == 3 and all('equal=true' in line for line in pre), (path, pre)
            assert f'eligible={ {100: 5, 1000: 40, 10000: 440}[n]}' in pre[0], path
            for side in ('sofel', 'hb_ft'):
                warm = []
                for line in lines:
                    if not line.startswith('FT_INTEGRATED_PAIR '):
                        continue
                    item = dict(field.split('=', 1) for field in line.split()[1:] if '=' in field)
                    if item['phase'] == 'warm' and item['side'] == side:
                        warm.append(tuple(int(item[key]) for key in ('cycles', 'instructions', 'ns')))
                assert len(warm) == 5, (path, side, len(warm))
                values[(kind, run, side)] = tuple(median(column) for column in zip(*warm))
    print('N', n, 'strict', {100: 5, 1000: 40, 10000: 440}[n], 'runs', 3, 'warm', 5)
    for kind in ('baseline', 'trial'):
        for side in ('sofel', 'hb_ft'):
            per = [values[(kind, run, side)] for run in (1, 2, 3)]
            print(kind, side, 'cycles/instructions/ns', *(round(median(column)) for column in zip(*per)))
    before = [values[('baseline', run, 'sofel')] for run in (1, 2, 3)]
    after = [values[('trial', run, 'sofel')] for run in (1, 2, 3)]
    print('trial/baseline', *(round(median(after[run][field] / before[run][field] for run in range(3)), 4) for field in range(3)))
    for kind in ('baseline', 'trial'):
        print(kind, 'sofel/hb_ft', *(round(median(values[(kind, run, 'sofel')][field] / values[(kind, run, 'hb_ft')][field] for run in (1, 2, 3)), 4) for field in range(3)))
