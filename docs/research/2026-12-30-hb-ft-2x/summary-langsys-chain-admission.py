from pathlib import Path
from statistics import median
from math import exp, log
raw=Path('/Users/tett23/repositories/src/github.com/tett23/sofel/docs/research/2026-12-30-hb-ft-2x/raw')
data={}
for side in ('control','trial'):
 for rep in (1,2,3):
  for line in (raw/f'langsys-chain-admission-{side}-{rep}.measure').read_text().splitlines():
   kind,*parts=line.split()
   d=dict(p.split('=',1) for p in parts)
   data[side,rep,d['case'],d['variant'],d['route'],kind]=d
rows=['case\tvariant\twarm_B_HB_control\twarm_B_HB_trial\twarm_B_cycle_trial_control\twarm_B_instr_trial_control\tcold_B_cycle_control\tcold_B_cycle_trial\tcold_B_instr_control\tcold_B_instr_trial\tcold_prep_control_ns\tcold_prep_trial_ns\tcold_build_control_ns\tcold_build_trial_ns\theap_control_bytes\theap_trial_bytes']
valid=[]
for case in ('roboto','devanagari','gulzar','duployan'):
 for variant in ('base','alternate'):
  if case=='gulzar' and variant=='alternate':continue
  def med(side,route,kind,key):return median(int(data[side,rep,case,variant,route,kind][key]) for rep in (1,2,3))
  def bh(side):return median(int(data[side,rep,case,variant,'B','PAIRED']['cycles'])/int(data[side,rep,case,variant,'HB','PAIRED']['cycles']) for rep in (1,2,3))
  cb,tb=med('control','B','PAIRED','cycles'),med('trial','B','PAIRED','cycles')
  ci,ti=med('control','B','PAIRED','instructions'),med('trial','B','PAIRED','instructions')
  cc,tc=med('control','B','MEASURE','cold_cycles_per_call'),med('trial','B','MEASURE','cold_cycles_per_call')
  valid.append((tb/cb,ti/ci,bh('control'),bh('trial'),tc/cc))
  values=[case,variant,f'{bh("control"):.4f}',f'{bh("trial"):.4f}',f'{tb/cb:.4f}',f'{ti/ci:.4f}']
  for key in ('cold_cycles_per_call','cold_instructions_per_call','cold_prep_ns','cold_build_ns','retained_heap_bytes'):
   values.extend([str(med(side,'B','MEASURE',key)) for side in ('control','trial')])
  rows.append('\t'.join(values))
p=raw/'langsys-chain-admission-summary.tsv';p.write_text('\n'.join(rows)+'\n')
print('\n'.join(rows))
for title,index in [('warm B self cycle',0),('warm B self instructions',1),('B/HB control',2),('B/HB trial',3),('cold B self cycles',4)]:print(title,exp(sum(log(x[index]) for x in valid)/len(valid)))
for side in ('control','trial'):
 for rep in (1,2,3):
  b=int(data[side,rep,'gulzar','base','B','MEASURE']['cold_cycles_per_call'])
  hb=int(data[side,rep,'gulzar','base','HB','MEASURE']['cold_cycles_per_call'])
  print('GULZAR_COLD',side,rep,b,hb,b/hb)
