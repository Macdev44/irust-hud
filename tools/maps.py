"""Refaz src/maps.bin e src/pits.bin a partir dos mapas de pista do iRacing.

    python tools/maps.py <pasta para os downloads> src/maps.bin src/pits.bin

Precisa do numpy. Baixa uma vez os desenhos públicos do iRacing; a lista de endereços vem de
github.com/meowmachine/racing-track-maps-vector. Pistas fora da lista, e a conferência do sentido, vêm do
irDashies (github.com/tariknz/irdashies, MIT). No fim lista o que merece ser olhado antes de publicar.
"""
import re,os,json,math,struct,sys,urllib.request
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
import xml.etree.ElementTree as ET
import numpy as np
D=sys.argv[1].rstrip('/\\')+'/'
N=256
TOK=re.compile(r'([MmLlHhVvCcSsQqTtAaZz])|([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)')
def arc(p,rx,ry,rot,large,sweep,q):
    if rx==0 or ry==0 or abs(p-q)<1e-9: return [q]
    f=math.radians(rot); e=complex(math.cos(f),math.sin(f)); z=(p-q)/2/e
    rx,ry=abs(rx),abs(ry); l=(z.real/rx)**2+(z.imag/ry)**2
    if l>1: rx*=math.sqrt(l); ry*=math.sqrt(l)
    k=max(0,(rx*rx*ry*ry-rx*rx*z.imag**2-ry*ry*z.real**2)/(rx*rx*z.imag**2+ry*ry*z.real**2))**.5*(1 if large!=sweep else -1)
    c=complex(k*rx*z.imag/ry,-k*ry*z.real/rx)
    a=math.atan2((z.imag-c.imag)/ry,(z.real-c.real)/rx); b=math.atan2((-z.imag-c.imag)/ry,(-z.real-c.real)/rx); d=b-a
    if sweep and d<0: d+=2*math.pi
    if not sweep and d>0: d-=2*math.pi
    m=max(2,int(abs(d)*max(rx,ry)/3)+1)
    return [(complex(rx*math.cos(a+d*i/m),ry*math.sin(a+d*i/m))+c)*e+(p+q)/2 for i in range(1,m+1)]
def path(d):
    """Cada subcaminho como lista de pontos (x+iy)."""
    # as flags do arco podem vir coladas: "0 01-10-10"
    d=re.sub(r'([Aa])([^A-Za-z]*)',lambda m:m[1]+arcs(m[2]),d)
    t=[(a,b) for a,b in TOK.findall(d)]; i=0; cmd=None; p=s=0j; prev=None; subs=[]; cur=[]
    def num():
        nonlocal i; v=float(t[i][1]); i+=1; return v
    def pt(rel): x=num(); y=num(); return complex(x,y)+(p if rel else 0)
    def bez(c):
        n=max(4,int(sum(abs(c[j+1]-c[j]) for j in range(len(c)-1))/3)+1); u=np.arange(1,n+1)/n; k=len(c)-1
        return list(sum(math.comb(k,j)*(1-u)**(k-j)*u**j*c[j] for j in range(k+1)))
    while i<len(t):
        if t[i][0]: cmd=t[i][0]; i+=1
        elif cmd in 'Mm': cmd='L' if cmd=='M' else 'l'
        r=cmd.islower(); C=cmd.upper()
        if C=='Z':
            if cur: cur.append(s); subs.append(cur); cur=[]
            p=s; prev=None; continue
        if C=='M':
            if len(cur)>1: subs.append(cur)
            p=s=pt(r); cur=[p]; prev=None; continue
        if not cur: cur=[p]
        c2=None
        if C=='L': q=[pt(r)]
        elif C=='H': x=num(); q=[complex(x+(p.real if r else 0),p.imag)]
        elif C=='V': y=num(); q=[complex(p.real,y+(p.imag if r else 0))]
        elif C=='C': a,c2,e=pt(r),pt(r),pt(r); q=bez([p,a,c2,e])
        elif C=='S': a=2*p-prev[1] if prev and prev[0] in 'CS' else p; c2,e=pt(r),pt(r); q=bez([p,a,c2,e])
        elif C=='Q': c2,e=pt(r),pt(r); q=bez([p,c2,e])
        elif C=='T': c2=2*p-prev[1] if prev and prev[0] in 'QT' else p; e=pt(r); q=bez([p,c2,e])
        elif C=='A': v=[num() for _ in range(5)]; q=arc(p,v[0],v[1],v[2],v[3]!=0,v[4]!=0,pt(r))
        cur+=q; p=q[-1]; prev=(C,c2)
    if len(cur)>1: subs.append(cur)
    return [np.array(x) for x in subs]
