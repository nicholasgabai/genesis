# GENESIS

**GENESIS Project · v1.0.0-alpha.1 · [MIT](LICENSE)**

This local source candidate awaits independent review and publication approval.

Can the structure of an evolving system help decide which computations to perform next? GENESIS is a headless CPU research tool. It evolves small synthetic systems, groups related information into bounded computational horizons and tests competing equations against held-out observations. A computational black hole describes a local search and capture mechanism. The Dark Matter Engine accounts for work and memory. Neither is presented as an astronomical explanation.

## Five-minute first fit

With prerequisites installed, the build and first checked fit took under a minute on the review system. Allow for machine variation. Follow [Quick start](QUICKSTART.md) to check integrity and prerequisites. From the trusted source root run these commands in Bash with a fresh campaign name.

```bash
set -eo pipefail
cargo build --frozen --release -j1 --bin g111
python3 -ISB genesis.py doctor
p=$(python3 -ISB genesis.py init first --profile math --seed 18)
p=$(python3 -ISB genesis.py run first --pin "$p")
python3 -ISB genesis.py verify first --pin "$p"
python3 -ISB genesis.py report first --pin "$p"
```

A prior equation can guide a new search. Reusing a numerical answer also requires verified inputs, units, objective, model revision, method and environmental assumptions. A changed dependency can require fresh evaluation.

Start with the observed case and compare it with darkness. Several equations can explain the same observations. A good training fit can also fail an independent check. [Reproduce all seven examples](BENCHMARKS.md) to inspect continuous evolution, synthetic descendants, reuse, ranking, parallel equivalence and falsification.

Only the documented Linux aarch64 configuration has native qualification. Default execution is serial. Two local lanes require explicit selection. No universal speed advantage, physically validated baby universes or new natural law has been demonstrated.

Read the [architecture](ARCHITECTURE.md), [scientific contract](SCIENCE.md), [equation catalog](docs/G2_REGISTRY.md) and [roadmap](ROADMAP.md). See [components](components.json), [references](THIRD_PARTY.md), [security](SECURITY.md), [citation](CITATION.md), [contributing](CONTRIBUTING.md) and [changes](CHANGELOG.md).
