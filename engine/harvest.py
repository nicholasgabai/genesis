"""Independent science checks on harvested generation records and the economics trial."""
from campaign import *
from flow import Q,plus,sub,mul,scale,rhs
from copy import deepcopy
from functools import lru_cache
import gzip
@lru_cache(4096)
def terminal(m,x,y,d,k):
    X,Y=[((u-d)*Q//1024,(u+d)*Q//1024) for u in (x,y)]
    K=(k*Q//1024,)*2
    for _ in range(16):
        p,r=[(a-Q//8,b+Q//8) for a,b in (X,Y)]
        assert max(map(abs,p+r))<=2*Q
        a,b=rhs(m,p,r,K)
        assert max(map(abs,a+b))<=8*Q
        if m==0:
            exchange=scale(plus(mul(p,b),mul(r,a)),2)
            accel=sub(mul(K,a),exchange),sub(exchange,scale(b,4))
        else:
            slope=mul(tuple(3*z for z in p),p)
            accel=b,sub(sub((0,0),mul(K,a)),scale(plus(mul(slope,a),b),4))
        X,Y=[plus(plus(z,scale(v,64)),scale(w,8192)) for z,v,w in zip((X,Y),rhs(m,X,Y,K),accel)]
    return X+Y
def exhaustive(m,obs):
    scores=[sum(loss(terminal(m,x,y,d,k),[a,b]) for x,y,d,a,b in obs) for k in range(320,657,48)]
    v=min(scores)
    return [sum(1<<i for i,x in enumerate(scores) if x==v),v]
