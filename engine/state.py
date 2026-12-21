"""P14 transaction binding and independent arithmetic."""
import sys,math
from campaign import exe,store,read,sync,chain
from memory import *
from harvest import exhaustive
G=6.67430e-11
def energy(z):
    k=sum(m*(v*v+w*w)/2 for m,x,y,v,w in z)
    u=sum(-G*m*p/math.sqrt((x-a)**2+(y-b)**2+.0625) for i,(m,x,y,*_) in enumerate(z) for p,a,b,*_ in z[:i])
    return [sum(r[0] for r in z),sum(m*v for m,x,y,v,w in z),sum(m*w for m,x,y,v,w in z),
            sum(m*(x*w-y*v) for m,x,y,v,w in z),k,u]
def acc(z):
    return [[math.fsum(G*p*(r[d]-a[d])/((r[1]-a[1])**2+(r[2]-a[2])**2+.0625)**1.5
            for j,r in enumerate(z) if i!=j for p in [r[0]]) for d in (1,2)] for i,a in enumerate(z)]
def drift(start,end):
    a,b=energy(start),energy(end)
    p=sum(m*math.hypot(v,w) for m,x,y,v,w in start)
    l=sum(m*abs(x*w-y*v) for m,x,y,v,w in start)
    return [math.dist(a[1:3],b[1:3])/max(1,p),abs(a[3]-b[3])/max(1,l),abs(sum(a[4:])-sum(b[4:]))/max(1,a[4]-a[5])]
def close(a,b):
    assert len(a)==len(b)
    for x,y in zip(a,b):assert math.isclose(x,y,abs_tol=2e-11,rel_tol=2e-11),(x,y)
def field(z,lamp):
    r=math.dist(z[0][1:3],z[1][1:3])
    assert 4<=r<=12
    return lamp*(8/r)**2
def packet14(cfg,st):
    _,n,steps,_,index,split,sub=cfg
    z,c=st
    assert n==len(z) and len(c) in (0,5)
    return ' '.join(map(str,['P14.1',n,steps,sub,split,index,int(bool(c)),*sum(z,[]),*c])).encode()
def step(cfg,st,b,line=None):
    msg=packet14(cfg,st);assert len(msg)<4096
    if line is None:line=exe(b,['g111','continuous'],msg).split()
    _,n,steps,_,index,split,sub=cfg
    h=8/steps;z,c=st
    assert line[0]=='P14.1' and line[-9]=='R' and len(line)==2+6*n+6+6*bool(c)+9
    force,diag,micro,kdk,spatial,work,rss,total=map(int,line[-8:])
    assert [force,diag,micro,work]==[n*(n-1),n*(n-1)//2,(sub+24 if c else 0),100000]
    assert 0<rss<262144 and min(kdk,spatial)>=0 and kdk+spatial<=total<30e9
    w=[]
    for i in range(n):
        offset=2+6*i
        assert int(line[offset])==i
        w.append(list(map(float,line[offset+1:offset+6])))
        assert z[i][0]==w[i][0]
    # Separate componentwise acceleration. Compare position form of Verlet and averaged acceleration.
    for old,new,(a,d),(p,q) in zip(z,w,acc(z),acc(w)):
        m,x,y,v,u=old
        close(new,[m,x+h*v+h*h*a/2,y+h*u+h*h*d/2,v+h*(a+p)/2,u+h*(d+q)/2])
    for v in [z,w]:
        assert all(math.dist(a[1:3],r[1:3])>=1 for i,a in enumerate(v) for r in v[:i])
    mask=sum(1<<i for i,r in enumerate(w) if math.dist(r[1:3],w[n>1][1:3])<=12)
    assert mask==int(line[1])
    j=2+6*n
    values=energy(w)
    for i,(x,y) in enumerate(zip(map(float,line[j:j+6]),values)):
        assert abs(x-y)<=2e-11*max(1,abs(y),sum(abs(r[0]*r[i+2]) for r in w) if i in (1,2) else 0)
    cell=[]
    if c:
        assert mask&3==3
        g,l,x,y,U=c
        q,A,B,J,T,err=map(float,line[j+6:j+12])
        exposure=(field(z,l)+field(w,l))/2 if split else field(z,l)
        rate=.125+g*exposure/64
        eq=(x+y)/2
        ref=eq+(x-eq)*(1-2*h*rate/sub)**sub
        analytic=eq+(x-eq)*math.exp(-2*h*rate)
        close([q,A,B,J,T,err],[exposure,ref,x+y-ref,U+h*exposure,298.15+J/4,abs(analytic-ref)])
        assert min(A,B)>=0 and abs(A+B-1)<2e-12 and abs(J-U-h*exposure)<2e-11
        cell=[g,l,A,B,J]
    return [w,cell],line

def probe(cell,q):
    # Oracle. The search worker only receives its readout, controlled reset and revision.
    g,_,x,_,_=cell
    a=256+64*math.floor(4*x)
    b=256+64*math.floor(q)
    k=320+48*g
    return [a,b,0,*map(round,center(1,[a,a,b,b,k,k]))]

def forward(x0,qs,dt,sub,g):
    x=x0
    for q in qs:
        x=.5+(x-.5)*(1-2*dt*(.125+g*q/64)/sub)**sub
        yield x

def infer(x0,qs,dt,sub,readings):
    # Observations only. Keep the entire tie set using strict nonnegative partial losses.
    assert len(qs)==len(readings)<=64
    if any(v is None for v in qs):return [[],None,[],'unresolved']
    best=None;keep=[];proof=[]
    for g in range(1,6):
        loss=0
        for i,x in enumerate(forward(x0,qs,dt,sub,g)):
            if readings[i] is not None:loss+=(round(x*1e6)-round(readings[i]*1e6))**2
            if best is not None and loss>best:break
        proof.append([i+1,loss])
        if best is None or loss<best:keep=[];best=loss
        if loss==best:keep.append(g)
    return [keep,best,proof,'grid' if len(keep)==1 else 'ambiguous']

def reference_rank(x0,qs,dt,sub,y):
    # Exhaustive Euler recurrences without power compression.
    costs=[]
    for k in range(1,6):
        a=x0;b=1-a;s=0
        for q,v in zip(qs,y):
            j=(.125+k*q/64)*dt/sub
            for _ in range(sub):
                f=(a-b)*j
                a-=f;b+=f
            if v is not None:s+=(round(a*1e6)-round(v*1e6))**2
        costs.append(s)
    return [i+1 for i,r in enumerate(costs) if r==min(costs)],min(costs)
