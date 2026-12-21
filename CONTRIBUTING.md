# Contributing

External submissions are closed during local review. For local review, document the model domain, reference algorithm, budget and expected failure before proposing a change. Preserve negative controls and report exact ties. Reproduce the examples and run the one-job test commands. Do not submit private logs, machine details, personal identifiers or third-party material.

For each change identify sources, permissions, required notices and dependency versions. Prefer the standard library. Review licensing, supply-chain risk, resource impact and offline behavior before adding anything. Never relax a tolerance, increase a quota or remove a check to pass a test. Require an independent reference, fixed seeds, counterexamples and a measured before/after comparison with matched inputs and verification costs. Distinguish finite experiments from mathematical proofs and real observations. Preserve unexpected findings privately and seek independent review before disclosure. Release only reviewed milestone snapshots after explicit approval.

## Test a change locally

Use a fresh trusted source directory with the qualified tools from [Quick start](QUICKSTART.md), including rustfmt and Clippy. Keep just one test thread. Run the [demonstrations](BENCHMARKS.md) after these checks in an idle workspace.

```bash
set -eo pipefail
export CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true
cargo fmt --all -- --check
cargo clippy --frozen --all-targets -j1 -- -D warnings
cargo test --frozen -j1
cargo test --frozen --release -j1
cargo build --frozen --release -j1 --bin g111
```
