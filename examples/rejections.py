"""Post-suite checks inside a throwaway extraction, without private imports."""
from pathlib import Path
import json,subprocess,sys,os,fcntl
def cli(*args,ok=False):
    result=subprocess.run([sys.executable,'-ISB','genesis.py',*args],capture_output=True,timeout=30)
    assert (result.returncode==0)==ok,(args[0],result.returncode)
    if not ok:assert not result.stdout
    return result.stdout.strip().decode()

for argv in [('init','../outside'),('init','bad','--lanes','3'),('init','bad','--lanes','0'),
             ('init','bad','--profile','gpu'),('init','bad','--families','7'),('init','bad','--seed','3'),
             ('init','bad','--profile','recursive','--seed','18','--families','2')]:
    cli(*argv)
assert not Path('target/bad').exists()
fd=os.open('target',os.O_DIRECTORY)
try:
    fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
    cli('init','other','--lanes','2')
finally:os.close(fd)
pin=cli('init','control',ok=True)
latest=cli('run','control','--pin',pin,ok=True)
cli('verify','control','--pin',pin)
cli('verify','control','--pin',latest,'--lanes','2')
cli('export','control','--pin',latest,ok=True)
f=Path('target/control-export/1')
obj=json.loads(f.read_bytes())
obj['cases']['biased'][-1]='finite-fit'
f.unlink()
f.write_text(json.dumps(obj))
cli('verify','control-export','--pin',latest)
cli('verify','control','--pin',latest,ok=True)
print('PASS invalid paths, configurations, cap, simultaneous launch, stale pin, lane mismatch, tampered copy, original intact')
