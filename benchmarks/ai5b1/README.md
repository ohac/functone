# AI5b.1 Phase Profiling

This directory contains the opt-in Phase profiler, repeatable workload
commands, and raw per-process results. Generated Projects, WAVs, profiles, and
temporary output directories are created under the system temporary directory
and removed by the harness.

Build two Native Release binaries from the same checkout:

```sh
nix develop -c cargo build --release -p functone-cli --locked
cp target/release/functone /tmp/functone-plain
nix develop -c cargo build --release -p functone-cli --locked --features render-profiling
cp target/release/functone /tmp/functone-profiled
```

Run the AI5a-compatible W02–W08 matrix with one warm-up and five measured
child processes per phase:

```sh
python3 benchmarks/ai5a/run.py --binary /tmp/functone-plain \
  --output /tmp/ai5b1-plain.json --runs 5 --warmups 1 --workloads W02-W08
python3 benchmarks/ai5a/run.py --binary /tmp/functone-profiled \
  --output /tmp/ai5b1-profiled.json --runs 5 --warmups 1 \
  --workloads W02-W08 --profile
```

`--profile` sets `FUNCTONE_PROFILE_PATH` to a unique sidecar path for each
child process. The CLI creates that file exclusively and never overwrites an
existing path. Profiling data does not appear on normal stdout or in Render
Reports. The `render-profiling` Cargo feature is off by default; when disabled,
phase scopes compile to no-op values without timers, locks, or recording
allocations. With the feature enabled but no profile path set, timing remains
inactive.

Edit/re-render workloads B08–B10 use managed copies of the Jazz and Frequency
of Blue fixtures:

```sh
python3 benchmarks/ai5b1/workflows.py --binary /tmp/functone-profiled \
  --output /tmp/ai5b1-edits.json --runs 3
```

The checked-in `current_unprofiled.json`, `current_profiled.json`,
`edit_workflows_verified.json`, and `analysis_profiled.json` are raw results for
this run. They retain every
warm-up and measured sample, per-process wall/CPU/RSS, exit status, output
hashes, Runtime Cache counters when available, and internal Phase samples.
The files normalize repository/temp paths and omit the external binary's full
path while retaining its digest and version.

All timing scopes are inclusive and may nest. Never sum nested intervals to
compute process time. The `render_pipeline_bytes_inclusive` scope contains
composition preparation/rendering and output encoding; dedicated scopes show
selected children. The Runtime `operation.*` counters represent operation
execution on cache misses, and `units` are input audio channel-frames (source
operations have zero input units). Voice source generator counters are
separate from later Runtime graph evaluation.
