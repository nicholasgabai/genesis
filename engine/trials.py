"""Paired P15 controls. Independent read mode never launches the native workers."""
from audit15 import *
import gzip
def canonical(row):
    a=deepcopy(row)
    if 'schema' in a:
        del a['name']
        return a
    del a['elapsed']
    for step0 in a['steps']:step0[4]=step0[4][:-5]
    if a['flow']:a['flow']=stable(a['flow'])
    for child in a['children']:child['proof']=child['proof'][:-2]
    return a
def protected_read(f):
    v=f.readline(131072)
    assert v.endswith(b'\n') and len(v)<131072
    obj=json.loads(v);assert v==pack(obj)+b'\n'
    return obj
def emit(f,x):
    v=pack(x)+b'\n';assert len(v)<131072 and f.tell()+len(v)<64<<20
    f.write(v)
