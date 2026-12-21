# AI8a persistent Sequence cache measurement

Build the ordinary Release binary and run the Linux `wait4` harness from the
repository root:

```sh
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c python3 benchmarks/ai8a/run_cache_benchmark.py \
  --binary target/release/functone \
  --output /tmp/ai8a-cache-benchmark.json --runs 3
```

The harness derives a 192-second Jazz S3 Project from the checked-in
`examples/early_cli/jazz_demo_32bars_project.json` through the AI5c fixture
generator. It performs one warm-up for uncached, cold, and warm conditions,
then three alternating child-process measurements. Each cold trial starts
with an empty temporary cache; each warm trial uses the just-populated cache.
The same `large` Resource Profile and Release binary are used throughout.
Files are temporary except for the JSON output path. It records raw Wall/User/
System CPU, child Peak RSS, cache stats, output SHA-256/size/shape and cache
directory bytes as well as medians and ranges. It does not flush OS page cache.

`cache_benchmark.json` is the retained run used by `docs/AI8A_COMPLETION.md`.
Peak RSS is a process high-water mark and cannot identify an individual
allocation or prove a memory optimization. Cold timing includes cache
serialization and disk writes; warm timing includes cache reads/checksums.
