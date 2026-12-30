import re,sys,subprocess,collections
f,binp,n=sys.argv[1],sys.argv[2],int(sys.argv[3])
txt=open(f).read(); load=re.search(r'Load Address:\s+(0x[0-9a-f]+)',txt).group(1)
g=txt[txt.index('Call graph:'):txt.index('Total number in stack')].split('\n')[1:]
st=[];leaf=collections.Counter();incl=collections.Counter()
rows=[]
for l in g:
    m=re.match(r'^([ +!:|]*)(\d+) (.*?)\s+\(in ([^)]+)\).*?\[(0x[0-9a-f]+)',l)
    if m: rows.append((len(m.group(1)),int(m.group(2)),m.group(3),m.group(4),m.group(5)))
for i,(d,c,name,lib,a) in enumerate(rows):
    kids=0
    for d2,c2,*_ in rows[i+1:]:
        if d2<=d: break
        if d2==min(x[0] for x in [(d2,)]) and d2==rows[i+1][0]: kids+=c2
    if c-kids>0: leaf[(a,name,lib)]+=c-kids
side=collections.Counter();tot=sum(leaf.values())
adrs=[a for a,_,_ in leaf]
out=subprocess.run(['atos','-i','-o',binp,'-l',load,'-f','/dev/stdin'],input='\n'.join(adrs),capture_output=True,text=True).stdout
blocks=out.split('\n\n')
fn=collections.Counter();ln=collections.Counter()
for (k,c),b in zip(leaf.items(),blocks):
    fn[k[1]]+=c
    ls=[re.sub(r'\(in [^)]*\) ','',x) for x in b.strip().split('\n')]
    ln[' < '.join(ls[:3])]+=c
print('total',tot,'load',load)
for k,c in fn.most_common(n): print('%5.1f%% %s'%(100*c/tot,k[:110]))
print('--- lines')
for k,c in ln.most_common(n): print('%5.1f%% %s'%(100*c/tot,k[:260]))
