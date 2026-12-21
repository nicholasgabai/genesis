"""Detached reconciliation over emitted events. No production dispatcher calls."""
from family15 import *
def independent(seed,occ,lane):
    def scramble(x):
        for shift,mult in [(30,0xbf58476d1ce4e5b9),(27,0x94d049bb133111eb)]:
            x=((x^(x>>shift))*mult)&0xffffffffffffffff
        return x^(x>>31)
    base=seed^(occ<<32)^((lane+1)<<56)
    return scramble((scramble(base)+0x9e3779b97f4a7c15)&0xffffffffffffffff)
