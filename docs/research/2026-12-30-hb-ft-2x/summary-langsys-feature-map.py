from pathlib import Path
from statistics import median
from math import exp, log
root=Path('/Users/tett23/repositories/src/github.com/tett23/sofel/docs/research/2026-12-30-hb-ft-2x/raw')
data={}
for side in ('control','trial'):
 for rep in (1,2,3):
  for line in (root/f'langsys-feature-map-{side}-{rep}.measure').read_text().splitlines():
   kind,*parts=line.split()
   d=dict(p.split('=',1) for p in parts)
   data[side,rep,d['case'],d['variant'],d['route'],kind]=d
cases=('roboto','devanagari','gulzar','duployan')
valid=[]
rows=['case\tvariant\tcontrol_B_HB\ttrial_B_HB\tB_cycle_trial_control\tB_instr_trial_control\tcold_prep_control_ns\tcold_prep_trial_ns\tcold_build_control_ns\tcold_build_trial_ns\theap_control_bytes\theap_trial_bytes']
for case in cases:
 for variant in ('base','alternate'):
  if case=='gulzar' and variant=='alternate':continue
  def med(side,route,kind,key):
   return median(int(data[side,rep,case,variant,route,kind][key]) for rep in (1,2,3))
  def bh(side):
   return median(int(data[side,rep,case,variant,'B','PAIRED']['cycles'])/int(data[side,rep,case,variant,'HB','PAIRED']['cycles']) for rep in (1,2,3))
  cb, tb=med('control','B','PAIRED','cycles'),med('trial','B','PAIRED','cycles')
  ci, ti=med('control','B','PAIRED','instructions'),med('trial','B','PAIRED','instructions')
  valid.append((tb/cb,ti/ci,bh('control'),bh('trial')))
  rows.append(f'{case}\t{variant}\t{bh("control"):.4f}\t{bh("trial"):.4f}\t{tb/cb:.4f}\t{ti/ci:.4f}\t{med("control","B","MEASURE","cold_prep_ns")}\t{med("trial","B","MEASURE","cold_prep_ns")}\t{med("control","B","MEASURE","cold_build_ns")}\t{med("trial","B","MEASURE","cold_build_ns")}\t{med("control","B","MEASURE","retained_heap_bytes")}\t{med("trial","B","MEASURE","retained_heap_bytes")}')
p=root/'langsys-feature-map-summary.tsv';p.write_text('\n'.join(rows)+'\n')
print('\n'.join(rows))
print('geomean B self cycle',exp(sum(log(x[0]) for x in valid)/len(valid)))
print('geomean B self instructions',exp(sum(log(x[1]) for x in valid)/len(valid)))
print('geomean B/HB control trial',*[exp(sum(log(x[i]) for x in valid)/len(valid)) for i in (2,3)])
