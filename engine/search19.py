"""Blind grid search. No simulator, truth labels or validation observations here."""
from random import Random
from time import monotonic_ns
MODELS=[(a,b,k) for a in (6,8,10) for k in range(6) for b in (range(1,6) if k else [0])]
ARMS='full random strata sparse lazy novelty prefix memo inherited'.split()

def ordering(arm,features,available,key,hint):
    ids=sorted(available)
    if arm=='random':
        Random(key).shuffle(ids)
    elif arm=='strata':
        streams=[[i for i in ids if MODELS[i][2]==k] for k in range(6)]
        rng=Random(key)
        for group in streams:rng.shuffle(group)
        ids=[group[j] for j in range(max(map(len,streams))) for group in streams if j<len(group)]
    elif arm=='sparse':
        ids.sort(key=lambda i:(bool(MODELS[i][1]),MODELS[i][1]))
    elif arm=='novelty':
        # Farthest first in predicted response at the two training endpoints.
        points={}
        for i in ids:
            a,b,k=MODELS[i]
            points[i]=[a*f[0]+b*f[k] for f in (features[0],features[-1])]
        left=dict.fromkeys(ids,10**40)
        ids=[]
        while left:
            pick=max(left,key=left.get)
            del left[pick]
            ids.append(pick)
            x,y=points[pick]
            for i in left:
                u,v=points[i]
                left[i]=min(left[i],(u-x)**2+(v-y)**2)
    elif arm in ('memo','inherited'):
        ids.sort(key=lambda i:i not in hint)
    return ids

def fit(features,response,key,hint):
    assert len(features)==len(response)==16
    available=[i for i,(_,_,k) in enumerate(MODELS) if all(f[k]!=None for f in features)]
    proofs={}
    elapsed={}
    for arm in ARMS:
        start=monotonic_ns()
        ids=ordering(arm,features,available,key,hint)
        best=None
        ties=[]
        cuts=[]
        for i in ids:
            a,b,k=MODELS[i]
            loss=0
            for n,(f,r) in enumerate(zip(features,response),1):
                loss+=(a*f[0]+b*f[k]-r)**2
                if arm!='full' and (arm!='prefix' or n%4==0) and best!=None and loss>best:
                    break
            cuts.append(chr(64+n))
            if best==None or loss<best:
                best=loss
                ties=[]
            if loss==best:
                ties.append(i)
        proofs[arm]=[best,sorted(ties),''.join(cuts),ids[:8]]
        elapsed[arm]=monotonic_ns()-start
    return proofs,elapsed
