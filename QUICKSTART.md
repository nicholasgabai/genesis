# Build and run

Use a trusted writable extraction in a private directory. Verify the archive digest against an independently supplied approved value before extraction. Run from the directory containing Cargo.toml. Use a clean parent path without inherited Cargo configuration. The archive includes all project source. There is no installer, registry fetch or external Python package.

The tested baseline is Raspberry Pi aarch64 Linux with procfs, sysfs thermal zone 0, Linux pidfds, fork, file locks, hard links and directory synchronization on a local filesystem. Use stable Rust 1.100.1 with Cargo, edition 2024, system C linker and libc, CPython 3.13.5 with standard library, Bash and GNU core utilities. Use maintained security patches and recheck results on changed versions. Earlier versions and other platforms are unqualified. Obtain tools separately. Ordinary use needs neither administrator privileges nor a network connection.

```bash
sha256sum --quiet -c SHA256SUMS
cargo build --frozen --release -j1 --bin g111
python3 -ISB genesis.py --help
python3 -ISB genesis.py doctor
python3 -ISB genesis.py profiles
```

## First experiment

Use Bash and new names. A pin is a trusted chain head. Save the printed values separately from the working data. The worker executable is internal.

```bash
set -eo pipefail
g(){ python3 -ISB genesis.py "$@"; }
p=$(g init basic --profile math --seed 18)
p=$(g run basic --pin "$p")
g verify basic --pin "$p"
g report basic --pin "$p"
g sort
```

Look for a finite fit in the observed row, ambiguity under darkness and a contradicted biased fit. Sorting prints full sort and partial selections with identical top five pairs.

## Evolution and restart

The recursive profile includes continuous evolution and inverse search within each occurrence. A segment is one independent family. Start serially, or add the same explicit two-lane setting on every call.

```bash
p=$(g init motion --profile recursive --seed 19031 --families 2)
p=$(g run motion --segments 1 --pin "$p")
g inspect motion --pin "$p"
g suspend motion --pin "$p"
p=$(g resume motion --pin "$p")
g lineage motion --pin "$p"
g report motion --pin "$p"
g export motion --pin "$p" >target/summary.json
g verify motion-export --pin "$p"
```

Each run stops at a committed boundary. Suspend checks that parked prefix. Keep the last trusted pin if a run fails. Preserve failed tails separately and restore only the matching complete prefix into a fresh directory. Lost trust requires fresh computation. The export creates a complete directory under target and a separate JSON summary on standard output. Keep the directory to verify. Keep generated results private since they contain local resource samples.

## Two lanes

```bash
p=$(g init dual --profile recursive --seed 18 --lanes 2)
p=$(g run dual --pin "$p" --lanes 2)
g verify dual --pin "$p" --lanes 2
```

The workspace must be idle, the name unused for initialization, and the latest pin and lane count unchanged. Use names of 1–33 ASCII letters, digits, hyphens or underscores starting with a letter for export. A rejected run can indicate missing tools, insufficient free resources, invalid inputs, a busy lock, absent thermal sensors or a mismatched pin. Do not disable assertions or remove locks. Rebuild after moving the directory. See BENCHMARKS.md for repeatable tests and ARCHITECTURE.md for resource limits.

## Troubleshooting

Compare the approved SHA-256 with the archive before unpacking. In an empty private directory, run sha256sum on the archive, then use tar -xf with the trusted file. The internal manifest checks the payload only. Keep your pin private and separate. Use a fresh name and run the examples once per extraction as described in [Benchmarks](BENCHMARKS.md).

Help works without a built worker. The doctor command checks tool presence, platform and local facilities and briefly tests links, synchronization and locks with disposable files. Run rustc --version and cargo --version separately to confirm exact versions. No tools are installed. If the worker is missing, build first. Use the specified Linux filesystem and a writable workspace. Leave at least 2 GiB disk and 1 GiB available RAM for admission. Allow extra space for building. If load or temperature is high, wait. Missing sensors or pidfds require another supported machine. Do not bypass safety checks.

To stop safely choose --segments 1 on run, wait for the printed pin, then use suspend as above. Never delete an active lock or count a terminated process as a checkpoint. Wait for any active operation to finish before resuming. Use a new directory after an unverified interruption. A reported external Python-only trial on x86-64 with Python 3.12 did not build or exercise the native engine. That platform remains unqualified.
