"""Detached verifier and private single-writer broker for the existing P1 journal."""
from common import *
from flow import center,certify
import tempfile,zlib,contextlib
TAG='F12.1/flow7-Q36-PicardTaylor2-16-quarter-xy/normalized/SSE-all/V1'
def grant(entries):
    return TAG+''.join(';'+' '.join(map(str,k+rect)) for k,rect in entries.items()) if entries else ''
def seal(pin):
    if not pin:return b''
    raw=pin.encode()+b'\n'
    return ('P1 S1 %08x\n'%zlib.adler32(raw)).encode()+raw
def packet(name,action,h,cap,m,rows,limit=32):
    return ' '.join(map(str,['G12',name,action,h,cap,m,limit]+sum(rows,[])))+'\n'
def invoke(head,pin,rc=0):
    assert len(head)+len(pin)<4096
    pr=subprocess.run(['target/release/g111','inherit9'],input=(head+pin).encode(),timeout=30,capture_output=True)
    assert pr.returncode==rc,(pr.returncode,pr.stderr[:100])
    if rc:assert not pr.stdout
    return pr.stdout.decode().split()
def loss(box,target):
    return sum(max(0,l-y,y-u)**2 for l,u,y in zip(box[::2],box[1::2],target))
def verify(old,h,cap,m,obs,row):
    assert row[-13]=='R' and row[-3]=='980000' and 0<int(row[-2])<2**30
    calls,hits,wide,evict,opening,look,solve,planning,storage=map(int,row[-12:-3])
    assert 0<=look+solve<=planning and 0<opening+planning+storage<=int(row[-1])<30e9
    pos=0
    def eat(*fields):
        nonlocal pos
        assert row[pos:pos+len(fields)]==list(map(str,fields)),(pos,fields,row[pos:pos+len(fields)])
        pos+=len(fields)
    state=old.copy()
    exact={};lower={};keys={};products={}
    use=bounds=fresh=removed=0
    for i in range(8):
        for j,(x,y,d,a,b) in enumerate(obs):
            k=(m,x,y,d,320+48*i)
            keys[i,j]=k
            lower[i,j]=0
            if h<2:continue
            for z,((f,u,v,w,l),box) in enumerate(old.items()):
                if k==(f,u,v,w,l):
                    eat('E',i,j,z);exact[i,j]=box
                    lower[i,j]=loss(box,[a,b]);break
                if (h==3 or h==4 and d==0 and w>0) and (f,l)==(m,k[-1]) and u-w<=x-d<=x+d<=u+w and v-w<=y-d<=y+d<=v+w:
                    eat('B',i,j,z);bounds+=1
                    lower[i,j]=max(lower[i,j],loss(box,[a,b]))
    scores=[sum(lower[i,j] for j in range(4)) for i in range(8)]
    progress=[0]*8
    for _ in range(32):
        done=[scores[i] for i,v in enumerate(progress) if v==4]
        bound,i=min((scores[i],i) for i,v in enumerate(progress) if v<4)
        if done and h and min(done)<bound:break
        j=progress[i];key=keys[i,j]
        if (i,j) in exact:
            box=exact[i,j];use+=1
        else:
            eat('T',i,j)
            x,y,d=key[1:4]
            msg=f'{m} 16 {x-d} {x+d} {y-d} {y+d} {key[-1]} {key[-1]}'
            box=sum(certify(msg,row[pos:pos+64]+['60000','0','0']),())
            pos+=64;fresh+=1
            if h>=2 and key not in state and (h!=4 or d>0 or any(f==m and l==key[-1] and abs(x-u)+d<=w and abs(y-v)+d<=w for f,u,v,w,l in old)):
                if len(state)==cap:del state[next(iter(state))];removed+=1
                state[key]=box
        products[key]=box
        val=loss(box,obs[j][3:])
        assert val>=lower[i,j]
        scores[i]+=val-lower[i,j];progress[i]+=1
        eat('S',i,j,scores[i])
    best=min(scores)
    assert all(n==4 or s>best for n,s in zip(progress,scores))
    answer=sum(1<<i for i,s in enumerate(scores) if s==best),best
    eat('W',*answer)
    assert pos==len(row)-13 and (fresh,use,bounds,removed)==(calls,hits,wide,evict)
    return state,answer,products
