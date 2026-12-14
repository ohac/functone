# AI5a Performance Baseline Harness

`run.py` runs the native CLI from a Release build in independent child
processes and records one warm-up plus the requested measured trials. It uses
Python's standard library and Linux `wait4(2)` accounting; no production crate
or dependency is added. All generated Projects, requests, WAVs, Stem bundles,
and intermediate reports live in a temporary directory and are removed after
the JSON result is written.

Build outside the timed section and run from the repository root:

```sh
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c python3 benchmarks/ai5a/run.py \
  --binary target/release/functone \
  --output benchmarks/ai5a/results.json \
  --runs 5 --warmups 1 --workloads W01-W16
```

To run a subset, pass a comma-separated list or ranges such as
`--workloads W01-W06,W11-W12`. The JSON preserves each invocation's command,
wall/user/system time, child Peak RSS, exit status, stdout/stderr digests,
output artifact hashes and sizes, available Runtime Cache statistics, and
median/min/max summaries. Command paths are normalized to `$REPO` and `$TMP`.
All samples are retained; no outlier is removed.

`wait4` reports each CLI child's resource usage independently. On Linux,
`ru_maxrss` is recorded in KiB. The harness process is not included in that
measurement. Sequential W07 Peak RSS is summarized as the maximum of its five
child processes, never as their sum. The OS page cache is left in its ordinary
state: warm-up and a fresh CLI process do not constitute cold-I/O measurement.

The harness is a native Linux measurement tool, not a WASI/WASM executable.
W01–W16 mean:

| Workload | Measurement |
|---|---|
| W01 | Minimal Project validate and full render |
| W02–W06 | Jazz, Afterglow, Frequency of Blue full, exact range, and Preview renders |
| W07 | Five independent top-level Node Tap renders, sequentially |
| W08 | One shared multi-output Stem render |
| W09 | Stem render plus WAV analysis, and supported internal Q4.28 time/spectral analysis |
| W10 | Analysis of the five rendered Stem WAVs |
| W11 | Full WAV time-domain, spectral, loudness/true-peak, and combined analysis |
| W12 | Separate-process repeated Frequency of Blue full render |
| W13–W15 | Managed Gain edit, Semantic Note edit, and shared Sequence detach/edit workflows |
| W16 | Render before/after changing a copied PCM sample Asset |

The internal-domain W09 measurement excludes Loudness and True Peak because
AI4c.3 explicitly rejects those measurements for arbitrary internal Q4.28
amplitudes. W13–W16 use only temporary copies. The reference WAV hashes are
checked where a corresponding full/preview baseline exists; W05 is a cropped
artifact and has no pre-established reference hash.

The checked-in [`results.json`](results.json) contains the raw observations for
the recorded environment. It is a baseline snapshot, not a portable promise of
identical timings. Compare only runs with recorded binary, target, project,
analysis settings, page-cache policy, and machine conditions.
