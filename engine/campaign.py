"""Serial controller for private, bounded, native generations. Run with assertions enabled."""
from memory import *
def exe(b,cmd,raw=b'',fail=False):
    b.take()
    a=subprocess.run(['target/release/'+cmd[0],*cmd[1:]],input=raw,capture_output=True,timeout=30)
    assert a.returncode==int(fail) and len(a.stdout)<131072
    if fail:assert not a.stdout and b'budget' in a.stderr
    return a.stdout.decode()
def store(base,i,data):
    # One immutable research receipt per complete generation. No replacement of evidence.
    assert len(data)<131072
    with tempfile.NamedTemporaryFile(dir=base,delete=False) as f:
        f.write(data);f.flush();os.fsync(f.fileno())
    os.link(f.name,base/str(i));os.unlink(f.name)
    sync(base)
def sync(base):
    fd=os.open(base,os.O_RDONLY|os.O_DIRECTORY)
    try:os.fsync(fd)
    finally:os.close(fd)
def read(base,i):
    f=base/str(i)
    assert not f.is_symlink() and f.is_file() and f.stat().st_nlink==1 and f.stat().st_size<131072
    raw=f.read_bytes()
    assert len(raw)<131072
    return raw
def chain(pin,raw):return digest(pin.encode()+raw)
