"""S19 experimental issuer and independent coefficient / exhaustive loss audits."""
import math
import graph_verify as alg
from random import Random
from search19 import MODELS,ARMS,fit,ordering
Q=10**7
NODES=[alg.G.index(t) for t in ((0,0,0),(3,0,0),(8,0,1),(8,0,6),(9,0,1),(8,0,8))]
CASES='observed linear square quadratic reciprocal sine absent biased noisy constant dark scale missing outside'.split()

def polynomial(pairs):
    dims=alg.dims([5,2,0])[0]
    assert pairs and pairs==[[j,i] for i,p in enumerate(alg.poly) if p!=None and dims[i]!=None
                            for j in range(i) if dims[i]==dims[j] and alg.poly[j]==p]

def sensor(seed,rows,origin):
    if not rows:
        rng=Random(seed)
        return [(rng.uniform(.1,.8),rng.uniform(.4,2),None) for _ in range(24)],rng.randint(1,5)
    z,c=origin(seed,0)
    out=[]
    for row in rows:
        for _,_,lamp,_,line,_ in row['event']['steps']:
            x=c[2]-c[3]
            y,a,b=map(float,line[-15:-12])
            assert x>1e-6 and a>b
            flux=1024*x*(1-((a-b)/x)**(1/256))
            out.append((x,y,flux))
            c=[c[0],lamp,a,b]
    return out,c[0]

def observations(seed,source,g,case):
    rng=Random(seed+4923+CASES.index(case))
    k=dict(linear=0,square=1,quadratic=3,reciprocal=4,sine=5).get(case,2)
    a=rng.choice([6,8,10]) if case in CASES[1:6] else 8
    b=(rng.randint(1,5) if k else 0) if case in CASES[1:6] else g
    truth=MODELS.index((a,b,k)) if case!='absent' else None
    packet=[]
    for i,(x,y,z) in enumerate(source):
        if case=='constant':y=1.
        if case=='dark':y=0.
        if case=='outside':y=5.
        if case=='observed' and z!=None:value=64*z
        elif case=='absent':value=x*(8+math.exp(y))
        else:
            v=[0,x,y,y*y,1/y if y else 0,math.sin(y)][k]
            value=x*(a+b*v)
        if case=='biased' and i<16:value+=x*y*(1 if b<5 else -1)
        noise=rng.randint(-100,100) if case=='noisy' else 0
        packet.append([x,None if case=='missing' else y,round(value*Q)+noise])
    return packet,truth

def check_graph(raw,packet):
    lines=raw.splitlines()
    assert len(lines)==len(packet)
    features=[]
    for line,(x,y,_) in zip(lines,packet):
        cells=[v.split(':') for v in line.split()]
        assert [int(i) for i,v in cells]==NODES
        values=[None if v=='?' else float(v) for i,v in cells]
        expected=[x,x*x,x*y,x*(y*y),x/y if y>1e-10 else None,x*math.sin(y)]
        for u,v in zip(values,expected):
            if v==None or abs(v)>32:assert u==None
            else:assert u==v
        features.append([None if v==None else round(Q*v) for v in values])
    return features

def audit(packet,features,proofs,key,hint,limit):
    # Exhaustive independent finite reference, no incumbent pruning.
    catalog=[(a,b,k) for a in range(6,11,2) for k in range(6)
             for b in range(6) if (k==0)==(b==0)]
    assert MODELS==catalog and len(set(catalog))==78 and set(proofs)==set(ARMS)
    losses={}
    survivors=[]
    confirmed=[]
    for i,(a,b,k) in enumerate(catalog):
        errors=[None if f[k]==None else abs(t-a*f[0]-b*f[k])
                for f,(_,_,t) in zip(features,packet,strict=True)]
        if None in errors[:16]:continue
        losses[i]=[d*d for d in errors[:16]]
        if max(errors[:16])<=limit:
            survivors.append(i)
            if None not in errors[16:] and max(errors[16:])<=limit:confirmed.append(i)
    low=min(map(sum,losses.values()))
    winners=[i for i,l in losses.items() if sum(l)==low]
    for arm,(best,ties,cuts,first) in proofs.items():
        assert best==low and ties==winners and len(cuts)==len(losses)
        ids=ordering(arm,features[:16],losses,key,hint)
        assert sorted(ids)==list(losses) and first==ids[:8]
        ceiling=math.inf
        for i,t in zip(ids,cuts):
            m=ord(t)-64
            assert 1<=m<=16
            if m<16:
                assert arm!='full' and sum(losses[i][:m])>ceiling
            else:ceiling=min(ceiling,sum(losses[i]))
    return survivors,confirmed

def verdict(case,confirmed):
    if not confirmed:return 'contradicted'
    if case=='scale' or len(confirmed)>1:return 'ambiguous'
    return 'finite-fit'

def check_sensor(packet,source,name,truth,g,limit):
    for i,((u,v,z),(x,y,t)) in enumerate(zip(source,packet,strict=True)):
        assert u==x and (y==v or name in ('constant','dark'))
        if name=='absent':
            assert truth is None and abs(t-Q*x*(8+math.exp(y)))<=1
            continue
        a,b,k=MODELS[truth]
        if name=='observed':assert (a,b,k)==(8,g,2)
        if name=='biased' and i<16:b+=1 if b!=5 else -1
        model=(a*x+b*(0,x*x,x*y,x*y*y,x/y if y else 0,x*math.sin(y))[k])
        assert abs(t-Q*model)<=limit
        if name=='observed' and z!=None:assert abs(model-64*z)<1e-8

def changed(source,g,confirmed):
    answers=[]
    for dx,dy,rate,sub,bias in [(1,1,g,256,0),(1.01,1,g,256,0),(1,.5,g,256,0),
                                (1,1,g%5+1,256,0),(1,1,g,128,0),(1,1,g,256,.01)]:
        peak=0
        for x,y,_ in source[16:]:
            u,v=dx*x,dy*y
            assert 0<u<=1 and 0<v<=4
            diff=u
            for _ in range(sub):diff-=.25*(.125+rate*v/64)*diff/sub
            actual=round(Q*64*(4*sub*u*(1-(diff/u)**(1/sub))+bias))
            assert abs(actual-Q*(u*(8+rate*v)+64*bias))<=1
            if len(confirmed)==1:
                a,b,k=MODELS[confirmed[0]]
                assert k==2
                peak=max(peak,abs(actual-a*round(Q*u)-b*round(Q*u*v)))
        answers.append([sub,peak,len(confirmed)==1 and peak<=16])
    return answers
