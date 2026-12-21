"""P17 detached arithmetic. No native tree, gravity or ranking calls."""
import sys
from audit import *
from statistics import mean,median

def near(a,b):
    assert len(a)==len(b)
    for x,y in zip(a,b):
        assert math.isfinite(x) and abs(x-y)<=2e-10*max(1,abs(y)),(x,y)

def distance(a,b):
    assert len(a)==len(b)
    return max(map(math.dist,a,b))

def projection(z,mode,words):
    # Independently split original slot lists. Every level partitions a parent.
    n=len(z);order=list(range(n));nodes=[]
    todo=[(0,n,0)]
    for start,end,depth in todo:
        assert len(todo)<=160
        ids=order[start:end]
        mass=math.fsum(z[i][0] for i in ids)
        cm=[math.fsum(z[i][0]*z[i][j] for i in ids)/mass for j in (1,2)]
        edges=[(min(c),max(c)) for c in zip(*(z[i][1:3] for i in ids))]
        widths=[b-a for a,b in edges]
        children=[]
        if depth<32 and max(widths)>0 and len(ids)>(1 if mode>=2 and n<=8 else 8):
            parts=defaultdict(list)
            for i in ids:
                x,y=z[i][1:3]
                parts[2*(2*y>=sum(edges[1]))+(2*x>=sum(edges[0]))].append(i)
            off=start
            for key in sorted(parts):
                chunk=parts[key]
                order[off:off+len(chunk)]=chunk
                children.append(len(todo))
                todo.append((off,off+len(chunk),depth+1));off+=len(chunk)
            assert off==end
        nodes.append((ids,mass,cm,widths,children))
    assert int(next(words))==len(nodes)
    signature=int(next(words))
    assert [int(next(words)) for _ in z]==order
    for (begin,end,_),(ids,m,c,_,_) in zip(todo,nodes):
        assert [int(next(words)),int(next(words))]==[begin,end]
        near([float(next(words)) for _ in range(3)],[m,*c])
        assert sorted(ids)==sorted(order[begin:end])
    # Nodes borrow the full member state. Check the additive projections on every split.
    def conserved(ids):
        return [math.fsum(z[i][0]*z[i][j] for i in ids) for j in (3,4)]+[math.fsum(z[i][0] for i in ids)]
    for ids,_,_,_,ch in nodes:
        if ch:
            members=[i for j in ch for i in nodes[j][0]]
            assert sorted(members)==sorted(ids) and conserved(ids)==conserved(members)
    return nodes,signature

