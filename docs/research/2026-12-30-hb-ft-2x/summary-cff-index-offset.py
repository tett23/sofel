import csv
import math
import sys
from pathlib import Path
from statistics import median
raw=Path('docs/research/2026-12-30-hb-ft-2x/raw')
prefix=sys.argv[1] if len(sys.argv)>1 else "cff-index-offset"
data={}
for side in ('control','trial'):
 for rep in (1,2,3):
  with (raw/f'{prefix}-{side}-{rep}.tsv').open() as f:
   rows=list(csv.reader(f,delimiter='\t'))
  assert len(rows)==75
  for row in rows:
   key=tuple(row[:2]);data[side,rep,key]=row
keys=sorted(k for side,rep,k in data if side=='control' and rep==1 and k[1].startswith('subset '))
assert len(keys)==72
geomean=lambda v:math.exp(sum(math.log(x) for x in v)/len(v))
lines=['font\titem\tself_cycle_trial_control\tself_instr_trial_control\tcontrol_hb\ttrial_hb\ttrial_hb_le_half_reps']
for key in keys:
 v=lambda side,col:median(float(data[side,rep,key][col]) for rep in (1,2,3))
 ch=median(float(data['control',rep,key][4])/float(data['control',rep,key][10]) for rep in (1,2,3))
 th=median(float(data['trial',rep,key][4])/float(data['trial',rep,key][10]) for rep in (1,2,3))
 hits=sum(float(data['trial',rep,key][4])/float(data['trial',rep,key][10])<=.5 for rep in (1,2,3))
 lines.append('\t'.join([*key,f'{v("trial",4)/v("control",4):.6f}',f'{v("trial",5)/v("control",5):.6f}',f'{ch:.6f}',f'{th:.6f}',str(hits)]))
(raw/f'{prefix}-per-item-summary.tsv').write_text('\n'.join(lines)+'\n')
for side in ('control','trial'):
 per=[geomean([float(data[side,rep,k][4])/float(data[side,rep,k][10]) for k in keys]) for rep in (1,2,3)]
 print(side,'per_process_hb',*[f'{x:.6f}' for x in per],'median_item_geo',f'{geomean([median(float(data[side,rep,k][4])/float(data[side,rep,k][10]) for rep in (1,2,3)) for k in keys]):.6f}')
print('self_cycle_geo',f'{geomean([median(float(data["trial",rep,k][4]) for rep in (1,2,3))/median(float(data["control",rep,k][4]) for rep in (1,2,3)) for k in keys]):.6f}')
print('self_instr_geo',f'{geomean([median(float(data["trial",rep,k][5]) for rep in (1,2,3))/median(float(data["control",rep,k][5]) for rep in (1,2,3)) for k in keys]):.6f}')
print('stable_half',sum(all(float(data['trial',rep,k][4])/float(data['trial',rep,k][10])<=.5 for rep in (1,2,3)) for k in keys))
for k in keys:
 if 'SourceSansPro-Regular' in k[0] and 'subset (10 characters, retain-gids)' in k[1]:
  print('source_sans10',k,[float(data['trial',rep,k][4])/float(data['trial',rep,k][10]) for rep in (1,2,3)])
