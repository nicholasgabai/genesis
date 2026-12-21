"""G13 budget extension for D181. One scoped authority, including independent checks."""
import sys
if not __debug__:raise SystemExit('assertions required')
from family import *
import select,signal,resource,fcntl,time
from contextlib import contextmanager

def health():
    temp,free=monitor()
    mem=int(Path('/proc/meminfo').read_text().split('MemAvailable:')[1].split()[0])
    load=os.getloadavg()[0]
    assert mem>=1<<20 and free>=2<<30 and load<6
    return [temp,free,mem,load]

def rss_now():
    return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss

@contextmanager
def authority(width):
    assert type(width)==int and width in (1,2) and width<=os.process_cpu_count()
    assert len(os.listdir('/proc/self/task'))==1
    fd=os.open('target',os.O_DIRECTORY)
    try:
        fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        os.set_inheritable(fd,True)
        b=Lanes(width,fd)
        yield b
        assert not b.busy and not b.live and clock()<b.end
    finally:
        os.close(fd)

# Private check jobs carry trusted, already bounded Python values. Only D181 or
# the existing measured residual kernel can be launched with byte input.
def job(role,key,data,cost):
    assert role in ('portable18','timed18','audit','targets','rank','fault')
    native=role in ('portable18','timed18')
    assert native==isinstance(data,bytes) and (not native or len(data)<=32768)
    assert 0<cost<=1000000
    return [role,key,data,cost]

def plan(jobs):
    return [[r,k,c] for r,k,_,c in jobs]

class Lanes(Budget):
    def __init__(self,width,fd):
        super().__init__(4000,600)
        self.fd=fd;self.cap=width;self.width=width;self.busy=False;self.live={};self.owner=os.getpid()
        self.events=[];self.health=health()
    def take(self):
        # Historical serial roots run in the otherwise empty scope.
        assert not self.busy and os.getpid()==self.owner
        super().take()
    def stop(self):
        for pid in self.live:
            try:os.kill(pid,signal.SIGKILL)
            except ProcessLookupError:pass
        for pid in list(self.live):self.finish(pid,True)
    def dispatch(self,i,item,deadline):
        assert os.getpid()==self.owner and len(self.live)<self.width and clock()<deadline
        role,key,data,cost=item
        super().take()
        slot=next(k for k in range(self.width) if all(v[1]!=k for v in self.live.values()))
        reserve=clock()
        out=tempfile.TemporaryFile(dir='target')
        try:
            with tempfile.TemporaryFile(dir='target') as src:
                if isinstance(data,bytes):src.write(data);src.seek(0)
                pid=os.fork()
                if pid==0:
                    try:
                        # Parent-only signal handling. Parent can always reap this process.
                        signal.signal(signal.SIGINT,signal.SIG_IGN)
                        os.write(out.fileno(),struct.pack('<Q',clock()))
                        if isinstance(data,bytes):
                            os.dup2(src.fileno(),0);os.dup2(out.fileno(),1)
                            os.execv('target/release/g111',['g111',role])
                        cpu=time.process_time_ns()
                        value=data()
                        cpu=time.process_time_ns()-cpu
                        payload=pack(value)
                        if len(payload)>131072:os._exit(9)
                        os.write(out.fileno(),struct.pack('<QQ',clock(),cpu)+payload)
                        os._exit(0)
                    except BaseException:os._exit(8)
                self.live[pid]=[i,slot,self.calls,reserve,out,None,role]
                self.live[pid][5]=os.pidfd_open(pid)
        except BaseException:
            if not any(v[4] is out for v in self.live.values()):out.close()
            raise
    def finish(self,pid,cancel=False):
        i,slot,g,reserve,out,fd,role=self.live[pid]
        _,code,stats=os.wait4(pid,0)
        end=clock()
        del self.live[pid]
        if fd is not None:os.close(fd)
        with out:
            out.seek(0);raw=out.read(131097)
        ok=not cancel and code==0 and 8<len(raw)<=131096
        begin=int.from_bytes(raw[:8],'little') if len(raw)>=8 else end
        native=role in ('portable18','timed18')
        done=end if native or not ok else int.from_bytes(raw[8:16],'little')
        rec=[i,slot,g,reserve,begin,done,end,int((stats.ru_utime+stats.ru_stime)*1e9),
             stats.ru_maxrss,code,'cancel' if cancel else 'exit' if ok else 'error',len(raw),0 if native or not ok else int.from_bytes(raw[16:24],'little')]
        self.events.append(rec)
        if not cancel:assert ok and reserve<=begin<=done<=end
        return i,raw[8:] if native else raw[24:]
    def wave(self,jobs,dynamic=False,cancel=False,expire=False):
        assert not self.busy and self.owner==os.getpid() and 1<=len(jobs)<=8
        assert 1<=self.width<=self.cap<=2
        assert len({k for _,k,_,_ in jobs})==len(jobs) and self.calls+len(jobs)<=self.n
        assert all(0<c<=1000000 for _,_,_,c in jobs)
        start=clock();deadline=min(start+30*10**9,self.end)
        # Defer interactive interruption until all project-owned workers are reaped.
        mask=signal.pthread_sigmask(signal.SIG_BLOCK,{signal.SIGINT,signal.SIGTERM})
        self.events=[];self.busy=True;next_id=0;out=[None]*len(jobs)
        try:
            while self.live or next_id<len(jobs):
                if dynamic or not self.live:
                    while len(self.live)<self.width and next_id<len(jobs):
                        self.dispatch(next_id,jobs[next_id],deadline);next_id+=1
                if cancel:
                    # Wait for actual entry by all owned workers, then withdraw authority.
                    while any(os.fstat(v[4].fileno()).st_size<8 for v in self.live.values()):
                        assert clock()<deadline
                    time.sleep(.001)
                    raise InterruptedError
                if expire:deadline=start
                ready=select.select([v[5] for v in self.live.values()],[],[],max(0,(deadline-clock())/1e9))[0]
                if not ready:raise TimeoutError
                for pid,v in list(self.live.items()):
                    if v[5] in ready:
                        i,raw=self.finish(pid)
                        assert out[i] is None
                        out[i]=raw
            assert clock()<deadline and all(out)
            # Parse only when no child holds a slot.
            return [raw if isinstance(j[2],bytes) else json.loads(raw) for raw,j in zip(out,jobs)]
        finally:
            self.stop();self.busy=False
            signal.pthread_sigmask(signal.SIG_SETMASK,mask)
