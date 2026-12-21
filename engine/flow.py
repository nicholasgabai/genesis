from common import *
from decimal import Decimal as Dec,localcontext
from itertools import combinations
Q=1<<36
def plus(a,b):return a[0]+b[0],a[1]+b[1]
def sub(a,b):return a[0]-b[1],a[1]-b[0]
def scale(a,n):return a[0]//n,-(-a[1]//n)
def mul(a,b):
    z=[x*y for x in a for y in b]
    return scale((min(z),max(z)),Q)
def rhs(m,x,y,k):
    if m:return y,sub(sub((0,0),mul(k,x)),scale(plus(mul(mul(x,x),x),y),4))
    transfer=scale(mul(x,y),2)
    return sub(mul(k,x),transfer),sub(transfer,scale(y,4))
def certify(msg,row):
    m,s,*v=map(int,msg.split())
    assert len(v)==6 and m in (0,1) and s in (4,16,64)
    x,y,k=[tuple(z*Q//1024 for z in v[i:i+2]) for i in (0,2,4)]
    assert all(-Q<=a<=b<=Q for a,b in [x,y,k]) and k[0]>=Q//4 and k[1]<=3*Q//4
    assert len(row)==4*s+3 and row[-3]=='60000'
    n=4*s
    for j in range(s):
        X,Y=[(lo-Q//8,hi+Q//8) for lo,hi in (x,y)]
        assert max(map(abs,X+Y))<=2*Q
        a,b=rhs(m,X,Y,k)
        assert all(max(map(abs,z))*8<=Q*n for z in (a,b))
        # Independent time differentiation of the vector field.
        if m:
            third=mul(mul(tuple(3*t for t in X),X),a)
            da,db=b,sub(sub((0,0),mul(k,a)),scale(plus(third,b),4))
        else:
            flux=scale(plus(mul(a,Y),mul(X,b)),2)
            da,db=sub(mul(k,a),flux),sub(flux,scale(b,4))
        dx,dy=rhs(m,x,y,k)
        x,y=[plus(z,plus(scale(d,n),scale(t,2*n*n))) for z,d,t in [(x,dx,da),(y,dy,db)]]
        assert tuple(map(int,row[4*j:4*j+4]))==x+y
    return x,y
def center(m,p):
    with localcontext() as ctx:
        ctx.prec=42
        x,y,k=[Dec(a+b)/2048 for a,b in zip(p[::2],p[1::2])]
        def f(x,y):
            if m:return y,-x*(k+x*x/4)-y/4
            return x*(k-y/2),y*(x/2-Dec('.25'))
        h=Dec(1)/512
        for _ in range(128):
            a,b=f(x,y);c,d=f(x+h*a/2,y+h*b/2)
            e,g=f(x+h*c/2,y+h*d/2);u,v=f(x+h*e,y+h*g)
            x+=h*(a+2*c+2*e+u)/6;y+=h*(b+2*d+2*g+v)/6
        return x*Q,y*Q
