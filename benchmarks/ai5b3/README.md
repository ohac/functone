# AI5b.3 GM Source reuse comparison

The JSON files here are new observations; the AI5a and AI5b.1 raw snapshots
were not modified. Each contains the AI5a harness's per-process raw samples,
median/min/max, CPU time, Peak RSS, output sizes/hashes, and (for profiled
runs) internal timing/counter JSON.

The baseline binary was built at
`e5b81fef674ae44c92c7e2555f9c4bec16bf2b00` from an archive in
`/tmp/functone-ai5b3-before`; its SHA-256 is recorded in each result file. The
after binary was built from that same base commit plus the task's local source
changes; its separate SHA-256 is also recorded. Both were native Release
builds with the same locked dependencies/toolchain. The archive is temporary
and not tracked. Measurements used a normal warm OS page cache, one child at a
time, one warm-up and five trials for W02–W08. The supplemental Afterglow
profile runs use one warm-up and three trials. Profiling runs for Jazz, FBlue
and the multi-output workload use five trials.

```sh
python3 benchmarks/ai5a/run.py \
  --binary /path/to/functone \
  --output benchmarks/ai5b3/repeat.json \
  --runs 5 --warmups 1 --workloads W02-W08

python3 benchmarks/ai5a/run.py \
  --binary /path/to/functone-profiled \
  --output benchmarks/ai5b3/repeat-profiled.json \
  --runs 5 --warmups 1 --profile --workloads W02,W08
```

Profile builds use `--features render-profiling`. Profiling results are
separate from ordinary Release timings. `wait4` measures each CLI child, not
the Python harness. OS page cache was not cleared. Timings and RSS are
environment-specific; RSS is not allocation volume or exact live audio
payload.

See [`../../docs/AI5B3_COMPLETION.md`](../../docs/AI5B3_COMPLETION.md) for the
summary, cache hit analysis, and hash regression table.
