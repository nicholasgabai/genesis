"""P18.1 family advancement with controlled, joined proposal waves."""
from evidence import *
def head(path,n):
    pin=''
    for j in range(n+1):pin=chain(pin,read(path,j))
    return pin
