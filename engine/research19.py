"""Bounded S19 operator. Run from workspace root with assertions enabled."""
import sys
if not __debug__:raise SystemExit('assertions required')
from recursive import *
import worker
import science19 as sc
import argparse

SEQUENCE=(18,19031,19043,19051,19073,19087,19121)
BASE=Path('target').resolve()
PROFILE="""math | recursive   S19 normalized effective flux, polynomial identities
24 samples (16 training + 8 held out), six basis functions, 78 supports/coefficients
recursive adds P14.1 X1 synthetic 4 objects, 6 occurrences × 0.5 s, G17 quota 2
seeds 18 (smoke), 19031 19043 19051 19073 19087 19121 (ordered suffixes)
1 or 2 lanes, 1–6 families, checkpoint per family, 128 MiB disk, 256 MiB logical
fixed grid and observation interventions in SCIENCE.md"""
def bounded(path):
    assert not path.is_symlink() and path.is_dir()
    total=0
    for i,f in enumerate(path.rglob('*')):
        assert i<128 and not f.is_symlink() and (f.is_dir() or f.is_file())
        total+=f.stat().st_size
        assert total<128<<20
    return total

def controls(b,path,seed,live):
    z=fixture(seed,256,'moving')
    file=path/'gravity.gz'
    if not live:assert file.stat().st_size<2<<20
    with gzip.open(file,'xb' if live else 'rb') as stream:
        t=Tape(b,stream,live)
        results,_=t.portable('coarse',[(seed,0,100+i,i,z,0) for i in (0,2,3)],1)
        checks=[]
        for mode in (2,3):
            end,_,force,_=results[mode+100]
            ds=errors(end,results[100][0])
            checks.append([mode,force,*ds,screen(force,*ds)])
        if not live:assert not stream.read(1)
    if live:
        with file.open('rb') as f:os.fsync(f.fileno())
        sync(path)
    assert file.stat().st_size<2<<20
    return [t.sig.hexdigest(),checks],list(metrics(t.rows))

def family(b,path,seed,live,pin):
    if live:
        path.mkdir(mode=0o700)
        sync(path.parent)
        store(path,0,pack(['D181',seed,6]))
        rows=[]
        mirror=Local(b,[],seed)
        def save(row):
            commit(path,len(rows),pack([row,mirror.new]),clock()<b.end)
            mirror.new=[]
        proceed(seed,2,b,rows,6,mirror,save)
        pin=head(path,6)
    rows,_,proof,_=reopen(path,pin,seed)
    assert len(rows)==6
    comparison,metrics19=controls(b,path,seed,live)
    return pin,rows,[proof,comparison,sum(row['event']['flow'][2][12][1] for row in rows)],metrics19

def projection(data):
    return (' '.join(map(str,[len(data),*(v for x,y,_ in data for v in (x,y))]))).encode()

def matrix(b,bodies,packet,live):
    out=[]
    for block in (packet[:16],packet[16:]):
        raw=projection(block)
        k=digest(raw)
        if k not in bodies:
            assert live
            bodies[k]=launch(b,'law19',raw)[0].decode()
        out+=sc.check_graph(bodies[k],block)
    return out

def transfer(packet,features,ids,limit):
    # Unchanged equation reference can travel. A numerical conclusion needs a fresh check.
    result=[]
    for i in ids:
        a,b,k=sc.MODELS[i]
        if all(f[k]!=None and abs(a*f[0]+b*f[k]-v)<=limit
               for f,(_,_,v) in zip(features[16:],packet[16:])):
            result.append(i)
    return result

def probe(packet,context,proofs,features,survivors,confirmed,times):
    key=pack([context,packet[:16]])
    cache={key:(proofs,survivors)}
    result=[]
    for arm in ('memo','inherited'):
        t=clock()
        receipt,ids=cache[pack([context,packet[:16]])]
        outcome=transfer(packet,features,ids,16)
        times[arm+'_repeat']+=clock()-t
        assert receipt[arm][:2]==proofs['full'][:2] and outcome==confirmed
        misses=[cache.get(pack([context,packet[8:]])) is None]
        for i in range(len(context)):
            other=context.copy()
            other[i]+=1
            misses.append(pack([other,packet[:16]]) not in cache)
        assert all(misses)
        result.append([1,len(misses),outcome])
    return result