def arcs(a):
    n=r'\s*,?\s*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)'; f=r'\s*,?\s*([01])'
    return ' '.join(' '.join(m) for m in re.findall(n*3+f*2+n*2,a))
def transform(z,t):
    for k,v in reversed(re.findall(r'(\w+)\(([^)]*)\)',t or '')):
        v=[float(x) for x in re.split(r'[\s,]+',v.strip())]
        if k=='translate': z=z+complex(v[0],v[1] if len(v)>1 else 0)
        elif k=='rotate': c=complex(*v[1:3]) if len(v)>2 else 0; z=(z-c)*complex(math.cos(math.radians(v[0])),math.sin(math.radians(v[0])))+c
        elif k=='scale': z=z.real*v[0]+1j*z.imag*(v[1] if len(v)>1 else v[0])
        elif k=='matrix': z=z.real*complex(*v[:2])+z.imag*complex(*v[2:4])+complex(*v[4:])
        else: raise ValueError(k)
    return z
def shapes(f):
    if not os.path.exists(f):   # fora da lista de endereços: os mesmos desenhos, guardados pelo irDashies
        r=json.load(open(re.sub(r'svg/(\d+)-.*',r'ref/\1.json',f),encoding='utf8')); a=r['active']; m=r['startFinish']
        return [q for d in ((a['inside']+' '+a['outside'],) if '-active' in f else (m.get('line'),m.get('arrow'))) if d for q in path(d)]
    out=[]; root=ET.parse(f).getroot(); sym={e.get('id'):e for e in root.iter() if isinstance(e.tag,str) and e.tag.endswith('}symbol')}
    def walk(e,out=out):
        tag=e.tag.split('}')[-1] if isinstance(e.tag,str) else ''
        if tag in('defs','clipPath'): return
        g=lambda k: float(e.get(k,0))
        if tag=='path': z=path(e.get('d',''))
        elif tag in('polygon','polyline'): v=[float(x) for x in re.findall(r'[-+]?(?:\d+\.?\d*|\.\d+)',e.get('points',''))]; z=[np.array(v[::2])+1j*np.array(v[1::2])]
        elif tag=='rect': x,y,w,h=g('x'),g('y'),g('width'),g('height'); z=[np.array([complex(x,y),complex(x+w,y),complex(x+w,y+h),complex(x,y+h)])]
        elif tag=='line': z=[np.array([complex(g('x1'),g('y1')),complex(g('x2'),g('y2'))])]
        elif tag=='use' and (e.get('{http://www.w3.org/1999/xlink}href') or e.get('href'))[1:] in sym:
            z=[]; [walk(c,z) for c in sym[(e.get('{http://www.w3.org/1999/xlink}href') or e.get('href'))[1:]]]
        else: z=[]
        out.extend(transform(s,e.get('transform')) for s in z)
        for c in e: walk(c,out)
    walk(root); return out
def dense(z,closed=True):
    z=np.append(z,z[0]) if closed and abs(z[0]-z[-1])>1e-6 else z
    k=np.r_[True,np.abs(np.diff(z))>1e-9]; z=z[k]; return z,np.r_[0,np.cumsum(np.abs(np.diff(z)))]
def at(z,l,s): s=np.mod(s,l[-1]); return np.interp(s,l,z.real)+1j*np.interp(s,l,z.imag)
def nearest(z,l,p):
    a,b=z[:-1],z[1:]; d=b-a; u=np.clip(((p-a)*d.conj()).real/np.abs(d)**2,0,1); q=np.abs(a+u*d-p); i=q.argmin(); return q[i],l[i]+u[i]*abs(d[i])
