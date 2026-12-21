"""Extend P17's PhaseLog with D181 batches, committed only after direct reconciliation."""
from worker import *

class Local(PhaseLog):
    def __init__(self,b,saved,seed):
        super().__init__(b,saved)
        self.seed=seed;self.pending={};self.stats=Counter()
    def phys(self,z,m,ticks):
        assert ticks==8
        if m==2:
            assert not self.pending
            tasks=[(self.seed,self.i//8,self.i+1+k-2,k,z,0) for k in (2,3)]
            deadline=clock()+30*10**9
            if self.i<8*len(self.saved):
                replies=self.saved[self.i//8][(self.i%8)//2]
            else:
                raw=issue(tasks[::-1])
                output,ns=launch(self.b,'portable18',raw)
                self.stats['worker']+=ns
                replies=unpack(output,2)
                self.new.append(replies)
            t=clock()
            self.pending=validate(tasks,replies,min(deadline,self.b.end))
            self.stats['checking']+=clock()-t
            self.bind([[h,s.split()[:-5]] for h,_,s in sorted(replies)])
        self.i+=1
        return *self.pending.pop(self.i),0,0

def reopen(path,pin,seed):
    begin=clock();link='';rows=[];saved=[]
    for i in range(7):
        if not (path/str(i)).exists():break
        raw=read(path,i);link=chain(link,raw)
        obj=json.loads(raw);assert pack(obj)==raw
        if i:
            row,lines=obj
            assert len(lines)==4
            rows.append(row);saved.append(lines)
        else:assert obj==['D181',seed,6]
    assert pin==link and i>=1 and not (path/'7').exists()
    b=Budget(0);mirror=Local(b,saved,seed)
    proceed(seed,2,b,rows,len(rows),mirror)
    return rows,saved,mirror.sig.hexdigest(),clock()-begin

def commit(path,i,data,authorized):
    assert authorized
    if (path/str(i)).exists():
        assert read(path,i)==data
        return
    store(path,i,data)
