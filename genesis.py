"""Run with python3 -ISB genesis.py from the unpacked source directory."""
import os
import re
import sys
from pathlib import Path

def main():
    if not (__debug__ and sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode):
        raise SystemExit('Use python3 -ISB genesis.py without optimization.')
    if Path(__file__).resolve().parent != Path.cwd() or Path('target').is_symlink():
        raise SystemExit('Run from the source root with a local target directory.')
    if len(sys.argv)==1 or sys.argv[1] in ('-h','--help'):
        print(__doc__)
        print('doctor | profiles | sort | ACTION NAME [options]')
        print('init run inspect suspend resume verify lineage report export')
        print('init NAME --profile math|recursive --seed 18 --families 1')
        print('run NAME --pin HEAD [--segments N]   Add --lanes 2 consistently for dual mode.')
        print('See QUICKSTART.md for the complete command sequence.')
        return
    action=sys.argv[1]
    if action=='doctor':
        if len(sys.argv)!=2:
            sys.exit('doctor takes no options.')
        sys.path.insert(0,str(Path.cwd()))
        from doctor import main as diagnose
        return diagnose()
    if sys.version_info < (3,13):
        sys.exit('Use CPython 3.13.5. See QUICKSTART.md.')

    if action in ('profiles','sort'):
        name='example'
        options=sys.argv[2:]
    else:
        if len(sys.argv)<3 or not re.fullmatch('[A-Za-z][A-Za-z0-9_-]{0,39}',sys.argv[2]):
            raise SystemExit('Specify a short local campaign name using letters, digits, _ or -.')
        name=sys.argv[2]
        options=sys.argv[3:]
    if action=='export' and len(name)>33:
        raise SystemExit('Use names of at most 33 characters for export.')
    sys.argv[1:]=['target/'+name,action,*options]
    sys.path.insert(0,str(Path('engine').resolve()))
    import research19
    os.umask(0o077)
    research19.cli()

if __name__=='__main__':
    try:
        main()
    except BlockingIOError:
        sys.exit('Workspace busy. Wait for the current operation to finish.')
    except (AssertionError,ValueError,IndexError,KeyError,TypeError,OSError,RuntimeError,EOFError):
        sys.exit('Rejected. Check build, options, resources, unique name and trusted latest pin. Preserve prior receipts.')