def axis(z):
    # pelo contorno, não pelos vértices: curvas têm mais vértices que retas
    y,l=dense(z,len(z)>2); y=at(y,l*.999999,np.linspace(0,l[-1]*.999999,200)); y=y-y.mean()
    w,v=np.linalg.eigh(np.cov(y.real,y.imag)); u=complex(v[0,1],v[1,1]); r=lambda q:(q.max()-q.min()); a=(y/u); return u,r(a.real),r(a.imag)
def clean(z):
    """Sem os riscos e laços minúsculos que saem da borda e voltam ao mesmo ponto."""
    for k in range(60,1,-1):
        for i in np.flatnonzero(np.abs(z[k:]-z[:-k])<.05)[::-1]: z=np.delete(z,np.s_[i:i+k])
    return dense(z)
def onto(lines,p):
    """O ponto mais perto de cada p em qualquer uma das linhas."""
    a=np.concatenate([z[:-1] for z in lines]); d=np.concatenate([np.diff(z) for z in lines]); w=np.abs(d)**2; out=[]
    for q in np.array_split(p,8):
        f=a+np.clip(((q[:,None]-a)*d.conj()).real/w,0,1)*d; out.append(f[np.arange(len(q)),np.abs(f-q[:,None]).argmin(1)])
    return np.concatenate(out)
def middle(z,l,rest):
    """O meio da pista: à mesma distância da borda de fora e das outras. Usar a borda erra de 1 a 13 pixels."""
    z,l=clean(z); rest=[clean(y)[0] for y in rest]; p=at(z,l,np.arange(1000)/1000*l[-1]); m=(p+onto(rest,p))/2
    for _ in range(2): m=(onto([z],m)+onto(rest,m))/2
    return dense(m)
def ribbon(z,l):
    """Pista desenhada como uma fita só, cortada onde passa por baixo de si mesma: o meio dela, de ponta a ponta."""
    L=l[-1]; h=np.arange(1,400)/400*L/2; e=[(np.abs(at(z,l,c+h)-at(z,l,c-h)).mean(),c) for c in np.arange(0,L/2,L/4000)]
    best,c=min(e); h=np.linspace(0,L/2,4000); a=at(z,l,c+h)
    b=np.array([at(z,l,c-np.clip(h+k*L/8000,0,L/2)) for k in range(-80,81)])   # só procura o outro lado ali perto: a pista cruza
    b=b[np.abs(b-a).argmin(0),np.arange(4000)]; w=np.abs(b-a); k=np.flatnonzero(w>np.median(w)*.95)   # sem a tampa de cada ponta
    t=int(np.median(w)/L*8000); return best,dense(((a+b)/2)[k[0]+t:k[-1]+1-t])
