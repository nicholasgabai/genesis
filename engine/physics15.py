"""P15 receipts. SI states and the P14 synthetic cell keep their previous semantics."""
import sys
from operator14 import *
from compare import stable
V='P15.1/SI/P14.1/G1-E1-X1-S1/transfer1'
def stream(seed,occ,channel):
    # Independent reconstruction of universe::streams, first sample on a selected channel.
    def mix(x):
        m=2**64
        x=((x^(x>>30))*13787848793156543929)%m
        x=((x^(x>>27))*10723151780598845931)%m
        return x^(x>>31)
    return mix((mix(seed+occ*2**32+(channel+1)*2**56)+11400714819323198485)%2**64)
def source(seed):
    rng=Random(stream(seed,0,0))
    z=[]
    for j in range(2):
        r=rng.uniform(7.5,8.5);y=(-5.,5.)[j]
        z.extend([[1/G,-4.,y,0.,0.],[.001/G,r-4.,y,rng.uniform(.07,.09),rng.uniform(.29,.37)]])
    x=rng.uniform(.68,.86)
    return [z,[rng.randint(1,5),1.,x,1-x,0.]]
def members(mask):
    return [j for j in range(4) if mask>>j&1]
def partition(z,merge):
    result=[]
    for j in range(0,len(z),2):
        if 4<=math.dist(z[j][1:3],z[j+1][1:3])<=12:result.append(3<<j)
    if sum(result)!=(1<<len(z))-1:return []
    return [sum(result)] if merge else result
def authorize(z,groups):
    assert groups and len(groups)<=2
    slots=sum([members(k) for k in groups],[])
    assert slots==list(range(len(z))) and all(k in (3,12,15) for k in groups)
def birth(b,seed,occ,st,mask,vary,line=None,live=False):
    z,c=st
    indices=members(mask);a=[z[j] for j in indices]
    msg=' '.join(map(str,[15,seed,occ,int(vary),mask,*sum([[j,*z[j]] for j in indices],[])])).encode()
    if line is None or live:
        fresh=exe(b,['g111','birth15'],msg).split()
        if line is not None:assert line[:-2]==fresh[:-2]
        line=fresh if line is None else line
    assert len(line)==6+5*len(a) and line[0]=='B15' and line[-3]=='10000'
    assert 0<int(line[-2])<262144 and 0<int(line[-1])<30e9
    u,v=map(int,line[1:3])
    assert (u,v)==(stream(seed,occ,1),stream(seed,occ,4))
    s=1+(u%41-20)/1000 if vary else 1.
    child=[list(map(float,line[j:j+5])) for j in range(3,len(line)-3,5)]
    mass=sum(r[0] for r in a)
    center=[math.fsum(r[0]*r[j] for r in a)/mass for j in range(1,5)]
    # Check the inverse map and relative lengths independently of the native forward map.
    for p,t in zip(a,child):
        assert p[0]==t[0] and (vary or p==t)
        close(p[1:],[(t[j+1]-cm)*(s if j>=2 else 1/s)+cm for j,cm in enumerate(center)])
    for j in range(0,len(child),2):
        assert 4<=math.dist(child[j][1:3],child[j+1][1:3])<=12
    assert max(drift(a,child)[:2])<1e-10
    x=deepcopy(c) if mask&2 else []
    return [child,x],line,s
def balance(st,children):
    z,c=st
    pre=energy(z)
    totals=[sum(q) for q in zip(*(energy(ch['initial'][0]) for ch in children))]
    assert abs(pre[0]-totals[0])<1e-12*pre[0]
    assert [ch['initial'][1] for ch in children if ch['initial'][1]]==([c] if c else [])
    work=sum(totals[4:])-sum(pre[4:])
    expected=-pre[5]
    for ch in children:
        a=[z[j] for j in members(ch['mask'])];s=ch['scale']
        # Pairwise kinetic variance, independent of calculated barycenter.
        for i,r in enumerate(a):
            for p in a[:i]:
                mu=p[0]*r[0]
                expected+=mu*math.dist(p[3:],r[3:])**2*(s**-2-1)/(2*sum(t[0] for t in a))
                expected-=G*mu/math.hypot(s*math.dist(p[1:3],r[1:3]),.25)
    assert abs(work-expected)<1e-9*max(1,pre[4]-pre[5])
    return [pre,totals,work]
def accounting(start,end):
    d=drift(start,end)
    assert d[0]<1e-10 and d[1]<1e-10 and d[2]<.002,d
    return d
def view(z,ids,radius,h,scale):
    # Coordinates relative to a fixed origin. Detector is not the privileged audit stream.
    obs=[]
    for j,r in enumerate(z):
        x,y=r[1:3];d=math.hypot(x,y)
        close([x,y,r[3],r[4]],[x/(8*scale)*8*scale,y/(8*scale)*8*scale,r[3]/8*8,r[4]/8*8])
        close([r[0]],[r[0]*G/G])
        if d<=radius and d<=128*h:obs.append([ids[j],x,y])
    return obs
def rankall(x0,qs,ys,h,sub,rng):
    result=infer(x0,qs,h,sub,ys)
    assert tuple(result[:2])==reference_rank(x0,qs,h,sub,ys)
    order=list(range(1,6));rng.shuffle(order)
    scores=[]
    for k in order:
        scores.append(sum((round(x*1e6)-round(y*1e6))**2 for x,y in zip(forward(x0,qs,h,sub,k),ys)))
    assert sorted(k for k,s in zip(order,scores) if s==min(scores))==result[0]
    return [result,order,scores]
