"""Independent expression enumerator, dimensions and mass-free regression oracle."""
from itertools import product,combinations,combinations_with_replacement
from math import sin,sqrt,isfinite,fsum
from collections import Counter
import json,sys,subprocess
if not __debug__:raise RuntimeError('assertions required')
def grammar():
 yield from [(i,0,0) for i in range(3)]
 for j in range(2):
  for k in (3,4,5):yield k,j,0
 yield from [(6,a,b) if a!=2 else (10,0,0) for a,b in combinations_with_replacement(range(3),2)]
 for a,b in product(range(3),repeat=2):yield (7,a,b) if (a,b)!=(2,2) else (11,0,0)
 yield 8,0,1
 for a,b in product(range(3),range(2)):yield 9,a,b
 for i in range(3,31):
  for a in (0,1):yield 6,a,i;yield 8,a,i;yield 9,i,a
  yield 5,i,0
  if 9<=i<15:
   for j in range(i,15):yield 8,i,j
G=list(grammar());assert len(G)==len(set(G))==248
sizes=[];trees=[];poly=[]
def canonical(op,*args):
 return (op,*sorted(args,key=str)) if op in ('+','*') else (op,*args)
def polyop(op,a,b):
 if op in (6,7):
  c=Counter(a)
  for k,v in b.items():c[k]+=v*(1 if op==6 else -1)
 else:
  c=Counter()
  for (i,j),v in a.items():
   for (m,n),u in b.items():c[i+m,j+n]+=v*u
 return {k:v for k,v in c.items() if v}
for op,a,b in G:
 if op in (0,1,2,10,11):
  t=('x','y','1')[op] if op<3 else '2' if op==10 else '0'
  p={'x':{(1,0):1},'y':{(0,1):1},'1':{(0,0):1},'2':{(0,0):2},'0':{}}[t]
  size=1
 elif op<6:
  t=canonical(['sq','sqrt','sin'][op-3],trees[a])
  p=polyop(8,poly[a],poly[a]) if op==3 and poly[a]!=None else None
  size=1+sizes[a]
 else:
  t=canonical('+-*/'[op-6],trees[a],trees[b])
  p=polyop(op,poly[a],poly[b]) if op!=9 and None not in (poly[a],poly[b]) else None
  size=1+sizes[a]+sizes[b]
 sizes.append(size);trees.append(t);poly.append(p)
assert max(sizes)==7
def dims(u):
 m=[(0,0,0),(0,0,1),(0,1,0),(0,1,-1),(0,1,-2),(1,0,0)]
 d=[m[u[0]],m[u[1]],m[0]]
 for op,i,j in G[3:]:
  x,y=d[i],d[j];v=None
  if op>=10:v=m[0]
  elif x!=None and y!=None:
   if op==3:v=tuple(2*k for k in x)
   if op==4 and all(k%2==0 for k in x):v=tuple(k//2 for k in x)
   if op==5 and x==m[0]:v=x
   if op in [6,7] and x==y:v=x
   if op in [8,9]:v=tuple(a+b if op==8 else a-b for a,b in zip(x,y))
  d.append(v)
 return d,m[u[2]]