def experiment(b,seed,rows,hint,prior):
    start=clock()
    live=prior is None
    bodies={} if live else prior['graph']
    source,g=sc.sensor(seed,rows,origin)
    evidence={}
    times=Counter()
    witness=[]
    for j,name in enumerate(sc.CASES):
        before=clock()
        packet,truth=sc.observations(seed,source,g,name)
        if any(y is None or not 0<=y<=4 for x,y,_ in packet):
            evidence[name]=[packet,'unresolved']
            continue
        features=matrix(b,bodies,packet,live)
        key=7937
        train=[v for _,_,v in packet[:16]]
        if live:
            proofs,spent=sc.fit(features[:16],train,key,hint)
            times.update(spent)
        else:proofs=prior['cases'][name][1]
        limit=116 if name=='noisy' else 16
        t=clock()
        possible,confirmed=sc.audit(packet,features,proofs,key,hint,limit)
        assert transfer(packet,features,possible,limit)==confirmed
        sc.check_sensor(packet,source,name,truth,g,limit)
        times['validation']+=clock()-t
        status=sc.verdict(name,confirmed)
        if name=='observed':
            witness=probe(packet,[1,256,1,1,1,1,1],proofs,features,possible,confirmed,times)
        evidence[name]=[packet,proofs,truth,possible,confirmed,status]
        assert clock()-before<30e9
    used={digest(projection(packet[a:b])) for packet,*rest in evidence.values()
          if rest[-1]!='unresolved' for a,b in ((0,16),(16,24))}
    assert set(bodies)==used
    assert len(bodies)<=12 and clock()-start<30e9
    return dict(cases=evidence,graph=bodies,probe=witness,shift=sc.changed(source,g,evidence["observed"][4])),dict(times)

def record(b,base,cfg,index,hint,old=None):
    started=clock()
    _,profile,width,seeds=cfg
    seed=seeds[index-1]
    live=old is None
    first=b.calls
    path=base/('family%d'%index)
    rows=[];history=[];cost=[];pin=None
    if profile=='recursive':
        pin,rows,history,cost=family(b,path,seed,live,None if live else old['parent'])
    raw=launch(b,'identity19',b'')[0] if live else None
    pairs=[list(map(int,l.split())) for l in raw.splitlines()] if live else old['identities']
    sc.polynomial(pairs)
    results,times=experiment(b,seed,rows,hint,old)
    reserve=sum(row['reserved'] for row in rows)+len(rows)*4_000_000+sum(m[10] for m in cost)
    reserve+=700000+150000*len(results['graph'])+100000*len(sc.CASES)
    item=dict(seed=seed,parent=pin,history=history,identities=pairs,cost=cost,work=reserve,**results)
    if rows:item['tape']=digest((path/'gravity.gz').read_bytes())
    if live:
        item['receipt']=[clock()-started,times,b.calls-first,rss_now(),health()]
    else:
        elapsed,times,calls,rss,conditions=old['receipt']
        assert 0<sum(times.values())<=elapsed<300e9 and calls<600 and 0<rss<262144
        assert 0<conditions[0]<78000 and conditions[1]>=2<<30 and conditions[2]>=1<<20 and conditions[3]<6
        assert not b.calls-first
        item['receipt']=old['receipt']
        assert pack(item)==pack(old)
    # Per occurrence 4 forward steps, one G13 flow, one orbital objective,
    # four D181 paired batches, plus five births and two waves of three jobs.
    expected=1+len(item['graph'])+10*len(rows)+sum(len(r['event']['children']) for r in rows)+sum(m[11] for m in cost)
    assert item['receipt'][2]==expected,(item['receipt'][2],expected)
    assert set(item['receipt'][1])==set(sc.ARMS)|{'validation','inherited_repeat','memo_repeat'}
    assert all(0<n<30e9 for n in item['receipt'][1].values())
    return item

def signature(item):
    return digest(pack([item[k] for k in ('seed','identities','history','cases','graph','probe','shift','work')]))

