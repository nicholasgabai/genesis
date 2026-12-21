"""Remove measured times, fresh G6 occurrence handles and local telemetry only."""
from memory import *
import gzip
from campaign import read
def stable(flow):
    l,w,s,_=flow
    return l[:-8]+[l[-3]],[(r[:3],r[7]) for r in w],s
