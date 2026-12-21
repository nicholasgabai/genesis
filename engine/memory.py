"""G12 trusted operator extension. No disk record authorizes itself."""
import sys,shutil,hashlib,os
from flows import *
from fractions import Fraction
clock=monotonic_ns
modes=[0,1,2,2,3,2,4,3,2,3,3,3,3,3,3]
def pack(x):return json.dumps(x,separators=(',',':'),allow_nan=False).encode()
def digest(x):return hashlib.sha256(x).hexdigest()
def monitor():
    temp=int(Path('/sys/class/thermal/thermal_zone0/temp').read_text())
    free=shutil.disk_usage('.').free
    assert 0<temp<78000 and free>1<<30
    return temp,free
class Budget:
    def __init__(self,n=120,seconds=180):
        self.n=n;self.start=clock();self.end=self.start+seconds*10**9;self.calls=0
    def take(self):
        assert self.calls<self.n and clock()<self.end
        self.calls+=1
def covers(k,m,o):
    f,u,v,w,_=k
    return f==m and any(u-w<=x-d<=x+d<=u+w and v-w<=y-d<=y+d<=v+w for x,y,d,*_ in o)
def admit(history,keys,left,policy):
    view={}
    for key,v in keys.items():
        hits=sum(covers(key,m,o) for m,o in history)
        s=Fraction(hits,len(history) or 1)
        if (hits>0 if policy==9 else left*s*s*7>3+Fraction(40,len(keys))):
            view[key]=v
    return view
def checked(path,state):
    if state:
        assert not path.is_symlink() and path.stat().st_size<=3500
        assert path.read_bytes()==seal(grant(state))
    else:assert not path.exists()
def publish(name,old,new,action='batch',rc=0):
    return invoke(f'G12 {name} {action}\n',grant(old)+'\n'+grant(new),rc)
def receipt(row,old,new):
    assert len(row)==10 and row[0]=='B13' and row[7]=='980000'
    size,count,sync,auth,seal_ns,io,_,rss,ns=map(int,row[1:])
    assert size==len(seal(grant(new))) and count==2 and 0<sync<=io<=ns<30e9
    assert 0<=auth+seal_ns+io<=ns and 0<rss<262144
    assert all(new[k]==old[k] for k in new.keys() & old.keys())
def chunks(old,live,width):
    staged=old.copy();delta=0
    for k,v in live.items():
        if k in staged:
            assert staged[k]==v
            continue
        if len(staged)==16:del staged[next(iter(staged))]
        staged[k]=v;delta+=1
        if delta==width:
            yield staged.copy();delta=0
    if delta:yield staged
    assert list(staged.items())==list(live.items())
def metric(t):return isinstance(t,int) and 0<=t<30e9
class Session:
    def __init__(self,h,name,path,budget):
        self.h=h;self.name=name;self.path=path;self.budget=budget
        self.live={};self.disk={};self.hist=[];self.pending={}
    def objective(self,m,obs,index,total,record=None):
        start=clock()
        assert 0<=index<total<=16 and m in (0,1) and len(obs)==4
        h=self.h;mode=modes[h];direct=h in (3,4,6)
        old=self.live
        if direct:assert grant(old)==grant(self.disk)
        t=clock();pin=grant(old)
        action='save' if direct or mode<2 else 'admit' if h==10 else 'ram'
        left=total-1-index
        if h==10:
            tail=[left,len(self.hist)]
            for f,prior in self.hist:
                tail.append(f)
                for q in prior:tail+=q[:3]
            pin+='\n'+' '.join(map(str,tail))
        msg=packet(self.name,action,mode,16,m,obs)
        serialize=clock()-t
        t=clock()
        if record is None:
            self.budget.take()
            line=invoke(msg,pin)
        else:line=record[0]
        proc=clock()-t
        t=clock()
        row=line.copy()
        if h==10:
            assert row[-15]=='A'
            mask=int(row[-14]);del row[-15:-13]
        state,answer,used=verify(old,mode,16,m,obs,row)
        assert len(state)<=16
        check=clock()-t
        t=clock()
        if h==5:state={k:v for k,v in state.items() if k in used}
        wanted=admit(self.hist,state,left,h) if h in (9,10) else state
        if h==10:assert mask==sum(1<<i for i,k in enumerate(state) if k in wanted)
        durable=self.disk
        changes=grant(state)!=grant(durable)
        batches=[]
        if direct:
            durable=state
            if record is None:checked(self.path,durable)
        elif h in (11,12):
            batches=list(chunks(durable,state,1 if h==11 else 4))
        elif h>=7 and (index+1==total or h==14 or h!=13 and (index+1)%4==0):
            if wanted and grant(wanted)!=grant(durable):batches=[wanted]
        # M2 is a bounded set of approved references, not a claim about durability.
        pending={k:v for k,v in wanted.items() if k not in durable} if h>=7 else {}
        lost=len(self.pending.keys()-pending.keys()-durable.keys())
        auth=clock()-t
        t=clock();writes=[]
        for batch in batches:
            if record is None:
                self.budget.take()
                rec=publish(self.name,durable,batch)
                checked(self.path,batch)
            else:rec=record[1][len(writes)]
            receipt(rec,durable,batch)
            writes.append(rec)
            durable=batch
        publication=clock()-t
        if batches:pending={}
        t=clock()
        raw=seal(grant(durable))
        rid=digest(raw)
        hash_ns=clock()-t
        stale=sum(not covers(k,m,obs) for k in old)
        stats=[list(answer),len(old),len(state),len(pending),len(durable),lost,stale,
               len(raw),rid,980000*(1+len(writes)),len(raw) if direct and changes else sum(int(x[1]) for x in writes),
               2 if direct and changes else 2*len(writes),list(map(int,row[-12:-8]))]
        self.hist=(self.hist+[(m,obs)])[-4:]
        self.live=state;self.disk=durable;self.pending=pending
        times=[serialize,proc,check,auth,publication,hash_ns,clock()-start]
        if record is not None:
            assert len(record)==4 and record[1:3]==[writes,stats]
            times=record[-1]
            assert len(times)==7 and all(map(metric,times)) and sum(times[:-1])<=times[-1]
        return [line,writes,stats,times]
