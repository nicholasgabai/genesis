"""P15 iterative extension of the private G14 controller."""
from physics15 import *
def fresh(cfg):
    return [dict(uid=0,parent=None,at=None,ids=[0,1,2,3],initial=cfg['initial'])]
def advance(cfg,queue,s,seq,issued,old=None,live=False,stop=''):
    start=clock();b=s.budget
    def fault(phase):
        if stop==phase:raise InterruptedError(phase)
    node=queue[0];uid=node['uid'];seed=cfg['seed']
    assert seq==uid<cfg['cap']
    ticks=cfg['ticks'] if uid%2==0 else 96-cfg['ticks']
    h=8/ticks;sub=(ticks//4)**2
    st=deepcopy(node['initial']);n=len(st[0])
    worker=[seed,n,ticks,'lit' if st[1] else 'gravity',0,1,sub]
    steps=[];observed=[];qs=[];ys=[]
    for i in range(4):
        scale=1+i*h/32 if cfg['window']=='expand' else 1.
        z,c=st
        assert all(math.hypot(*r[1:3])<=cfg['limit']*scale for r in z)
        obs=view(z,node['ids'],cfg['observer'],h,scale)
        lamp=(.75+.125*(stream(seed,uid,4)%5))/(scale*scale)
        if c:c[1]=lamp
        previous=None if old is None else old['steps'][i][4]
        st,line=step(worker,st,b,previous)
        if live:assert step(worker,[z,c],b)[1][:-5]==line[:-5]
        d=accounting(node['initial'][0],st[0])
        assert all(math.hypot(*r[1:3])<=cfg['limit']*(scale+(h/32 if cfg['window']=='expand' else 0)) for r in st[0])
        steps.append([(i+1)*h,scale,lamp,obs,line,d])
        if c:
            qs.append(float(line[-15]));ys.append(st[1][2])
            observed.append(probe(st[1],qs[-1]))
    fault('evolution')
    groups=partition(st[0],cfg['mode']=='merge')
    if cfg['mode']=='retain':groups=[]
    if groups:authorize(st[0],groups)
    fault('capture')
    ranks=flow=None
    if observed:
        ranks=rankall(node['initial'][1][2],qs,ys,h,sub,Random(stream(seed,uid,3)))
        i=s.ordinal
        flow=s.objective(1,observed,i, cfg['cap'],None if old is None else old['flow'])
        assert flow[2][0]==exhaustive(1,observed)
        s.ordinal+=1
    fault('validation')
    children=[];ledger=None
    if groups and issued+len(groups)<=cfg['cap']:
        for k,mask in enumerate(groups):
            occ=issued+k
            new,proof,scale=birth(b,seed,occ,st,mask,cfg['mode']!='exact',
                                   None if old is None else old['children'][k]['proof'],live)
            ids=[node['ids'][i] for i in members(mask)]
            children.append(dict(uid=occ,parent=uid,at=4*h,ids=ids,initial=new,mask=mask,proof=proof,scale=scale))
        fault('birth')
        ledger=balance(st,children)
    fault('transfer')
    pending=queue[1:]+children
    assert sorted(sum([v['ids'] for v in pending],[])+([] if children else node['ids'])+s.parked)==[0,1,2,3]
    if not children:s.parked+=node['ids']
    disposition='transferred' if children else 'budget/unresolved' if groups else 'retained'
    reserved=400000+10000*len(children)+(flow[2][9] if flow else 0)
    elapsed=clock()-start if old is None else old['elapsed']
    assert metric(elapsed)
    row=dict(sequence=seq,uid=uid,parent=node['parent'],ids=node['ids'],dt=h,steps=steps,
             final=st,ranks=ranks,probe=observed,flow=flow,groups=groups,children=children,
             transfer=ledger,disposition=disposition,frontier=[x['uid'] for x in pending],
             parked=s.parked.copy(),reserved=reserved,elapsed=elapsed)
    if old is not None:assert pack(row)==pack(old)
    fault('publication')
    return row,pending
def session(cfg,name,path,b):
    s=Session(cfg['policy'],name,path,b)
    s.ordinal=0;s.parked=[]
    return s
