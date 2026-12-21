"""D181 local issuer and detached scientific validation."""
import sys,struct,itertools
if not __debug__:raise SystemExit("assertions required")
from descent17 import *
def reject(f):
    try:f()
    except (AssertionError,ValueError,KeyError,TypeError,StopIteration,IndexError):return
    raise AssertionError("mutation survived")
SEEDS=(18,18011,18041,18061)
def mutual(z,it):
    nodes,sign=projection(z,4,it)
    leaves=[i for i,a in enumerate(nodes) if not a[-1]]
    points=[([i],r[0],r[1:3]) for i,r in enumerate(z)]
    result=[[0.,0.] for _ in z]
    def apply(left,right):
        ids,m,c=left[:3]
        for i in right[0]:
            r=right[2];d=math.hypot(*[a-b for a,b in zip(c,r)],.25)
            for k in (0,1):result[i][k]+=G*m*(c[k]-r[k])/d**3
    trace=pairs=groups=visits=0
    for i,j in itertools.combinations_with_replacement(leaves,2):
        visits+=1
        a,b=nodes[i],nodes[j]
        d=math.dist(a[2],b[2]);w=math.hypot(*a[3])+math.hypot(*b[3])
        take=i!=j and w<.8*d and 2*G*nodes[0][1]*w/(d-w)**3<=1e-4
        trace=((trace<<7)&(2**64-1)|trace>>57)^(i<<32|j<<1|take)
        if take:
            groups+=1;apply(a,b);apply(b,a)
        else:
            for u,v in itertools.product(a[0],b[0]):
                if i!=j or u<v:
                    pairs+=1;apply(points[u],points[v]);apply(points[v],points[u])
    assert sign==trace
    return result,[pairs,groups,visits]

def check(z,op,line):
    # Reuse one independent all-pairs field for both direct checks.
    fields=line.split();it=iter(fields)
    data=list(map(float,fields[-10-4*len(z):-10]))
    end=[[a[0],*data[4*i:4*i+4]] for i,a in enumerate(z)]
    counts=[0]*3;forces=[];error=0.
    for state in (z,end):
        direct=acc(state)
        if op==4:f,c=mutual(state,it)
        elif op:f,c=field17(state,op,it)
        else:f,c=direct,[len(z)*(len(z)-1)//2,0,0]
        actual=[[float(next(it)),float(next(it))] for _ in state]
        for a,b in zip(actual,f):near(a,b)
        counts=list(map(sum,zip(counts,c)));forces.append(actual)
        error=max(error,distance(actual,direct))
    for x in data:assert float(next(it))==x
    for a,b,u,v in zip(z,end,*forces):
        half=[a[k+3]+u[k]/16 for k in (0,1)]
        near(b[1:],[a[k+1]+half[k]/8 for k in (0,1)]+[half[k]+v[k]/16 for k in (0,1)])
    h=list(map(int,it));assert len(h)==10
    assert h[:5]==counts+[(840 if op else 104)*len(z),500000] and sum(counts)<=250000
    assert 0<=h[5] and 0<h[6] and h[5]+h[6]<=h[7]<=h[9]<=30e9 and 0<h[8]<=262144
    return end,h,error,forces[0]

def frame(task):
    seed,uid,i,op,z,layout=task
    assert seed in SEEDS and op in (0,2,3,4,5) and 0<i<2**32 and layout in (0,1)
    if op==5:
        assert len(z)==15 and layout==0 and all(abs(t)<=20 for t in z) and min(z[8:11])>0
        n=4;data=z
    else:
        n=len(z);assert 2<=n<=256
        assert all(1e3<=m<=2e10 and max(abs(x),abs(y))<=256 and max(abs(v),abs(w))<=4 for m,x,y,v,w in z)
        data=sum(map(list,zip(*z)),[]) if layout else sum(z,[])
    raw=struct.pack('<%dd'%len(data),*data)
    h=struct.pack('<4sBBBBIIIIIIHHHH',b'D181',1,op,3,layout,i,seed,uid,seed,10000 if op==5 else 500000,8<<20,30000,8,n,1)
    return h+hashlib.sha256(h+raw).digest()+raw

def issue(tasks):
    assert 1<=len(tasks)<=8 and len({t[2] for t in tasks})==len(tasks) and len({t[0] for t in tasks})==1
    assert sum(10000 if t[3]==5 else 500000 for t in tasks)<=10**6
    assert all(t[3]==5 or len(t[4])<=16 or len(tasks)==1 for t in tasks)
    return bytes([len(tasks)])+b''.join(map(frame,tasks))

def launch(b,mode,raw,bad=False):
    b.take();t=clock()
    p=subprocess.run(['target/release/g111',mode],input=raw,capture_output=True,timeout=min(30,(b.end-t)/1e9))
    assert len(p.stdout)<=131072 and (p.returncode!=0)==bad,(mode,p.stderr[:180])
    if bad:assert not p.stdout
    return p.stdout,clock()-t

def unpack(raw,count):
    replies=[]
    for _ in range(count):
        assert len(raw)>80
        head=raw[:72].hex();load=int.from_bytes(raw[72:80],'little')
        line,raw=raw[80:].split(b'\n',1)
        replies.append([head,load,line.decode('ascii')])
    assert not raw
    return replies

def validate(tasks,replies,deadline,cancelled=False):
    assert not cancelled and clock()<deadline and len(tasks)==len(replies)
    issue(tasks)
    remaining={frame(t)[:72].hex():t for t in tasks}
    answers={}
    for header,load,line in replies:
        seed,u,i,op,z,layout=remaining.pop(header)
        assert 0<=load<=30e9 and len(line)<131072
        answers[i]=orbit_score(z,None,line.split()) if op==5 else check(z,op,line)
    assert not remaining and clock()<deadline
    return dict(sorted(answers.items()))
