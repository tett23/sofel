from pathlib import Path
from struct import unpack_from

root = Path(__file__).resolve().parents[3]
data_root = root / '.worktrees/hb-ft-2x-native-empty-glyph-zone/target/testdata'
fonts = [
 ('Roboto', 'harfbuzz/perf/fonts/Roboto-Regular.ttf'),
 ('Comfortaa', 'harfbuzz/test/subset/data/fonts/Comfortaa-Regular-new.ttf'),
 ('NotoNastaliqUrdu', 'harfbuzz/perf/fonts/NotoNastaliqUrdu-Regular.ttf'),
 ('RobotoFlex', 'harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf'),
 ('SourceSerifVariable', 'harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf'),
]
for name, path in fonts:
    data = (data_root / path).read_bytes()
    num_tables = unpack_from('>H', data, 4)[0]
    tables = {}
    for i in range(num_tables):
        tag, _, offset, length = unpack_from('>4sIII', data, 12 + 16*i)
        tables[tag] = data[offset:offset+length]
    head, maxp, loca, glyf = (tables[tag] for tag in (b'head', b'maxp', b'loca', b'glyf'))
    fmt = unpack_from('>h', head, 50)[0]
    n = unpack_from('>H', maxp, 4)[0]
    offsets = [unpack_from('>H', loca, 2*i)[0]*2 if fmt == 0 else unpack_from('>I', loca, 4*i)[0] for i in range(n+1)]
    slots = set()
    budget_bytes = 4096*8 + 8 + 128
    count = dict(empty=0, composite=0, instructed=0, eligible=0, large=0, collision=0, budget=0, admitted=0, truncated=0)
    for glyph in range(n):
        a,b=offsets[glyph:glyph+2]
        if b<=a or a>=len(glyf):
            count['empty']+=1; continue
        g=glyf[a:min(b,len(glyf))]
        if len(g)<12:
            count['truncated']+=1; continue
        contours=unpack_from('>h',g,0)[0]
        if contours<=0:
            count['composite']+=1; continue
        if len(g)<12+2*contours:
            count['truncated']+=1; continue
        points=unpack_from('>H',g,10+2*(contours-1))[0]+1
        ins_len=unpack_from('>H',g,10+2*contours)[0]
        if ins_len:
            count['instructed']+=1; continue
        count['eligible']+=1
        payload=9*points+2*contours+72
        if payload>3968:
            count['large']+=1; continue
        slot=glyph%4096
        if slot in slots:
            count['collision']+=1; continue
        reserved = payload + 64
        if budget_bytes + reserved > 4*1024*1024:
            count['budget']+=1; continue
        budget_bytes += reserved
        slots.add(slot)
        count['admitted']+=1
    print(name, 'total',n,*[f'{key}={value}' for key,value in count.items()], f'bytes={budget_bytes}')
