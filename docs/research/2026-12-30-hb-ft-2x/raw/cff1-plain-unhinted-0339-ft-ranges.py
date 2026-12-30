from pathlib import Path
import csv
raw=Path('docs/research/2026-12-30-hb-ft-2x/raw')
print('font\titem\tbase_ft_1\tbase_ft_2\tbase_ft_3\ttrial_ft_1\ttrial_ft_2\ttrial_ft_3\ttrial_ft_min\ttrial_ft_max')
for font in ['SourceSansPro-Regular','NotoSerifMyanmar-Regular','SourceHanSans-Regular_subset']:
    for item in ['outline unscaled','outline 48px','raster 48px']:
        values={}
        for kind in ['base','trial']:
            values[kind]=[]
            for rep in [1,2,3]:
                rows=list(csv.reader((raw/f'cff1-plain-unhinted-{kind}-paired-{rep}.tsv').open(),delimiter='\t'))
                row=next(r for r in rows if r[0]==font and r[1]==item)
                values[kind].append(float(row[4])/float(row[7]))
        output=[font,item,*values['base'],*values['trial'],min(values['trial']),max(values['trial'])]
        print('\t'.join(f'{v:.6f}' if isinstance(v,float) else str(v) for v in output))
