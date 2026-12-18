# AI6b.4b Graph Mix comparison

This directory records the isolated Graph Mix borrowed-input experiment.
Baseline is AI6b.4a commit `3fc869a687d4a7cb0a6cdd04706f9c1380f3d8a6`; its
Native Release binary hash is `f628aa3934ef7c2df72fc93b15b5cb15f0202cc012ec1777caaabf8ac10f134b`.
Candidate Release binary hash is `fabf52dc838f83fd8df2680d6e266d0f953e04d308032702c08ed8e5958a1833`.

`raw_results.json` contains the six-workload alternating comparison and full
per-child observations. `t03_six_roots_repeat.json` contains the seven-run
follow-up for the small multi-root RSS difference. `canonical_comparison.json`
compares the four AI5f WAVs and five Frequency of Blue Stems under the same
canonical request on each Binary, including Manifest consistency.

The runner reuses `benchmarks/ai6b4a/compare_lifetimes.py`, with a task label
and comparison description. T03 inputs remain outside this repository; their
Project and Stem Request hashes are recorded in the raw results. Re-render
artifacts are created under a temporary directory.

```sh
nix develop -c python3 benchmarks/ai6b4a/compare_lifetimes.py \
  --baseline /path/to/3fc869a/functone \
  --candidate target/release/functone \
  --t03-project /path/to/T03/raindrop_afterimage.json \
  --t03-stems /path/to/T03/stems_request.json \
  --output /tmp/ai6b4b-results.json --runs 3 \
  --task AI6b.4b --comparison "Graph Mix borrowed payload candidate"
```

Repeat the Cache-heavy multi-root case with `--only T03_six_roots --runs 7`.
See [`AI6B4B_COMPLETION.md`](../../docs/AI6B4B_COMPLETION.md) for measurement
conditions, result tables, interpretation and verification.
