# AI8c long-form rendering benchmark

This harness reuses the public AI5c Jazz generator and measures Native CLI
children with Linux `wait4`. Generated Projects, WAVs, and persistent caches
live in a temporary directory. The matrix checks 192, 320, and 640 seconds,
runs `large` and `native_longform` validation, then measures uncached,
cold-cache, and warm-cache full renders and a one-second Exact Range. It
records per-child Wall/User/System CPU and Peak RSS, complete Resource reports,
output WAV bytes/hashes, cache counters, and cache bytes by trial.
`--stats-probe` adds one 640-second `render --stats --json` process to measure
the current post-render WAV-statistics path separately.

Reproduce with:

```sh
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c python3 benchmarks/ai8c/run_longform.py \
  --binary target/release/functone --output /tmp/ai8c-results.json --runs 3 --stats-probe
```

Use at least three runs for representative results when host capacity allows;
the 640-second fixture writes about 184 MB of PCM24 stereo audio per output.
The harness records initial available host memory and filesystem capacity.
Check both before running. It never disables Resource limits. Resource plan
values, PCM payload arithmetic, file sizes, and child Peak RSS are distinct
quantities. `wait4` reports a process high-water mark; it does not identify
individual allocations, live-buffer size, or allocator-retained pages.

Only the report JSON is retained. Generated Project, WAV, cache and temporary
child data live under a temporary directory. The benchmark runs cases
sequentially; it is not a parallel-load or worst-case host-memory test.