def settings(profile,width,seed,n):
    start=SEQUENCE.index(seed)
    assert profile in ('math','recursive') and width in (1,2)
    assert 1<=n<=6 and start+n<=len(SEQUENCE) and (seed!=18 or n==1)
    return ['S19.1',profile,width,list(SEQUENCE[start:start+n])]

def restore19(b,path,pin):
    bounded(path)
    count=sum((path/str(i)).exists() for i in range(1,7))
    assert pin==head(path,count)
    cfg=json.loads(read(path,0))
    assert cfg==settings(cfg[1],b.width,cfg[3][0],len(cfg[3]))
    worker.SEEDS=tuple(cfg[3])
    assert pack(cfg)==read(path,0) and count<=len(cfg[3])
    items=[]
    for i in range(1,len(cfg[3])+1):
        if (path/str(i)).exists():
            assert i==len(items)+1
            raw=read(path,i)
            items.append(json.loads(raw))
            assert raw==pack(items[-1])
    assert not (path/str(len(cfg[3])+1)).exists()
    assert count==len(items)
    hint=[]
    for i,item in enumerate(items,1):
        record(b,path,cfg,i,hint,item)
        hint=item['cases']['observed'][1]['full'][1]
    return cfg,items,hint

def cli():
    parser=argparse.ArgumentParser(description=PROFILE)
    parser.add_argument('directory',type=Path)
    parser.add_argument('action',choices='profiles init run resume suspend inspect verify export report sort lineage'.split())
    parser.add_argument('--lanes',type=int,choices=(1,2),default=1)
    parser.add_argument('--pin')
    parser.add_argument('--profile',choices=('math','recursive'))
    parser.add_argument('--seed',type=int,choices=SEQUENCE)
    parser.add_argument('--families',type=int,choices=range(1,7))
    parser.add_argument('--segments',type=int,choices=range(1,7))
    a=parser.parse_args()
    act=a.action
    assert act=='init' or a.profile==a.seed==a.families==None
    assert act in ('run','resume') or not a.segments
    with authority(a.lanes) as b:
        b.end=b.start+300*10**9
        fd=os.open('.',os.O_DIRECTORY)
        try:
            fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
            os.environ['GENESIS_RESEARCH_FD']=str(fd)
            if act=='sort':
                from demos import selection
                return selection(b)
            if act=='profiles':
                print(PROFILE)
                return
            assert not a.directory.is_symlink() and '..' not in a.directory.parts
            assert not any(parent.is_symlink() for parent in a.directory.parents)
            path=a.directory.resolve()
            editable=path.parent.is_relative_to(BASE)
            assert editable
            if act=='init':
                cfg=settings(a.profile or 'math',a.lanes,a.seed or 18,a.families or 1)
                path.mkdir(mode=0o700)
                sync(path.parent)
                store(path,0,pack(cfg))
                print(head(path,0))
                return
            cfg,items,hint=restore19(b,path,a.pin)
            pos=len(items)
            if act in ('run','resume'):
                assert path.stat().st_mode&0o077==0
                assert (act=='run')==(pos==0) and pos<len(cfg[3])
                end=pos+(a.segments or len(cfg[3])-pos)
                assert end<=len(cfg[3])
                for i in range(pos+1,end+1):
                    assert bounded(path)<110<<20 and health()
                    b.n=min(4000,b.calls+600)
                    item=record(b,path,cfg,i,hint)
                    assert item['receipt'][2]<=600 and item['work']<100000000
                    hint=item['cases']['observed'][1]['full'][1]
                    commit(path,i,pack(item),clock()<b.end)
                    print('committed',i,head(path,i),file=sys.stderr,flush=True)
                print(head(path,end))
            elif act=='suspend':
                print(a.pin)
            else:
                if act=='lineage':
                    from demos import lineage
                    return lineage(path,cfg,items)
                if act!='inspect':assert pos==len(cfg[3])
                if act=='report':
                    from report19 import report
                    return report(items)
                if act=='export':
                    from demos import export
                    export(path,cfg,items,a.pin)
                else:
                    for item in items:
                        print(item['seed'],signature(item),{k:v[-1] for k,v in item['cases'].items()})
                    print('verified',pos,'bytes',bounded(path),'elapsed_ns',clock()-b.start)
        finally:os.close(fd)
if __name__=='__main__':cli()
