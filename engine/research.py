"""Bounded extension of the G15 operator. Allocation receives measured bins only."""
import sys
from trials import *
SEEDS=(16001,16007,16033,16061,16069,16087)
ARMS=('random','strata','restart','objective','novelty','elite','reuse','combined')
VERSION='P16.1/'+V
def origin(seed,j):
    st=source(seed*100+j)
    rng=Random(stream(seed,0,2))
    st[0][0][0]=rng.choice([.9,1.,1.1])/G
    st[1][0]=rng.randint(1,5)
    return st
def settings(seed,index):
    rng=Random(stream(seed,index//5,3))
    order=rng.sample(range(5),5)
    r=Random(stream(seed,index,5))
    return order[index%5],r.randrange(5),r.choice([-16,-8,8,16])
def forcing(uid,lamp,delta):
    # Find the first compatible G15 stream key, without accessing any observation.
    for key in range(4096):
        if stream(key,uid,4)%5==lamp and stream(key,uid+1,1)%41==delta+20:return key
    raise ValueError('stream unresolved')
def geometry(z):return math.dist(z[0][1:3],z[1][1:3])
def features(st):
    z,c=st
    return [int(c[2]*1000),round(1000*geometry(z))]
def archive(past):
    assert len(past)<=16
    cells={}
    for k,(cell,quality,_) in enumerate(past):
        tag=tuple(cell)
        if tag not in cells or quality>cells[tag][0]:cells[tag]=(quality,k)
    return [[*t,q,k] for t,(q,k) in sorted(cells.items())]
def choose(p,lot,obs,past):
    assert p in ARMS+('paired',) and len(obs)==2 and len(lot)==2
    elites=archive(past)
    x,d=obs
    goal=('explore','exploit','falsify')[len(past)%3] if p=='combined' else p
    out=[]
    for i in range(5):
        q=(6+i)*8_000_000_000//(d*d) # milli-exposure
        pred=[x*8//1000,d//1000,q//250]
        value=abs(x-500)*q
        distances=[sum(abs(u-v) for u,v in zip(pred,e[:3])) for e in elites]
        repeated=sum(e[:3]==pred for e in elites)
        hits=sum(a==i for _,_,a in past)
        near=min(distances,default=0)
        scores={'random':(int(i==lot[1]),),'restart':(int(i==lot[1]),),
            'strata':(int(i==lot[0]),),'paired':(int(i==lot[0]),),
            'objective':(value,), 'novelty':(near,value),
            'elite':(-repeated,max((e[4] for e,r in zip(elites,distances) if r<=1),default=0),value),
            'reuse':(hits,value),'explore':(-hits,near,value),
            'exploit':(sum(e[0]//2==pred[0]//2 and e[2]//4==pred[2]//4 for e in elites),hits,value),
            'falsify':(-abs(q-1000),-hits)}
        out.append(list(scores[goal]))
    return [goal,out,max(range(5),key=out.__getitem__)]
def describe(st,row,lamp):
    x,d=features(st)
    q=sum(float(t[4][-15]) for t in row['steps'])/4
    y=row['final'][1][2]
    return [[x*8//1000,d//1000,int(q*4),int(abs(st[1][2]-y)*64)],round(abs(st[1][2]-y)*1e6),lamp]
def packet16(st,steps):
    z=st[0]
    return [v for r in z for v in r[1:3]]+[r[0]*G for r in z[1:]]+z[1][3:]+list(map(float,steps[0][4][10:12]))
def orbit_score(packet,b,old=None):
    assert len(packet)==15
    line=exe(b,['g111','orbit16'],' '.join(map(str,packet)).encode()).split() if old is None else old
    assert len(line)==10 and line[-3]=='10000' and 0<int(line[-2])<262144 and 0<int(line[-1])<30e9
    # Separate Python reference. Restore one position from the initial acceleration.
    a=packet[:8];scores=[]
    for eps in [.25,0]:
        for mu in [.9,1.,1.1]:
            val=0
            for k in (0,1):
                g=math.fsum(([mu]+packet[8:11])[j]*(a[j*2+k]-a[2+k])/math.hypot(a[j*2]-a[2],a[j*2+1]-a[3],eps)**3 for j in [0,2,3])
                predicted=a[2+k]+(packet[11+k]+g/16)/8
                val+=(round(predicted*1e9)-round(packet[13+k]*1e9))**2
            scores.append(val)
    assert list(map(int,line[:7]))==scores+[sum(1<<i for i,v in enumerate(scores) if v==min(scores))]
    return line
def encounter(seed,plan,n,j,prior,past,s,old=None,live=False):
    start=clock();p,ind,h,v=plan
    assert n in (6,16) and 0<=j<n and len(past)==j
    uid=0 if ind else j
    st=origin(seed,j if ind else 0) if ind or not j else prior['initial']
    slot,roll,delta=settings(seed,j)
    t=clock()
    obs=features(st)
    action=choose(p,[slot,roll],obs,past)
    lamp=action[-1]
    key=forcing(uid,lamp,delta if v else 0)
    planning=clock()-t
    cfg=dict(seed=key,ticks=32 if uid%2 else 64,window='expand',observer=12,limit=16,
             cap=n,mode='merge' if j<n-1 else 'retain')
    node=fresh(dict(initial=st))[0] if ind or not j else prior
    rec,q=advance(cfg,[node],s,uid,uid+1,None if old is None else old['event'],live)
    assert len(q)==int(j<n-1)
    data=packet16(st,rec['steps'])
    orbit=orbit_score(data,s.budget,None if old is None else old['gravity'])
    assert int(orbit[6])==1<<[.9,1.,1.1].index(round(st[0][0][0]*G,1))
    t=clock()
    item=describe(st,rec,lamp)
    cells=archive(past+[item])
    management=clock()-t
    # Fixed controller charge covers at most 4096 stream trials, 16 elites and five choices.
    costs=[planning,management,clock()-start] if old is None else old['ns']
    assert len(costs)==3 and all(metric(t) for t in costs) and sum(costs[:2])<=costs[2]
    row=dict(index=j,origin=j if ind else 0,forecast=[obs,[slot,roll],action],key=key,event=rec,
             input=data,gravity=orbit,descriptor=item,elites=cells,
             reserved=rec['reserved']+10000+30000,ns=costs)
    assert len(pack(row))<131072
    if old is not None:assert pack(old)==pack(row)
    return row,(q or [None])[0]
def normalized(row):
    return {**row,'event':canonical(row['event']),'gravity':row['gravity'][:-2],'ns':None}
