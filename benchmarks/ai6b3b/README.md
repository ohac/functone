# AI6b.3b Scaling & Memory Benchmark

This is a bounded measurement harness, not an allocator or profiler. It reuses
AI5c's `wait4` child-process method and standard-library-only fixtures. WAVs,
derived Projects, Stem output directories and child logs are created in a
temporary directory and removed after collection. Private T01/T02/T03 projects
are supplied by path and are never copied into this repository or modified.

## Comparison plan and fixed conditions

All measured cases use one Native Release binary, one process per command,
large profile where project-size experiments require it, PCM24 for WAV
outputs, a normal warm OS page cache, one warm-up and three measured runs.
The independent measured children execute sequentially in the order saved in
the result JSON. No CPU governor or memory setting is changed. Resource
rejections are one-shot Preflight observations and are never rendered.

| Comparison | Varied factor | Fixed or matched conditions | Limitation |
|---|---|---|---|
| Gain chain duration | 5, 15, 30, 60, 120, 180, 300 s | Same 48 kHz mono Sine→3 Gain graph, same amplitude and coefficients | Longest output is mono; other project topologies do not scale identically |
| Gain chain depth | 1, 2, 4, 8, 16 Gains at 30 s | Same Sine source, rate, channel count and output frames | Node count intentionally grows with depth |
| Serial vs branches | 3-Gain chain vs shared Source→2 branches→Mix; 5-Gain chain vs shared Source→4 branches→Mix | 30 s, 48 kHz mono output; both pairs have equal top-level Audio Node count, same source and extent | Operation and fan-in structure differ by design; branch Gain coefficients are normalized in Mix |
| Gain vs DSP chain | 3-Gain chain vs Biquad→Compressor→Limiter | 2 s, 48 kHz mono, four nodes including Source, same frames/channels/output encoding | Algorithm/scratch differs along with operation kind; this is not a pure single-allocation test |
| Pad / Sample controls | Pad tail=0 vs direct source; same Sample Asset ID reused vs identical bytes under two Asset IDs | Small 4-bar inputs, same output extent/content where applicable | Tiny control, not intended to yield stable RSS deltas |
| Real Projects | T03 Final vs its five requested Node Taps; T02 Original and Revision Final | Same current binary, project bytes, large profile; one command per child | Multi-root outputs and cache are part of the measured workload; taps are not Solo/Mix stems |
| Long-project reference | AI5c 192 s repetitive Jazz Fixture | Existing deterministic generator, large profile | Different musical content/topology than T03 |
| T03 extension | Repeat the 80-beat arrangement and tempo map 3 or 5 times | Same renderers, rates, notes per repeated section, tempo pattern repeated at 80-beat offsets | T03-style fixture, not a continuation authored by the trial AI; expect existing cumulative limits to reject before render |

The `intermediate_channel_frames × 4` field is recorded only as a derived
logical Q4.28 payload proxy. It is not live allocation size or RSS. Preflight
failure reports are recorded as fail-fast values and not treated as complete
whole-project requirements.

## Run

```sh
nix develop -c python3 benchmarks/ai6b3b/run_benchmarks.py \
  --binary target/release/functone \
  --t03-project /path/to/T03/raindrop_afterimage.json \
  --t03-stems /path/to/T03/stems_request.json \
  --t02-original /path/to/T02/LastLocal/functone.json \
  --t02-revision /path/to/T02/LastLocal-v2/functone.json \
  --output benchmarks/ai6b3b/results.json --runs 3
```

The T03 tempo-map changes are repeated at each 80-beat offset so the fixture
repeats its complete original tempo contour. Requested 180/300-second
approximate extensions are Preflight-only. A fixture that does not pass the
existing large-profile Preflight is not rendered. Every successful workload
retains warm-up and measured child wall time, user/system CPU, Peak RSS,
Resource Usage, output frame/byte counts, WAV/Stem hashes and repeated-hash
consistency. Build/host metadata and fixture Project hashes are included.

## Interpretation

`wait4.ru_maxrss` is a per-child high-water mark in KiB on Linux. It includes
runtime, file I/O, allocator-retained pages and process overhead; it is not an
allocation trace and cannot attribute a delta to a particular Clone or
Buffer. There is no forced page-cache flush. The harness uses only the normal
Release binary; `render-profiling` is a separate optional future series and is
not mixed into these timings. Results are one-host measurements, not portable
performance guarantees.

AI5c's historical raw data is retained unchanged under `benchmarks/ai5c/`.
AI6b.3b results are a separate artifact.
