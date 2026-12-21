"""Read-only diagnostics and authenticated copy of a verified prefix."""
from worker import launch, ranking, read, pack, sync, store
from pathlib import Path
import os

def selection(b):
    # One bounded synthetic integer series with deliberately repeated keys.
    data=[]
    for t in range(68):
        x=t%11-5
        data.append([x,-5*x-16*x*x])
    print('method terms tied_minima top5_id_loss')
    for method,name in [(7,'sort'),(1,'partition'),(2,'lazy'),(5,'prefix'),(9,'group')]:
        packet=[128,5,64,method,2,2048]+[v for pair in data for v in pair]
        out,_=launch(b,'rank17',' '.join(map(str,packet)).encode())
        line=out.decode()
        terms,_,_,_,ties,_=ranking(data,5,64,2,method,line)
        print(name,terms,ties,*line.split()[6:16])

def lineage(path,cfg,items):
    assert cfg[1]=='recursive'
    import json
    for i,item in enumerate(items,1):
        print('family',item['seed'],'reuse',item['history'][2],
              'matching and rejected context probes',item['probe'][1][:2])
        print('id parent local_seconds members transfer final_A_mol_per_L')
        drifts=[]
        for j in range(1,7):
            event=json.loads(read(path/f'family{i}',j))[0]['event']
            drifts.extend(step[-1] for step in event["steps"])
            print(event['uid'],event['parent'],event['steps'][-1][0],event['ids'],
                  event['disposition'],event['final'][1][2])
        print('max normalized drift within occurrences (linear, angular, mechanical)',
              *map(max,zip(*drifts)))

def export(path,cfg,items,pin):
    # Only verified, known files. Never copy an arbitrary directory tree.
    from research19 import head
    out=path.with_name(path.name+'-export')
    out.mkdir(mode=0o700)
    for i in range(len(items)+1):
        if i and cfg[1]=='recursive':
            src=path/f'family{i}'
            dest=out/src.name
            dest.mkdir(mode=0o700)
            for j in range(7):
                store(dest,j,read(src,j))
            with (dest/'gravity.gz').open('xb') as f:
                f.write((src/'gravity.gz').read_bytes())
                f.flush()
                os.fsync(f.fileno())
            sync(dest)
        store(out,i,read(path,i))
    sync(out.parent)
    assert head(out,len(items))==pin
    print(pack([cfg,pin,items]).decode())
