"""Detached graph, scientific objective and archive audit."""
from fractions import Fraction
from research import *
from collections import Counter

def check_choice(policy,past,counts,obs,lot,decision):
    goal,scores,w=decision
    if policy=='combined':policy=['explore','exploit','falsify'][sum(counts.values())%3]
    assert goal==policy and len(scores)==5
    x,r=obs
    def key(i):
        q=int(1000*Fraction(6+i,8)*(8/Fraction(r,1000))**2)
        a=x//125;d=r//1000;e=q//250
        neighbor=lambda z:abs(a-z[0])+abs(d-z[1])+abs(e-z[2])
        distances=[neighbor(z) for z in past]
        quality=abs(500-x)*q
        near=min(distances,default=0)
        if policy in ('random','restart'):return [int(lot[1]==i)]
        if policy in ('strata','paired'):return [int(lot[0]==i)]
        if policy=='elite':
            return [-sum(dist==0 for dist in distances),max([0]+[v[0] for z,v in past.items() if neighbor(z)<=1]),quality]
        if policy=='objective':return [quality]
        if policy=='novelty':return [near,quality]
        if policy=='explore':return [-counts[i],near,quality]
        if policy=='exploit':
            return [sum(z[0]//2==x//250 and z[2]//4==q//1000 for z in past),counts[i],quality]
        if policy=='reuse':return [counts[i],quality]
        assert policy=='falsify'
        return [-abs(q-1000),-counts[i]]
    assert scores==list(map(key,range(5))) and scores.index(max(scores))==w
