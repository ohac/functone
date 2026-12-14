# AI5b.2 Before/After Benchmark Record

These measurements compare the requested baseline commit
`0cbd26cd4401681ec9257d48bdd1a09c8df0f771` with the AI5b.2 source change.
The four raw JSON files preserve every timed trial and its child-process
wall/user/system time, Peak RSS, output hashes, and profiler records where
enabled:

- [`before_release.json`](before_release.json)
- [`after_release.json`](after_release.json)
- [`before_profiled.json`](before_profiled.json)
- [`after_profiled.json`](after_profiled.json)

## Reproduction

Use the repository's pinned Nix development environment and the AI5a harness.
Build time is outside each timed CLI invocation. The baseline must be built
from the baseline source, not from a later commit:

```sh
mkdir -p /tmp/functone-ai5b2-baseline
git archive 0cbd26cd4401681ec9257d48bdd1a09c8df0f771 \
  | tar -x -C /tmp/functone-ai5b2-baseline
cd /tmp/functone-ai5b2-baseline
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c cargo build --release -p functone-cli --locked \
  --features functone-cli/render-profiling
```

Run the harness from each source tree, writing result files to a separate
location. For baseline use the baseline binary; for after use the AI5b.2
binary. The normal release matrix and profiler subset used here were:

```sh
nix develop -c python3 benchmarks/ai5a/run.py \
  --binary target/release/functone \
  --output /tmp/ai5b2-release.json \
  --runs 5 --warmups 1 --workloads W02-W08
nix develop -c python3 benchmarks/ai5a/run.py \
  --binary target/release/functone \
  --output /tmp/ai5b2-profiled.json \
  --runs 5 --warmups 1 --profile --workloads W04,W08
```

Build the profiled binary from the same source tree before its run. This
sampling includes five independent Stem processes for W07 and one multi-output
process for W08. W07's reported memory is the maximum per-child Peak RSS, not
the sum. A fresh CLI process is not a cold OS page-cache run. The recorded
baseline suite was run before the optimized suite rather than interleaved, so
timing differences may include host drift; no outlier was removed.

## Reading the profiler

For the `input_hash` phase, `calls` counts node-level hash scopes and `units`
counts input signals whose hashes were computed. In this graph each signal
contributes one hash target. When no Cache is supplied, the optimized build
does not emit this scope. The shared Stem render still uses hashes for nodes
that require Runtime Cache keys. The raw JSON's `measurement_source_state`
field distinguishes baseline-source runs from AI5b.2-source runs; the harness
itself otherwise reports the currently checked-out commit metadata.

Timing summaries and caveats are in [`AI5B2_COMPLETION.md`](../../docs/AI5B2_COMPLETION.md).
