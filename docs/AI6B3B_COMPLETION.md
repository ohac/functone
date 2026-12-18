# AI6b.3b — Scaling & Memory Benchmark

Status: **Complete** for the selected bounded benchmark matrix. AI6b.3c
Resource Architecture Decision is **Not started**; AI6b.3 remains in progress.
No Production code, Resource limit, Render identity, or numeric contract changed.

## Reproduction and environment

The runner and fixed comparison plan are in
[`benchmarks/ai6b3b/README.md`](../benchmarks/ai6b3b/README.md); raw samples,
Preflight reports, hashes and summaries are in
[`benchmarks/ai6b3b/results.json`](../benchmarks/ai6b3b/results.json). Run:

```sh
nix develop -c python3 benchmarks/ai6b3b/run_benchmarks.py \
  --binary target/release/functone \
  --t03-project /path/to/T03/raindrop_afterimage.json \
  --t03-stems /path/to/T03/stems_request.json \
  --t02-original /path/to/T02/LastLocal/functone.json \
  --t02-revision /path/to/T02/LastLocal-v2/functone.json \
  --output benchmarks/ai6b3b/results.json --runs 3
```

The invocation used the ordinary Native Release binary built at
`55fa44e7e8eb82540cdf8d67632cad96a0e9bb5a`; SHA-256
`088142edc8f673cd1698b13a3b59f691f6bf52fbdb05b7b959c58feef53af522`.
Rust/Cargo 1.85.1, Python 3.13.18, NixOS x86_64 Linux kernel 6.18.67,
AMD Ryzen 9 5900X, 24 allowed CPUs and 65,724,336 KiB host memory were
recorded. `/sys/fs/cgroup/memory.max` and `cpu.max` were not readable by the
runner (recorded as unavailable); no host limit was changed. Temporary
Projects, WAVs, Stem output and logs were deleted by the harness after capture.
The private trial Project files themselves are represented by hashes and
sizes only and were not copied into this repository.

Each successful render used one warm-up followed by three sequential,
independent Functone child processes. `wait4` captured monotonic wall time,
user/system CPU and per-child `ru_maxrss`. PCM24, large profile, one unchanged
binary and ordinary OS page-cache behavior were used. The samples in the JSON
are authoritative; medians below are rounded for readability. This is one
host and one binary, not a cross-platform or allocator benchmark.

### Checks and reused verification

Executed for this benchmark: the complete 27-render-workload harness (one
warm-up and three measured children per render workload), all associated
Preflights including the two expected T03 Resource refusals, repeated WAV and
Stem hashes, six-Root Stem Manifest/file integrity, JSON parsing, generated
fixture/resource-plan assertions, changed-document relative-link checks, and
`git diff --check`. The harness result reports zero unexpected failures.
No Phase Profiler or `render-profiling` feature was used; these are ordinary
Release measurements.

Cargo tests, Clippy, Native/WASI/WASM/Nix builds, and canonical WAV/Stem
regression were not rerun for this documentation/benchmark-only milestone.
Production and embedded Build/Example inputs are unchanged, and the Release
binary SHA-256 exactly matches the AI6b.2 verification binary. The prior
verification is recorded in [`AI6B2_COMPLETION.md`](AI6B2_COMPLETION.md) and
its task/commit review; that record says the five submitted trial renders and
nine AI5f canonical WAV/Stem outputs matched. AI6b.2b records its full
workspace/target verification in the task report/commit review. These results
are reused on identical Production sources and binary; they are not checks
executed again in AI6b.3b. This milestone makes no new cross-target or
canonical-output claim beyond that evidence.

The fixed comparisons vary one principal factor at a time: mono 48 kHz
Sine→Gain duration (5–300 s), Gain count (1–16 at 30 s), then serial chain
versus a shared-source branch/Mix graph at the same duration, output extent,
channel count and top-level node count. A 2 s Gain and a Biquad→Compressor→
Limiter graph each have four top-level nodes, mono output and 96,000 frames.
Tail-zero Audio Pad and identical Sample bytes under one versus two Asset IDs
are small controls. Their exact definitions and remaining operation-level
confounds are in the harness README.

## Controlled chain measurements

