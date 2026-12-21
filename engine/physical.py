"""Matched experiments over G1 and the P14 SI response."""
from audit17 import *

CASES=('uniform','concentrated','moving','encounter','ratio')
MODES=('direct','native','fixed','adaptive')
RANK={1:'partition',2:'lazy',3:'queue',5:'prefix',7:'sort',8:'memo',9:'group'}

def fixture(seed,n,case):
    rng=Random(seed*10000+n)
    z=[]
    for i in range(n):
        x,y=[rng.uniform(-12,12) for _ in range(2)]
        v,w=[rng.uniform(-.05,.05) for _ in range(2)]
        mu=rng.uniform(.0001,.0003)
        if case=='concentrated':x/=50;y/=50
        if case=='moving':
            x=x/120+(9 if i%2 else -9);y=y/120+(9 if i%4<2 else -9)
            v-=.05*x;w-=.05*y
        if case=='encounter' and i<3:x=0;y=0 if i<2 else 1e-9
        if case=='ratio':mu=1 if i==0 else 1e-7
        z.append([mu/G,x,y,v,w])
    return z

def errors(z,w):
    return [distance([a[i:i+2] for a in z],[a[i:i+2] for a in w]) for i in (1,3)]
def drift17(z,w):
    a=energy(z);b=energy(w)
    assert a[0]==b[0]
    return [math.dist(a[1:3],b[1:3])/a[0],abs(a[3]-b[3])/a[0],abs(sum(a[4:])-sum(b[4:]))/a[0]]
def screen(e,p,v):
    return e<=.0001 and max(p,v)<=.00001
