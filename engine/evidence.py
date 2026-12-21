"""Independent receipt reconciliation, then P18.1 semantic audit on detached read."""
from lanes import *

def spans(width,expected,records,begin,end,first,dynamic):
    assert 1<=width<=2 and 1<=len(expected)==len(records)<=8 and 0<end-begin<30e9
    ordered=sorted(records)
    assert [r[0] for r in ordered]==list(range(len(expected)))
    assert [r[2] for r in ordered]==list(range(first+1,first+1+len(records)))
    assert len({k for _,k,_ in expected})==len(expected)
    free=[begin]*width;active=[];last=begin
    for (role,key,work),row in zip(expected,ordered):
        i,lane,g,a,b,c,d,cpu,rss,code,status,size,math_cpu=row
        assert 0<work<=1000000 and 0<=lane<width and code==0 and status=='exit'
        assert last<=a<=b<=c<=d<=end and 0<rss<262144 and 8<size<=131096
        assert 0<=math_cpu<=cpu+2000 and math_cpu<=c-b+2000
        assert 0<=cpu<=d-a+2_000_000 and a>=free[lane]
        if not dynamic and i%width==0:assert a>=max(free)
        active=[x for x in active if x>a]+[d]
        assert len(active)<=width and len(active)*(8<<20)<=16<<20
        free[lane]=d;last=a
    assert [r[6] for r in records]==sorted(r[6] for r in records)

def overlap(records):
    # Intersect measured computation intervals, not the controller queue intervals.
    return sum(max(0,min(a[5],b[5])-max(a[4],b[4])) for a,b in itertools.combinations(records,2))

def science(t,line):
    return line.split()[:-2 if t[3]==5 else -5]

def verify_part(tasks,reply):
    result=validate(tasks,reply,clock()+30*10**9)
    return [[i,v] for i,v in result.items()]

def targets(task,reply,lo,hi):
    z=task[4];n=len(z)
    assert task[3]==0 and 0<=lo<hi<=n and reply[0]==frame(task)[:72].hex()
    words=reply[2].split();assert len(words)==8*n+10
    body=list(map(float,words[:-10]))
    states=[z,[[p[0],*body[4*n+4*i:4*n+4*i+4]] for i,p in enumerate(z)]]
    error=0.
    for i in range(lo,hi):
        kicks=[]
        for phase,s in enumerate(states):
            a=s[i];base=phase*2*n+2*i
            actual=body[base:base+2]
            ref=[math.fsum(G*p[0]*(p[k]-a[k])/((p[1]-a[1])**2+(p[2]-a[2])**2+.0625)**1.5
                           for j,p in enumerate(s) if i!=j) for k in (1,2)]
            near(actual,ref);error=max(error,math.dist(actual,ref));kicks.append(actual)
        old=z[i];new=states[1][i];u,v=kicks
        near(new[1:3],[old[k+1]+old[k+3]/8+u[k]/128 for k in (0,1)])
        near(new[3:],[old[k+3]+(u[k]+v[k])/16 for k in (0,1)])
    return [lo,hi,error]

def dense_result(task,reply,values):
    n=len(task[4]);words=reply[2].split()
    h=list(map(int,words[-10:]))
    assert h[:5]==[n*(n-1),0,0,104*n,500000] and 0==h[5]<h[6]<=h[7]<=h[9]<=30e9
    assert 0<h[8]<=262144 and 0<=reply[1]<=h[9]
    assert [i for a,b,e in values for i in range(a,b)]==list(range(n))
    return max(v[2] for v in values)