| Workload | Planned `intermediate_channel_frames` | Wall median (range), s | CPU median (user+system), s | Child Peak RSS median, MiB | PCM24 bytes | Hashes |
|---|---:|---:|---:|---:|---:|---|
| Gain ×3, 5 s | 960,000 | 0.0146 (0.0139–0.0152) | 0.0147 | 14.7 | 720,044 | 3/3 same |
| Gain ×3, 30 s | 5,760,000 | 0.0722 (0.0700–0.0752) | 0.0712 | 27.4 | 4,320,044 | 3/3 same |
| Gain ×3, 60 s | 11,520,000 | 0.1493 (0.1471–0.1498) | 0.1474 | 49.0 | 8,640,044 | 3/3 same |
| Gain ×3, 120 s | 23,040,000 | 0.2965 (0.2958–0.2984) | 0.2940 | 92.8 | 17,280,044 | 3/3 same |
| Gain ×3, 180 s | 34,560,000 | 0.4797 (0.4706–0.4829) | 0.4795 | 136.9 | 25,920,044 | 3/3 same |
| Gain ×3, 300 s | 57,600,000 | 0.7905 (0.7883–0.7981) | 0.7849 | 224.7 | 43,200,044 | 3/3 same |

At fixed 30 s, increasing Gain count from 1 to 16 raised the plan from
2,880,000 to 24,480,000 channel-frames, median wall from 0.0626 to 0.1534 s,
and median Peak RSS from 16.0 to 98.7 MiB. All repeated WAV hashes matched.
Both cumulative plan and observed process high-water mark scale with graph
extent here. They are different quantities: this does not show that the plan
is a live-set estimate or identify which allocation produced the RSS change.

## Branching, DSP and small controls

| Matched pair (30 s mono except where shown) | Plan, serial / branch or DSP | Wall median, serial / branch or Gain / DSP | Peak RSS median, serial / branch or Gain / DSP |
|---|---:|---:|---:|
| 3-Gain chain vs shared Source→2 Gain branches→Mix; 4 graph nodes | 5,760,000 / 5,760,000 | 0.0731 / 0.0834 s | 27.0 / 38.1 MiB |
| 5-Gain chain vs shared Source→4 Gain branches→Mix; 6 graph nodes | 8,640,000 / 8,640,000 | 0.0862 / 0.1062 s | 38.1 / 60.0 MiB |
| 2 s, 3-Gain vs Biquad→Compressor→Limiter; 4 graph nodes | 384,000 / 384,000 | 0.0075 / 0.0180 s | 14.6 / 14.6 MiB |

The branch pairs have equal output frames, channels, plan total and top-level
node count. Their RSS and wall deltas are consistent with extra branch and
Mix work; code inspection in AI6b.3a found Mix payload copies. The benchmark
does not isolate a particular clone or attribute the entire delta to it.
Compressor/Limiter work took longer on this very short control, while Peak RSS
was indistinguishable at this resolution; this does not rule out duration-
dependent effect memory. The small controls showed identical PCM hashes for
direct Source versus `audio_pad` tail=0, and for one Sample Asset ID versus two
IDs referencing identical bytes. The second Sample ID increased planned
intermediate channel-frames by 9,600, while measured RSS and time were
indistinguishable. These controls are too small to infer a stable memory cost.

## Trial Projects and multiple roots

| Workload | Notes / Renderers | Plan intermediate / large limit | Wall median (range), s | CPU median, s | Peak RSS median, MiB | Output |
|---|---:|---:|---:|---:|---:|---|
| T02 Original | 1,186 / 6 | 46,080,000 / 128,000,000 | 4.124 (4.115–4.140) | 4.102 | 320.8 | 2,880,000 stereo frames; 17,280,044 B |
| T02 Revision | 1,186 / 10 | 71,588,568 / 128,000,000 | 4.394 (4.379–4.408) | 4.372 | 506.8 | 2,982,857 stereo frames; 17,897,186 B |
| T03 Final | 388 / 5 | 113,546,560 / 128,000,000 (88.7%) | 6.884 (6.875–6.936) | 6.855 | 483.8 | 2,992,264 stereo frames; 17,953,628 B |
| T03 six requested roots | same Project plan | same; selected-root accounting also applies | 8.444 (8.397–8.461) | 8.389 | 483.5 | 6 WAVs; 101,826,163 B total including manifest |
| AI5c repetitive Jazz 192 s | 2,496 / 6 | 92,160,000 / 128,000,000 | 2.415 (2.402–2.425) | 2.403 | 504.9 | 9,216,000 stereo frames; 55,296,044 B |

