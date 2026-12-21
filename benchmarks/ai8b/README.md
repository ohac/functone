# AI8b incremental render benchmark

This benchmark extends the AI8a Linux `wait4` harness at
`benchmarks/ai8a/run_cache_benchmark.py`. It uses the same deterministic
192-second AI5c Jazz S3 Project and ordinary Native Release binary. Output
WAVs, cache directories, and generated edit variants are created in a temporary
directory; the checked-in JSON contains compact raw measurements, child JSON
reports, cache stderr counters, output hashes/sizes, and per-trial summaries.

Reproduce from the repository root:

```sh
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c python3 benchmarks/ai8a/run_cache_benchmark.py \
  --binary target/release/functone \
  --output /tmp/ai8b-cache-benchmark.json --runs 3
```

The harness warms each target path before three measured independent child
processes. It covers uncached, cold, and warm full renders; one changed Note
with a baseline cache; downstream Mix Gain change with a baseline cache; and a
warm three-root Stem render. For changed cases each trial seeds its own cache
outside the measured interval. Check `cache_stats` for exact Hit/Miss/Skip and
read/write/eviction counts instead of inferring reuse from elapsed time.

`cache_benchmark.json` is the recorded run referenced by
`docs/AI8B_COMPLETION.md`. It also contains the complete non-rendering
`large` Resource Preflight report for the generated fixture. Resource plan
counts are not memory bytes or Peak RSS. `child_peak_rss_kib` is Linux
`wait4` process high water mark, not live Audio bytes or allocator traffic.
Wall/CPU values include the public CLI pipeline for that condition. Stem
output bytes are summed and individual hashes/sizes remain available in the
raw rows.
