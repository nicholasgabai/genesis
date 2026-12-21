"""P16 campaign extension. Store only verified direct states as parents."""
from physical import *
BLOCKS=(17011,17027,17047)
def policy(j,quota):
    assert quota in (0,1,2)
    return 'combined' if (j==5 and quota or j==2 and quota==2) else 'novelty'

def verify_edge(seed,j,p,prior,rows):
    row=rows[j];ev=row['event']
    st=origin(seed,0) if not j else prior['initial']
    z,c=deepcopy(st)
    inputs,lot,decision=row['forecast']
    assert row['index']==ev['sequence']==ev['uid']==j and row['origin']==0
    assert ev['parent']==(j-1 if j else None) and ev['ids']==list(range(4)) and ev['dt']==.125
    assert inputs==[int(1000*c[2]),round(1000*math.dist(z[0][1:3],z[1][1:3]))]
    history={};counts=Counter()
    for i,h in enumerate(rows[:j+1]):
        cell,quality,lamp=h['descriptor'];cell=tuple(cell)
        if i==j:
            check_choice(p,history,counts,inputs,lot,decision)
            assert lamp==decision[-1]==independent(row['key'],j,4)%5
        counts[lamp]+=1
        if cell not in history or quality>history[cell][0]:history[cell]=(quality,i)
    assert row['elites']==[list(k)+list(history[k]) for k in sorted(history)]
    q=[];ys=[];probes=[]
    assert len(ev['steps'])==4
    for i,(t,a,l,vis,line,d) in enumerate(ev['steps']):
        assert t==(i+1)/8 and a==1+i/256 and l==(lamp+6)/8/a**2
        assert vis==[[k,*r[1:3]] for k,r in enumerate(z) if math.hypot(*r[1:3])<=12]
        c[1]=l
        (z,c),_=step([seed,4,64,None,0,1,256],[z,c],None,line)
        assert d==accounting(st[0],z)
        q.append(float(line[-15]));ys.append(c[2]);probes.append(probe(c,q[-1]))
    assert [z,c]==ev['final'] and probes==ev['probe'] and exhaustive(1,probes)==ev['flow'][2][0]
    assert reference_rank(st[1][2],q,.125,256,ys)==tuple(ev['ranks'][0][:2])
    assert row['descriptor']==[[inputs[0]//125,inputs[1]//1000,int(sum(q)),int(abs(st[1][2]-c[2])*64)],round(abs(st[1][2]-c[2])*1e6),lamp]
    assert row['input']==[u for a in st[0] for u in a[1:3]]+[a[0]*G for a in st[0][1:]]+st[0][1][3:]+list(map(float,ev['steps'][0][4][10:12]))
    orbit_score(row['input'],None,row['gravity'])
    assert len(ev['children'])==int(j<5) and row['reserved']==1420000+10000*(j<5)
    if j<5:
        child,=ev['children']
        assert child['ids']==ev['ids'] and child['mask']==15 and child['parent']==j
        assert child['uid']==j+1 and child['at']==.5 and child['initial'][1]==c
        assert partition(z,True)==[15] and ev['transfer']==balance([z,c],[child])
        scale=1+(independent(row['key'],j+1,1)%41-20)/1000
        assert child['scale']==scale and child['initial'][0]==birth(None,row['key'],j+1,[z,c],15,True,child['proof'])[0][0]
    return st

def rotate(z,sign):
    return [[m,(x-sign*y)/math.sqrt(2),(y+sign*x)/math.sqrt(2),
             (v-sign*w)/math.sqrt(2),(w+sign*v)/math.sqrt(2)] for m,x,y,v,w in z]

def proceed(seed,quota,b,rows,count,tape=None,save=None):
    s=session(dict(policy=2),'g16ram',Path('target/g16-no-disk'),b)
    past=[];prev=None;bad=set();aggregates=hits=0;peak=[0.,0.,0.];wrong=0
    assert len(rows)<=count<=6
    for j in range(count):
        p=policy(j,quota)
        old=rows[j] if j<len(rows) else None
        row,nxt=encounter(seed,(p,0,2,1),6,j,prev,past,s,old)
        if not old:rows.append(row)
        st=verify_edge(seed,j,p,prev,rows)
        past.append(row['descriptor']);prev=nxt
        if tape:
            ev=row['event'];hits+=ev['flow'][2][12][1]
            q=[];z=st[0];proposal={2:[],3:[]};observed=[]
            for tick in ev['steps']:
                # Refine unconstrained score intervals by retaining direct P14 authority.
                ref=[list(map(float,tick[4][3+i*6:8+i*6])) for i in range(4)]
                for mode in (2,3):
                    rot,h,e,*_=tape.phys(rotate(z,1),mode,8)
                    w=rotate(rot,-1)
                    peak=list(map(max,peak,[e,*errors(w,ref)]))
                    proposal[mode].append(tick[2]*32*(1/geometry(z)**2+1/geometry(w)**2))
                    aggregates+=h[1]
                    if not screen(e,*errors(w,ref)):bad.add('force'+str(mode))
                q.append(float(tick[4][-15]));z=ref
                observed.append(float(tick[4][-14]))
            # No outward score certificate. Every overlapping candidate remains live.
            exact=infer(st[1][2],q,.125,256,observed)
            assert exact[:2]==ev['ranks'][0][:2]
            for rates in proposal.values():
                trial=infer(st[1][2],rates,.125,256,observed)
                assert tuple(trial[:2])==reference_rank(st[1][2],rates,.125,256,observed)
                wrong+=trial[0]!=exact[0]
            if len(set(map(int,q)))>1:bad.add('reset')
            if any(abs(ev['steps'][0][2]-r[2])>.01 for r in ev['steps'][1:]):bad.add('lamp')
            if min(q)<1<=max(q):assert 'reset' in bad
            tape.bind(normalized(row))
        if save and not old:save(row)
    assert quota==2
    if tape and count==6:
        tape.add('family',[seed,quota,len(rows[-1]['elites']),sorted(bad),hits,aggregates,sum(r['reserved'] for r in rows)+24000000,wrong,*peak])
    return digest(pack(list(map(normalized,rows))))

class PhaseLog:
    """One transaction stages eight complete spatial comparisons plus the direct event."""
    def __init__(self,b,saved):
        self.b=b;self.saved=saved;self.i=0;self.new=[];self.sig=hashlib.sha256()
    def bind(self,x):self.sig.update(pack(x))
    def add(self,kind,data):
        assert kind=='family'
        self.bind(data)
    def phys(self,z,m,ticks):
        data=' '.join(map(str,[len(z),m,ticks,*sum(z,[])])).encode()
        i=self.i;self.i+=1
        if i<8*len(self.saved):
            line=self.saved[i//8][i%8]
        else:
            assert len(self.new)<8
            line=exe(self.b,['g111','space17'],data)
            self.new.append(line)
        self.bind(['space17',digest(data),line.split()[:-5]])
        return *evaluate(z,m,ticks,line),0,0