All successful outputs had consistent hashes across three measured children.
T02 has unchanged Note count but the Revision adds four ending Renderers and
is 3.6% longer; planned intermediate work rises 55.4% and RSS rises about
58.0%. This supports Renderer/extent topology as a practical Resource and
memory factor for this pair, but does not isolate Renderer count from added
outputs and duration.

T03's request consists of five submitted taps plus a `master_limiter` tap,
for six roots reaching all 20 top-level graph nodes. The six PCM24 WAVs contain
2,776,264 frames each for epiano, pad, bass and percussion, 2,872,264 for bell,
and 2,992,264 for final master. Manifest SHA, file bytes and every WAV SHA
matched; all files are stereo 48 kHz. The render report's selected-root
`output_frames` usage is 2,776,264 while the final root WAV extends to
2,992,264; do not treat the former as every root's native extent. Multi-root
rendering took 1.56 s more and wrote about 5.67× the final WAV bytes, while
Peak RSS did not materially change. Its evaluation counters were 48 Cache Hits,
36 Misses and 36 Renders. Node Taps are not Solo/Mix contributions and are not
additive reconstruction guarantees.

The fresh 192 s Jazz result (504.9 MiB) is close to AI5c's historical 505.0 MiB
for the same repetitive fixture family, but the recorded build/binary and
measurement run are distinct; use the raw records rather than claiming exact
cross-run equivalence. The T03 cumulative proxy is 433.1 MiB
(`113,546,560 × 4`); observed RSS is 483.8 MiB. T02 Original's proxy is
175.8 MiB with 320.8 MiB RSS; Revision is 273.1 MiB with 506.8 MiB RSS. These
gaps confirm that the four-byte cumulative proxy is not a Peak RSS estimator.

## T03 extension Preflight

The generated variants repeat each original 80-beat part and repeat the
complete 84→78→72 BPM contour at each +80-beat offset. They are measurement
fixtures, not continuations authored by T03. Duration estimates from the
original 2,992,264 output frames are about 187.02 s (3 repetitions) and
311.69 s (5 repetitions); no extension was rendered.

| Variant | First observed Resource rejection | Used / limit | Interpretation |
|---|---|---:|---|
| ~187 s / 3 repetitions | `intermediate_channel_frames` | 128,315,072 / 128,000,000 | Fail-fast Preflight value, 315,072 over; not a complete whole-project plan |
| ~312 s / 5 repetitions | `cumulative_voice_graph_node_frames` | 128,086,816 / 128,000,000 | Fail-fast Preflight value, 86,816 over; later checks may not have run |

Both are correct existing-limit rejections; no bypass or attempted render. The
first rejection differs by fixture and ordering, as in AI5c's 320/640 s Jazz
cases. A 180 s mono Gain control did render successfully, whereas a
T03-derived ~187 s polyphonic effect project did not. Duration alone does not
predict acceptance; topology and cumulative work matter.

## Hypotheses and AI6b.3c handoff

**Supported by this sample:** plan and RSS both rise substantially with
single-factor Gain graph depth/duration; equal plan totals can have different
observed RSS for serial and branched Mix structures; Renderer/output topology
is material in the T02 pair; multiple T03 roots multiply output bytes and
wall time without a measurable Peak RSS increase on this host; current
Preflight limits block the repeated T03 variants before rendering.

**Not established:** exact peak-live Audio payload, how much of RSS comes from
Mix cloning versus graph-output/cache retention or allocator behavior, whether
early last-use release materially reduces peak RSS on real songs, the memory
cost of each long-tail DSP stage, Sample decode/placement savings at scale, or
an appropriate revised limit/Profile. `ru_maxrss` is process-level and
includes runtime, allocator-retained pages, output writing and file-system
effects. No sample identifies an allocation site.

AI6b.3c should decide whether the current cumulative protections need a
separate conservative live-payload budget and whether a narrowly scoped
last-use release experiment is justified. Additional evidence should include
one controlled branch count with more repetitions or a profiler series,
longer Effect-chain duration sweeps, and selected real-project repeats with
per-process RSS variance. The current evidence is sufficient to motivate that
decision, not to choose or implement an optimization. Resource caps, numeric
behavior, output hashes, and all prior AI5 raw records remain unchanged.
