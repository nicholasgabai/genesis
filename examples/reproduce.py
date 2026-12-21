"""One trusted workspace. Verification is repeated from exported receipts."""
import subprocess
import json
from collections import Counter
from pathlib import Path
import sys
import time

if not (__debug__ and sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode):
    raise SystemExit('Use python3 -ISB examples/reproduce.py')
expected=json.loads(Path('examples/expected.json').read_text())
expiry=time.monotonic()+300

def run(*args):
    left=expiry-time.monotonic()
    assert left>0
    result=subprocess.run([sys.executable,'-ISB','genesis.py',*args],capture_output=True,
                          text=True,timeout=min(left,180))
    if result.returncode:raise SystemExit('Example failed. Check resources and use a fresh workspace.')
    return result.stdout.strip()

def experiment(name,profile,lanes,n):
    def call(action,*args):
        return run(action,name,'--lanes',str(lanes),*args)
    pin=call('init','--profile',profile,'--seed','18' if n==1 else '19031','--families',str(n))
    pin=call('run','--pin',pin,'--segments',str(min(3,n)))
    if n>1:
        assert call('suspend','--pin',pin)==pin
        assert 'verified 3 ' in call('inspect','--pin',pin)
        pin=call('resume','--pin',pin)
    audit=call('verify','--pin',pin)
    ids=[line.split()[1] for line in audit.splitlines()[:-1]]
    assert ids==expected['one' if n==6 else name]
    _,token,items=json.loads(call('export','--pin',pin))
    assert pin==token and len(items)==n
    assert run('verify',name+'-export','--lanes',str(lanes),'--pin',pin).splitlines()[:-1]==audit.splitlines()[:-1]
    if profile=='recursive':
        links=call('lineage','--pin',pin)
        assert links.count('transferred')==5*n
        print(links if n==1 else f'{n} families checked')
    totals=Counter()
    terms=Counter()
    models=set()
    for item in items:
        assert len(item['identities'])==10
        assert item['probe'][0][:2]==item['probe'][1][:2]==[1,8]
        for case,row in item['cases'].items():
            totals[row[-1]]+=1
            if row[-1]=='finite-fit':
                assert row[4]==[row[2]]
                models.add(row[2])
            if len(row)>2:
                for arm,proof in row[1].items():
                    terms[arm]+=sum(ord(x)-64 for x in proof[2])
        biased=item['cases']['biased']
        assert len(biased[3])==1 and biased[2] not in biased[3] and not biased[4]
    if n==6:
        assert totals==expected['counts'] and len(models)==27
        assert terms['random']==14943
        assert terms['memo']==terms['inherited']==17516 and terms['full']==88416
        for item,gain in zip(items,expected['gains'],strict=True):
            assert item['cases']['observed'][4]==[31+gain]
            assert item['work']==38570000
            assert [x[-1] for x in item['history'][1][1]]==[False,True]
    print(name,dict(totals),'distinct confirmed',len(models))
    print(call('report','--pin',pin).splitlines()[1])
    return ids

print(run('profiles'))
experiment('math','math',1,1)
print(run('sort'))
experiment('smoke','recursive',1,1)
serial=experiment('serial','recursive',1,6)
assert serial==experiment('parallel','recursive',2,6)
print('All demonstrations verified with matching scientific signatures.')