def field17(z,mode,words):
    n=len(z)
    if not mode:return acc(z),[n*(n-1)//2,0,0]
    nodes,signature=projection(z,mode,words)
    trace=pair=group=visits=0;values=[]
    for i,r in enumerate(z):
        p=r[1:3];stack=[0];sources=[];owner=[]
        while stack:
            k=stack.pop();visits+=1
            ids,m,c,w,ch=nodes[k]
            d=math.dist(p,c);radius=math.hypot(*w)
            take=False
            if i not in ids and len(ids)>1:
                if mode==1:take=bool(ch) and max(w)<.8*d
                else:take=radius<.8*d and (mode==2 or 2*G*nodes[0][1]*radius/(d-radius)**3<=.0001)
            trace=((trace<<7)&(2**64-1)|trace>>57)^((i<<32)+(4*k)+2*take+int(not ch))
            if take:
                group+=1;sources.append((m,c));owner.extend(ids)
            elif ch:stack.extend(reversed(ch))
            else:
                for j in ids:
                    if j!=i:
                        pair+=1;owner.append(j);sources.append((z[j][0],z[j][1:3]))
        assert sorted(owner+[i])==list(range(n))
        values.append([math.fsum(G*m*(c[u]-p[u])/math.hypot(c[0]-p[0],c[1]-p[1],.25)**3
                                  for m,c in sources) for u in range(2)])
    assert signature==trace
    return values,[pair,group,visits]

def evaluate(z,mode,ticks,line):
    words=iter(line.split())
    def phase(state):
        f,count=field17(state,mode,words)
        recorded=[[float(next(words)),float(next(words))] for _ in state]
        for x,y in zip(recorded,f):near(x,y)
        return recorded,count,distance(recorded,acc(state))
    a,u,e=phase(z)
    # Second tree uses output positions. Its record is self-delimiting from the right.
    fields=line.split()
    body=list(map(float,fields[-10-4*len(z):-10]))
    end=[[r[0],*body[4*i:4*i+4]] for i,r in enumerate(z)]
    b,v,f=phase(end)
    for x in body:assert float(next(words))==x
    h=1/ticks
    for old,new,p,q in zip(z,end,a,b):
        near(new[1:3],[old[j+1]+h*old[j+3]+h*h*p[j]/2 for j in (0,1)])
        near(new[3:],[old[j+3]+h*(p[j]+q[j])/2 for j in (0,1)])
    metrics=list(map(int,words))
    assert len(metrics)==10 and metrics[:3]==[x+y for x,y in zip(u,v)]
    assert sum(metrics[:3])<=250000 and metrics[3]==(840 if mode else 104)*len(z) and metrics[4]==500000
    build,force,total,rss,wall=metrics[-5:]
    assert 0<=build and 0<force and build+force<=total<=wall<=30e9 and 0<rss<=262144
    return end,metrics,max(e,f),a

def ranking(data,k,m,layout,method,line):
    t=line.split();n=128
    assert len(t)==6+2*k+7 and t[0]=='0' and len(t[5])==128
    calls,terms,ops,held=map(int,t[1:5])
    seq=list(map(int,t[5]))
    ties,bounds,skip,tariff,setup,rss,time=map(int,t[-7:])
    assert tariff==980000 and 0<=setup<=time<=30e9 and 0<rss<=262144
    assert all(0<=b<=4 for b in seq)
    def loss(i,rows):
        j=i%8 if layout==2 else i
        return sum((y-(j%16-8)*x-(j//16-16)*x*x)**2 for x,y in rows)
    ref=sorted((loss(i,data[:m]),i) for i in range(n))
    assert list(map(int,t[6:-7]))==[a for v,i in ref[:k] for a in (i,v)]
    assert held==loss(ref[0][1],data[m:]) and ties==sum(1<<i for v,i in ref if v==ref[0][0])
    assert all(seq[i]==4 for _,i in ref[:k])
    cuts=[0,1,m//4,m//2,m]
    for i,s in enumerate(seq):
        if s<4:
            if s==0:
                assert method==9
                assert min(loss(j,data[:4]) for j in range(i//8*8,i//8*8+8))>ref[k-1][0]
            else:assert loss(i,data[:cuts[s]])>ref[k-1][0]
    used=seq[:8] if method==8 and layout==2 else seq
    assert terms==sum(cuts[s] for s in used) and skip==seq.count(0)
    if method==9:
        limit=10**30;checked=0;pool=[]
        for j in range(0,n,8):
            if len(pool)>=k:
                checked+=1;limit=sorted(pool)[k-1]
                lower=sum(
                          max(0,min(y-(i%16-8)*x-(i//16-16)*x*x for i in ([0,7] if layout else [j,j+7])),
                              min((i%16-8)*x+(i//16-16)*x*x-y for i in ([0,7] if layout else [j,j+7])))**2
                          for x,y in data[:4])
                assert (seq[j]==0)==(lower>limit)
            pool.extend(loss(i,data[:m]) for i in range(j,j+8))
        assert checked==bounds
    else:assert bounds==skip==0
    assert calls==({1:n,7:n,8:len(used),2:n+seq.count(4)}.get(method,sum(seq)))
    # Verify charged heap operations using an unordered collection and linear minima.
    complete=seq.count(4)
    expected=0 if method in (1,7,8) else 2*complete-k
    if method in (2,3):
        frontier=[(loss(i,data[:1]),i,1) for i in range(n)]
        used_stage=[1]*n;solutions=[];expected+=n
        while frontier:
            limit=sorted(solutions)[k-1] if len(solutions)>=k else 10**30
            best=min(frontier);frontier.remove(best);expected+=1
            lo,i,j=best
            if lo>limit:break
            j=4 if method==2 else j+1
            used_stage[i]=j
            lo=loss(i,data[:cuts[j]])
            if j==4:solutions.append(lo)
            elif lo<=limit:
                frontier.append((lo,i,j));expected+=1
        assert used_stage==seq
    assert ops==expected
    return [terms,bounds,skip,time,ties.bit_count(),ops]
