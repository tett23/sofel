import csv
from pathlib import Path
from statistics import median
from math import exp,log
raw=Path('docs/research/2026-12-30-hb-ft-2x/raw')
data={}
for side in ('control','trial'):
 for rep in (1,2,3):
  rows=list(csv.reader((raw/f'gvar-header-scan-lto-{side}-{rep}.tsv').open(),delimiter='\t'))
  assert len(rows)==6
  for row in rows:data[side,rep,tuple(row[:2])]=row
keys=sorted(k for side,rep,k in data if side=='control' and rep==1)
lines=['font\titem\tself_cycle_trial_control\tself_instr_trial_control\tcontrol_FT\ttrial_FT\ttrial_FT_reps']
for key in keys:
 m=lambda side,col:median(int(data[side,rep,key][col]) for rep in (1,2,3))
 ft=lambda side:median(int(data[side,rep,key][4])/int(data[side,rep,key][7]) for rep in (1,2,3))
 reps=[int(data['trial',rep,key][4])/int(data['trial',rep,key][7]) for rep in (1,2,3)]
 lines.append('\t'.join([*key,f'{m("trial",4)/m("control",4):.6f}',f'{m("trial",5)/m("control",5):.6f}',f'{ft("control"):.6f}',f'{ft("trial"):.6f}',','.join(f'{r:.6f}' for r in reps)]))
(raw/'gvar-header-scan-lto-summary.tsv').write_text('\n'.join(lines)+'\n')
print('\n'.join(lines))
valid=[k for k in keys if 'AdobeVF' not in k[0]]
gm=lambda vals:exp(sum(log(x) for x in vals)/len(vals))
print('four_self_cycle_geo',gm([median(int(data['trial',r,k][4]) for r in (1,2,3))/median(int(data['control',r,k][4]) for r in (1,2,3)) for k in valid]))
print('four_self_instr_geo',gm([median(int(data['trial',r,k][5]) for r in (1,2,3))/median(int(data['control',r,k][5]) for r in (1,2,3)) for k in valid]))
