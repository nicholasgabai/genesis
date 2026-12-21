"""Local preflight. No scientific execution or changes to admission checks."""
import os
import shutil
import sys
import tempfile
from pathlib import Path


def check_workspace():
    import fcntl
    for root in (Path('.'), Path('target')):
        if root.is_symlink():
            raise ValueError
        if not root.exists():
            continue
        fd = os.open(root, os.O_DIRECTORY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            with tempfile.TemporaryDirectory(dir=root) as name:
                a, b = Path(name)/'a', Path(name)/'b'
                with a.open('xb') as stream:
                    os.fsync(stream.fileno())
                os.link(a, b)
                os.replace(b, Path(name)/'c')
                os.fsync(fd)
        finally:
            os.close(fd)
    return True


def pidfd():
    os.close(os.pidfd_open(os.getpid()))
    return True


def main():
    if sys.platform != 'linux':
        sys.exit('Linux required for this profile.')
    checks = {
        'CPython 3.13.5': lambda: sys.implementation.name == 'cpython' and sys.version_info[:3] == (3, 13, 5),
        'aarch64 Linux': lambda: os.uname().machine == 'aarch64',
        'Rust compiler on PATH': lambda: shutil.which('rustc'),
        'Cargo on PATH': lambda: shutil.which('cargo'),
        'worker built': lambda: Path('target/release/g111').is_file() and os.access('target/release/g111', os.X_OK),
        'pidfd': pidfd,
        'memory available': lambda: int(Path('/proc/meminfo').read_text().split('MemAvailable:')[1].split()[0]) >= 1<<20,
        'storage free': lambda: shutil.disk_usage('.').free >= 2<<30,
        'thermal zone': lambda: 0 < int(Path('/sys/class/thermal/thermal_zone0/temp').read_text()) < 78000,
        'load': lambda: os.getloadavg()[0] < 6,
        'writable local filesystem, links, sync and locks': check_workspace,
    }
    failed = False
    for label, check in checks.items():
        try:
            good = bool(check())
        except BlockingIOError:
            sys.exit('Workspace busy. Wait for the current operation.')
        except (OSError, AttributeError, ValueError, IndexError, ImportError):
            good = False
        print('OK' if good else 'CHECK', label)
        failed |= not good
    if failed:
        sys.exit('See QUICKSTART.md before running.')
    print('Preflight only. Every campaign repeats its own admission checks.')