# sem seta no desenho: sentido conhecido da pista (1 = horário na tela)
have=set()
FORA='143 261 358 385 386 506 216 217 240 246 247 290 295 306 388 398 399 472 581'.split()  # cruzamentos e ramais que o contorno não resolve
KNOWN={'319':1,'145':1,'146':1,'214':-1,'215':-1,'216':-1,'188':-1,'189':-1,'371':-1}
def convert(i):
    A=shapes(f'{D}svg/{i}-active.svg'); L=[dense(a) for a in A]; k=max(range(len(L)),key=lambda j:L[j][1][-1]); z,l=L[k]; note=[]
    if len(A)!=2: note.append(f'{len(A)} contornos')
    if len(A)==1 and i in have or i=='581':
        e,(z,l)=ribbon(z,l); note.append(f'fita {e:.0f} vão {abs(z[0]-z[-1]):.0f}')
    elif len(A)>1: z,l=middle(z,l,[y for j,(y,g) in enumerate(L) if j!=k and g[-1]>l[-1]*.05])   # o resto são riscos soltos
    M=shapes(f'{D}svg/{i}-start-finish.svg'); info=[]
    for m in M:
        u,a,b=axis(m); c=(m.real.max()+m.real.min())/2+1j*(m.imag.max()+m.imag.min())/2; info.append((a/max(b,.1),nearest(z,l,c)[0],c,a))
    thin=[j for j,x in enumerate(info) if x[0]>4]
    if not thin: return None,note+['sem linha']
    j=min(thin,key=lambda j:info[j][1]); far,s0=nearest(z,l,info[j][2])
    if far>25: note.append(f'linha a {far:.0f}')
    rest=[m for m in M if abs(m.mean()-M[j].mean())>1]   # há arquivos com a linha repetida
    if i in KNOWN:
        q=at(z,l,np.arange(N)/N*l[-1]); turn=np.sign((q.conj()*np.roll(q,-1)).imag.sum())
        return at(z,l,s0+turn*KNOWN[i]*np.arange(N)/N*l[-1]),note
    if not rest: return None,note+['sem seta']
    pts=np.concatenate([(lambda y,g: at(y,g*.999999,np.linspace(0,g[-1]*.999999,400)))(*dense(m)) for m in rest])
    u=axis(max(rest,key=lambda m:axis(m)[1]))[0] if len(rest)>1 else axis(rest[0])[0]
    g=rest[int(np.argmax([np.ptp(m.real)*np.ptp(m.imag) for m in rest]))]; sa=nearest(z,l,g.mean())[1]; t2=at(z,l,sa+15)-at(z,l,sa-15); t2/=abs(t2); t=at(z,l,s0+15)-at(z,l,s0-15); t/=abs(t)
    if abs((u*t.conjugate()).real)<.7: u=u*1j   # dardo quase quadrado: o eixo certo é o que acompanha a pista
    a=(pts/u).real; b=(pts/u).imag; lo,hi=a.min(),a.max(); bins=np.clip(((a-lo)/(hi-lo)*20).astype(int),0,19)
    w=[np.ptp(b[bins==n]) if (bins==n).any() else 0 for n in range(20)]; wide=lo+(np.argmax(w)+.5)/20*(hi-lo)
    tip=u if hi-wide>wide-lo else -u; cos=(tip*t.conjugate()).real; near=(tip*t2.conjugate()).real
    if cos*near<0:
        r=ref(i); q=at(z,l,s0+np.sign(near)*np.arange(N)/N*l[-1]); same=r is not None and np.abs(q-r).mean()<np.abs(at(z,l,s0-np.sign(near)*np.arange(N)/N*l[-1])-r).mean()
        note.append(f'setas discordam {cos:.2f} {near:.2f}, referência com a '+('seta' if same else 'largada')); cos=near if same else cos
    if abs(cos)<.8: note.append(f'seta torta {cos:.2f}')
    if abs((hi-wide)-(wide-lo))<.1*(hi-lo): note.append('ponta incerta')
    p=at(z,l,s0+np.sign(cos)*np.arange(N)/N*l[-1]); return p,note
def ref(i):
    f=f'{D}ref/{i}.json'
    if not os.path.exists(f): return None
    r=json.load(open(f,encoding='utf8'))
    try: s=max((dense(x) for x in path(r['active']['inside'])),key=lambda q:q[1][-1]); c=r['startFinish']['point']['length']; d=r['startFinish']['direction']
    except Exception as e: return None
    z,l=s; return at(z,l,c+(1 if d=='anticlockwise' else -1)*np.arange(N)/N*l[-1])