class Tape:
    def __init__(self,b,f,live):
        self.b=b;self.f=f;self.live=live;self.sig=hashlib.sha256()
        self.last=0;self.gen=0;self.rows=[]
    def wave(self,label,jobs,dynamic=False):
        first=self.b.calls;start=clock();control=time.process_time_ns()
        if self.live:
            raw=self.b.wave(jobs,dynamic)
            events=self.b.events
            values=[out.decode() if j[0]=='timed18' else unpack(out,j[1].count('+')+1)
                    if j[0]=='portable18' else out for j,out in zip(jobs,raw)]
            end=clock()
            control=time.process_time_ns()-control
            emit(self.f,['wave',label,plan(jobs),start,end,first,events,control])
            for v in values:emit(self.f,v)
        else:
            tag,l,p,start,end,first,events,control=protected_read(self.f)
            assert (tag,l,p)==('wave',label,plan(jobs))
            values=[protected_read(self.f) for _ in jobs]
            for j,v in zip(jobs,values):
                if not isinstance(j[2],bytes):assert pack(v)==pack(j[2]())
        assert start>=self.last and first>=self.gen
        self.last=end;self.gen=first+len(jobs)
        spans(self.b.width,plan(jobs),events,start,end,first,dynamic)
        for row in events:
            i=row[0];out=values[i]
            if jobs[i][0]=='portable18':size=8+sum(81+len(s) for _,_,s in out)
            elif jobs[i][0]=='timed18':size=8+len(out)
            else:size=24+len(pack(out))
            assert row[-2]==size
        assert 0<=control<=end-start+5000
        if label=='large' or label=='dense256/v':
            print('overlap',label,self.b.width,end-start,overlap(events),sum(e[7] for e in events),sum(e[12] for e in events),file=sys.stderr)
        self.rows.append([label,start,end,events,plan(jobs),control])
        return values
    def portable(self,label,tasks,width,dynamic=False,split=False):
        start=clock();parts=[tasks[i:i+width] for i in range(0,len(tasks),width)]
        def native(part):
            data=issue(part)
            key='+'.join(frame(task)[:72].hex() for task in part)
            return job('portable18',key,data,sum(10000 if x[3]==5 else 500000 for x in part))
        jobs=list(map(native,parts));encode=clock()-start
        replies=self.wave(label,jobs,dynamic)
        audit=clock();work=[]
        if split:
            assert len(tasks)==1
            task=tasks[0];n=len(task[4]);reply,=replies[0]
            for i in range(self.b.width):
                a=i*n//self.b.width;b=(i+1)*n//self.b.width
                work.append(job('targets',jobs[0][1]+'/'+str(i),lambda a=a,b=b:targets(task,reply,a,b),500000//self.b.width))
            data=self.wave(label+'/v',work)
            error=dense_result(task,reply,data)
            if not self.live:assert error==validate(tasks,[reply],clock()+30*10**9)[task[2]][2]
            result={task[2]:error}
        else:
            for p,v,j in zip(parts,replies,jobs):
                work.append(job('audit',j[1],lambda p=p,v=v:verify_part(p,v),j[3]))
            verified=self.wave(label+'/v',work,dynamic)
            result={i:v for chunk in verified for i,v in chunk}
        assert sorted(result)==sorted(set(x[2] for x in tasks)) and len(result)==len(tasks)
        raw=sum(replies,[])
        for task,(h,_,line) in zip(tasks,raw):
            assert h==frame(task)[:72].hex()
            self.sig.update(pack([h,science(task,line)]))
        self.record(label,len(tasks),start,encode,audit)
        return result,raw
    def record(self,label,count,start,encode,audit):
        end=clock()
        if self.live:
            data=[label,count,start,end,encode,audit,rss_now()]
            emit(self.f,['done',data])
        else:
            tag,data=protected_read(self.f)
            assert tag=='done' and data[:2]==[label,count]
        _,_,start,end,encode,audit,rss=data
        prod,checks=self.rows[-2:]
        assert start<=start+encode<=prod[1]<prod[2]<=audit<=checks[1]<checks[2]<=end
        assert 0<rss<262144 and end-start<30e9
        self.rows.append(data)

def metrics(rows):
    for p,v,d in zip(rows[::3],rows[1::3],rows[2::3],strict=True):
        label,count,start,end,encode,audit,rss=d
        rec=p[3]+v[3]
        assert p[0]==label and v[0]==label+'/v'
        yield [label,count,end-start,end-audit,encode,sum(r[7] for r in rec)+p[5]+v[5],
               overlap(p[3]),overlap(v[3]),sum(r[6]-r[3] for r in rec),
               max(sum(a[8] for a in rec if a[3]<=b[3]<a[6]) for b in rec)+rss,
               sum(w for wave in (p,v) for _,_,w in wave[4]),len(rec),
               sum(r[4]-r[3] for r in rec),sum(r[3]-wave[1] for wave in (p,v) for r in wave[3]),
               sum(r[6]-r[5] for r in v[3]),sum(r[12] for r in v[3]),v[2]-v[1],
               max(sum(a[3]<=b[3]<a[6] for a in rec) for b in rec)]