def dashes(S): S=[(z,l) for z,l in map(dense,S) if l[-1]>5]; return S,np.percentile([l[-1] for _,l in S],30)*1.4
def chain(S):
    """Pit desenhado tracejado: liga os traços de uma ponta à outra. A seta e a barra da saída valem como um ponto."""
    S,big=dashes(S); E=[]
    for z,l in S:
        q=at(z,l,np.arange(60)/60*l[-1]); a,b=np.unravel_index(np.abs(q[:,None]-q).argmax(),(60,60))
        E.append([q.mean()]*2 if l[-1]>big else [q[a],q[b]])
    E=np.array(E); n=len(E); gap=np.abs(E[:,None,:,None]-E[None,:,None,:]).min((2,3)); size=np.abs(E[:,0]-E[:,1])
    tree={0:[]}; best=[(gap[0,j],0) for j in range(n)]
    while len(tree)<n:
        j=min((j for j in range(n) if j not in tree),key=lambda j:best[j][0]); k=best[j][1]; tree[j]=[k]; tree[k].append(j)
        best=[min(best[m],(gap[j,m],j)) for m in range(n)]
    def far(a):
        way={a:[a]}; cost={a:size[a]}; todo=[a]
        for x in todo:
            for y in tree[x]:
                if y not in way: way[y]=way[x]+[y]; cost[y]=cost[x]+gap[x,y]+size[y]; todo.append(y)
        return way[max(cost,key=cost.get)]
    order=far(far(0)[-1]); out=[]
    for a,b in zip(order,order[1:]+order[-2:-1]):
        e=E[a] if np.abs(E[a][1]-E[b]).min()<=np.abs(E[a][0]-E[b]).min() else E[a][::-1]; out+=list(e if len(out)<2*n-2 or b!=order[-2] else e[::-1])
    return np.array(out)
PIT=32
MARGEM=.045
VERBOSE=False
SEM_PIT='12 436 504 550 558 568'.split()   # pit em pedaços que não se ligam, ou que cruzaria a pista no mapa
DOIS='293 296 556 582'.split()   # o iRacing desenha outro caminho junto: vale o pit do irDashies
def lane(i,p):
    """O pit da entrada até a saída, em PIT pontos, e em que ponto da volta ele começa e acaba."""
    f=f'{D}svg/{i}-pitroad.svg'; S=shapes(f) if i in have and i not in DOIS and os.path.exists(f) else []; z=chain(S) if S else np.array([])
    if not S and os.path.exists(f:=f'{D}ref/{i}.json'): z=np.array([complex(q['x'],q['y']) for q in json.load(open(f,encoding='utf8')).get('pitRoad') or []])
    if i in SEM_PIT or len(z)<2: return None
    z,l=dense(z,False); z=at(z,l*.999999,np.linspace(0,l[-1]*.999998,PIT))
    # sentido: o dos carros ao lado do pit; onde a pista se dobra e isso não basta, a seta e a barra, que ficam na saída
    y,l=dense(p); c=(z[1:]+z[:-1])/2; n=np.array([nearest(y,l,q) for q in c]); t=at(y,l,n[:,1]+3)-at(y,l,n[:,1]-3)
    flow=np.average((np.diff(z)*t.conj()).real/np.abs(np.diff(z)*t),weights=1/(n[:,0]+l[-1]*.01)); back=flow<0
    S,big=dashes(S) if S else (S,0); end=[np.abs(z-at(q,g,np.arange(60)/60*g[-1]).mean()).argmin() for q,g in S if g[-1]>big]
    if end and abs(flow)<.6: back=np.mean(end)<PIT/2
    if VERBOSE and end and back!=(np.mean(end)<PIT/2): print(i,'pit: seta e pista discordam',round(flow,2),end)
    if back: z=z[::-1]
    g=[nearest(y,l,q)[1] for q in z[[0,-1]]]; mid=at(y,l,np.array(g)); near=np.abs(mid-z[[0,-1]])<l[-1]*.02   # as pontas vão da borda até o meio da pista
    z,k=dense(np.r_[mid[:1][near[:1]],z,mid[1:][near[1:]]],False); z=at(z,k*.999999,np.linspace(0,k[-1]*.999998,120))
    # colado na pista ele sumiria debaixo dela: afasta até MARGEM do tamanho do mapa, para o lado em que já está
    n=np.array([nearest(y,l,q) for q in z]); m=at(y,l,n[:,1]); t=at(y,l,n[:,1]+3)-at(y,l,n[:,1]-3); t*=1j/np.abs(t); side=((z-m)*t.conj()).real
    room=MARGEM*max(np.ptp(p.real),np.ptp(p.imag)); keep=n[:,0]<room; side=np.sign(side[keep].sum() if keep.any() else 1)
    ramp=np.minimum(1,np.minimum(np.arange(120),np.arange(120)[::-1])*k[-1]/119/(3*room)); push=np.where(keep,m+t*side*np.maximum(room*ramp,np.where(np.sign(((z-m)*t.conj()).real)==side,n[:,0],0)),z)
    w=np.hanning(9); w/=w.sum(); z=np.r_[push[:1],np.convolve(np.pad(push,4,'edge'),w,'valid')[1:-1],push[-1:]]
    big=lambda q: max(np.ptp(q.real),np.ptp(q.imag))
    if big(p)<big(np.r_[p,z])*.65: return None   # pit longe da pista: para caber, o mapa encolheria demais
    z,k=dense(z,False); return at(z,k*.999999,np.linspace(0,k[-1]*.999998,PIT)),g[0]/l[-1],g[1]/l[-1]
def get(url,name):
    f=D+name
    if not os.path.exists(f):
        os.makedirs(os.path.dirname(f),exist_ok=True); data=urllib.request.urlopen(url,timeout=20).read(); open(f,'wb').write(data)
    return f
def download():
    raw='https://raw.githubusercontent.com/'
    text=open(get(raw+'meowmachine/racing-track-maps-vector/main/from-iracing/iracing-tracks-metadata.json','meta.json'),encoding='utf-8-sig').read()
    urls={i:u for u,i in re.findall(r'(https://members-assets\.iracing\.com/public/track-maps/[^/"]+/(\d+)-[^/"]+)',text)}
    tree=json.load(open(get('https://api.github.com/repos/tariknz/irdashies/git/trees/main?recursive=1','tree.json'),encoding='utf8'))['tree']
    refs=[x['path'] for x in tree if re.search(r'/tracks/by-id/\d+\.json$',x['path'])]
    jobs=[(f'{u}/{l}.svg',f'svg/{i}-{l}.svg') for i,u in urls.items() for l in ('active','start-finish','pitroad')]
    jobs+=[(raw+'tariknz/irdashies/main/'+p,'ref/'+p.rsplit('/',1)[1]) for p in refs]
    with ThreadPoolExecutor(8) as ex: list(ex.map(lambda j:get(*j),jobs))
    have.update(urls); return sorted(have|{p.rsplit('/',1)[1][:-5] for p in refs},key=int)
def known(urls): have.update(urls)
def steps(p,o,n):
    v=np.c_[p.real-o.real,p.imag-o.imag]; f=125/np.abs(np.diff(v,axis=0)).max(); d=np.diff(np.round(v*f).astype(int),axis=0)
    assert d.shape==(n-1,2) and np.abs(d).max()<=127
    return f,d.astype(np.int8).tobytes()
def pack(i,p): return int(i).to_bytes(2,'little')+steps(p,p[0],N)[1]
def pack_pit(i,p):
    """Número da pista, começo e fim na volta, primeiro ponto e tamanho do passo (na escala do mapa) e os passos."""
    if (r:=lane(i,p)) is None: return b''
    z,a,b=r; F=steps(p,p[0],N)[0]; f,d=steps(z,z[0],PIT); q=(z[0]-p[0])*F
    return struct.pack('<HHHfff',int(i),int(a*65535),int(b*65535),q.real,q.imag,F/f)+d
if __name__=='__main__':
    out=pits=b''
    ids=[i for i in download() if i not in FORA]
    with ProcessPoolExecutor(6,initializer=known,initargs=(have,)) as ex: done=list(ex.map(convert,ids,chunksize=4))
    for i,(p,note) in zip(ids,done):
        r=ref(i)
        if p is None: print(i,'FICOU FORA',note); continue
        if r is not None and (np.abs(p-r)/max(np.ptp(p.real),np.ptp(p.imag))).max()>.05: note.append('difere do irDashies')
        if set(note)-{'1 contornos','3 contornos'}: print(i,*note,sep='; ')
        out+=pack(i,p); pits+=pack_pit(i,p)
    open(sys.argv[2],'wb').write(out); open(sys.argv[3],'wb').write(pits); print(len(out)//512,'pistas,',len(pits)//(16+2*PIT),'com o pit')
