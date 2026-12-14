# AI5a — Performance Baseline & Profiling

## Scope and outcome

AI5a establishes repeatable native Release timings and process Peak RSS for the
current Early CLI edit → validate → render → analyze loop. It adds a local
benchmark harness and measurements only. No production optimization, cache
format, persistent cache, CLI feature, or DSP change was made. AI4 remains
Complete for its existing bounded Early CLI scope; its known limitations,
unperformed independent-AI and listening trials, and incomplete formal EBU
conformance work remain open.

The measurements are a baseline for prioritizing AI5b onward, not an
optimization claim or a final cache design. AI5 is provisionally divided into:

| Stage | Scope | Status after AI5a |
|---|---|---|
| AI5a | Performance Baseline & Profiling | Complete |
| AI5b | In-process Efficiency | Proposed next; scope informed by these measurements |
| AI5c | Cache Identity & Invalidation | Planned; no policy finalized |
| AI5d | Persistent Render Cache | Planned |
| AI5e | Incremental Rendering & Analysis | Planned |
| AI5f | Iterative Workflow Verification | Planned |

AI5b–AI5f ordering and scope remain adjustable after implementation evidence.
AI6 remains planned. H.3g.8b.2 Step 3 remains Not started, F-H3G8A-01 remains
Open, and H.3g, H.3, and M5.1 remain incomplete/deferred.

## Starting repository state

- Requested baseline and starting HEAD: `6af8beb0fa69407a99910c84beca5490b916671c`.
- Branch: `main`; local `origin/main` matched HEAD.
- Working tree was clean before AI5a.
- No external Git state lookup was performed.
- No user changes were present or modified.

## Harness and reproduction

[`benchmarks/ai5a/run.py`](../benchmarks/ai5a/run.py) uses only Python's
standard library. It builds no project data into the repository: mutable
Projects, edit requests, WAVs, Stem outputs and intermediate reports are kept
in a temporary directory and deleted when a run finishes. It forks a fresh
CLI process for each sample and uses Linux `wait4(2)` to record that child's
wall time, user/system CPU time and `ru_maxrss`; the harness process is not
included. No production Rust source or dependency was changed.

The run was made from the repository root with the existing pinned Nix
toolchain. Reproduce it with:

```sh
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c python3 benchmarks/ai5a/run.py \
  --binary target/release/functone \
  --output benchmarks/ai5a/results.json \
  --runs 5 --warmups 1 --workloads W01-W16
```

[`benchmarks/ai5a/README.md`](../benchmarks/ai5a/README.md) documents partial
selection, counters and units. The raw per-process results, every retained
trial, artifact hashes/sizes, exit statuses and aggregate median/min/max are in
[`benchmarks/ai5a/results.json`](../benchmarks/ai5a/results.json). Results are
sorted/structured JSON; repository and temporary paths are normalized. The
checked-in file is about 607 kB. There were 252
timed child processes in the main matrix, then W15 was replayed with an added
original-source Render phase, for 258 child processes total: 1 warm-up and 5
measured samples per phase. No outlier was discarded. Main workload order was
W01, W02–W06, W12, W07–W11 and W13–W16; the five independent stems used piano,
bass, drums, balance, room order. W15 supplemental samples replace its first
run in the final result file. The benchmark build was outside measured
intervals.

## Environment and measurement limits

| Item | Recorded value |
|---|---|
| Commit used to build/measure | `6af8beb0fa69407a99910c84beca5490b916671c` |
| Binary | Native `target/release/functone`, 6,238,736 bytes |
| Binary SHA-256 | `f447a7da18053b7b7745e1868997208c33d406a0b0bd95fee30ef6a324371f43` |
| Toolchain | rustc 1.85.1, cargo 1.85.1 |
| OS / Kernel / architecture | Linux 6.18.67, x86_64, glibc 2.44 |
| CPU | AMD Ryzen 9 5900X 12-Core Processor; 24 logical/affinity CPUs |
| Host RAM | 62.7 GiB total; 55.3 GiB available when metadata was recorded |
| cgroup CPU / memory | No readable `cpu.max` or `memory.max` value was available |
| Timing / RSS tool | Python monotonic clock + `os.wait4`; per-child Linux `ru_maxrss`, KiB |
| Build profile | Release; one benchmark child at a time |
| I/O cache state | Ordinary OS page cache; not flushed; one warm-up before samples |

A fresh CLI process does not imply cold disk I/O. No page-cache clearing,
governor change, administrator operation, or concurrent build was used. Peak
RSS is the process's high-water resident set, not allocation volume or exact
live AudioBuffer size. cgroup limits were not exposed to the harness. `perf`
and GNU `time` were unavailable; OS sampling profiles and hardware counter
measurements were therefore not collected.

The only configured Resource Profile override was W02's `large`; other
workloads used the CLI's standard/default profile. Existing workload output
hashes were checked against the established fixtures.

## End-to-end results

Times are median `[minimum, maximum]` over 5 measured processes. RSS is median
`[minimum, maximum]` per child. CPU columns are median seconds. WAV output
bytes are median artifact sizes. Process start, parse/read, validation where
applicable, rendering or analysis, encoding, report output and file I/O are
included in each CLI wall time; Build time is excluded.

| Workload / phase | Wall seconds | User CPU | System CPU | Peak RSS MiB | Output bytes / note |
|---|---:|---:|---:|---:|---|
| W01 minimal validate | 0.003 [0.003, 0.003] | 0.001 | 0.001 | 14.0 [14.0, 14.0] | no WAV |
| W01 minimal full render | 0.009 [0.008, 0.009] | 0.005 | 0.003 | 14.3 [14.3, 14.3] | 288,044 |
| W02 32-bar Jazz full render, large | 10.690 [10.668, 10.701] | 10.231 | 0.400 | 240.6 [240.3, 241.2] | 18,432,044 |
| W03 Afterglow full render | 3.736 [3.718, 3.817] | 3.573 | 0.142 | 125.0 [124.6, 125.2] | 9,372,248 |
| W04 Frequency of Blue full render | 1.268 [1.256, 1.306] | 1.163 | 0.103 | 123.0 [122.7, 123.3] | 9,216,044 |
| W05 Frequency of Blue Exact Range 8–12 s | 1.250 [1.244, 1.254] | 1.139 | 0.103 | 123.2 [122.7, 123.2] | 1,152,044 |
| W06 Frequency of Blue Preview 8–12 s | 0.176 [0.172, 0.177] | 0.160 | 0.013 | 20.8 [20.5, 20.9] | 1,152,044 |
| W07 five independent Node Taps, combined sequential | 5.631 [5.624, 5.649] | 5.133 | 0.438 | per-trial child max 123.2 [123.1, 123.4] MiB | 5 × 9,216,044 |
| W08 five-Stem shared render | 1.746 [1.739, 1.756] | 1.596 | 0.140 | 123.4 [123.1, 123.5] | 46,087,579 total incl. Manifest |
| W09 render + WAV Domain analysis | 2.719 [2.698, 2.722] | 2.553 | 0.145 | 123.4 [123.0, 123.6] | 46,251,510 total |
| W09 render + internal Q4.28 time/spectral analysis | 2.080 [2.078, 2.085] | 1.962 | 0.109 | 123.6 [123.5, 123.8] | 46,235,094 total |
| W10 analyze existing five Stem WAVs | 1.182 [1.170, 1.192] | 1.124 | 0.051 | 28.1 [27.8, 28.3] | analysis bundle 167,025 |
| W11 full-WAV time-domain analysis | 0.074 [0.073, 0.074] | 0.058 | 0.015 | 24.4 [24.0, 24.6] | 32 s stereo PCM24 input |
| W11 spectral/features, 4096 / hop 2048 | 0.113 [0.113, 0.114] | 0.094 | 0.017 | 24.8 [24.4, 25.0] | same input |
| W11 loudness + true peak | 0.197 [0.197, 0.198] | 0.179 | 0.017 | 26.7 [26.4, 26.9] | same input |
| W11 combined analysis | 0.237 [0.235, 0.237] | 0.215 | 0.021 | 27.3 [26.9, 27.5] | same input |
| W12 separate-process repeated FBlue render | 1.279 [1.271, 1.301] | 1.156 | 0.114 | 123.2 [122.2, 123.3] | 9,216,044 |

The five independent Stem medians were piano 1.048 s, bass 1.050 s, drums
1.045 s, balance 1.179 s and room 1.307 s (respectively 60.1, 60.1, 60.2,
123.2 and 123.2 MiB median child RSS). Each has its own child RSS; their
sequential peak RSS maximum is 123.2 MiB, not the sum. For W13–W16, the
derived sequential workflow median (sum of the child process wall times in a
trial) was respectively 20.9 ms, 31.7 ms, 158.6 ms and 62.6 ms. W15's three
small-Project renders were each about 46 ms. W16 rendered an existing one-shot
fixture with the original Asset and with one copied PCM sample changed and its
declared hash updated; the original Project and Asset remained untouched.

### Repeat and reuse observations

The five standalone Stems took 5.631 s combined, while the single W08 shared
render took 1.746 s: about 3.23× lower wall time in this measured setup. This
comparison includes repeated process/Project preparation in W07 and a shared
Project/Lowering/Runtime evaluation in W08; it does not isolate one cache
optimization. Their per-process RSS differs: W07's low-memory stems were
about 60 MiB each and balance/room about 123 MiB, while W08's retained graph
buffers peaked at about 123 MiB. The five W08 WAV payloads total 46,080,220
bytes and its Manifest is 7,359 bytes.

W08 and W09 each reported one Graph lowering, 5 Runtime Cache misses/renders,
and 7 Cache hits. The count is stable across the five runs. W07's ordinary
single-root render report does not expose Runtime Cache counters; it must not
be described as zero hits. W12 ran in new CLI processes and had no cross-run
Runtime Cache. Its 1.279 s median matched W04 within measurement spread; the
current cache is process-local, so this is expected and is not evidence of a
persistent-cache miss counter.

## Workloads, edits and hash regression

W13 validated, rendered and analyzed a temporary Graph Gain change from 0.5 to
0.8. W14 used the SHA-preconditioned `scale_note_amplitude` Edit Request on
Note `c4` in Sequence `melody`, then dry-ran, saved a new Project, validated,
rendered and analyzed it. W15 dry-ran and applied `detach_instance` for
`phrase_a`, rendered the detached Project, scaled only detached Note `p1`,
then validated/rendered it. W16 changed one PCM sample byte in a copied
one-shot Asset, updated the copied Project's declared Asset hash, and rendered
before/after. All commands exited successfully. These are fixture timings,
not claims that every source type is incrementally invalidated.

The four canonical WAV baselines were checked in measured and warm-up samples;
the five AI4c.2 Stem hashes were checked as standalone output and in W08/W09
multi-output Manifest records. All 150 recorded expected-hash comparisons
passed: 60 artifact comparisons plus 90 Manifest Stem comparisons, including
warm-ups. No baseline value was changed.

| Artifact | Expected SHA-256 | Result |
|---|---|---|
| Jazz 32-bar full WAV | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | Match |
| Afterglow full WAV | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | Match |
| Frequency of Blue full WAV | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |
| Frequency of Blue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | Match |
| piano Stem | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | Match |
| bass Stem | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | Match |
| drums Stem | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | Match |
| balance Stem | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | Match |
| room Stem | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |

W05's Exact Range WAV has no established canonical hash. It is an exact
full-render crop by the current contract; it was measured for time and size.
W09 `internal` is limited to Time-domain and Spectral analysis because internal
Loudness and True Peak remain explicitly unsupported by AI4c.3. W09 `wav`
includes the same requested spectral/features/loudness/true-peak options as
W10. The two domains are separate measurements; no cross-domain output was
combined.

W15 included an original-source render in a supplemental 1+5 trial run so
detach-only equivalence could be tested directly. In all five trials, the
original, detached-without-musical-edit, and changed-detached WAVs each had
1,152,044 bytes. The original and detach-only SHA-256 matched exactly in all
five trials (`705f4865c1858cba9d0d70d250755508cd9e493f781237b6057ad13598f61261`);
the post-edit WAV differed (`6e59693eac44a18e0419b44a33646461dc09807a87c0415706246a42e64d80f7` in trial 1). This equality is fixture-specific evidence and
does not generalize to histories with stateful effects or every shared graph.

## Runtime Cache, Render Key and current work boundaries

Code inspection of `crates/functone-dsp/src/lib.rs`,
`crates/functone-cli/src/sequence_render.rs`,
`crates/functone-cli/src/project_render.rs` and `crates/functone-cli/src/stems.rs`
found the following current behavior:

- `MemoryRenderCache` is two in-memory ordered maps: Audio
  `RenderKey → Arc<PositionedAudio>` and signal bundle
  `RenderKey → Arc<Vec<SignalValue>>`, plus aggregate hit/miss/render counters.
  It has no eviction policy and is dropped at the end of the render call. It
  cannot reuse entries across CLI processes.
- Runtime cache lookup/insertion is only performed for `Exact` and `Pure`
  values. `Impure` nodes are rendered without caching and counted as a miss
  and render. The multi-root Composition path creates one cache and uses it
  across roots. Single-root Composition rendering uses `render()`; the
  standalone top-level tap path likewise exposes no cache counters.
- `RenderKey::new` hashes a key-schema domain and version, Module ID,
  implementation version, parameter bytes, ordered input hashes, Sample Rate,
  environment string, and output port index. Exact-class operations use an
  empty environment string; other eligible classes receive an environment
  identity. Project Graph/Node IDs are not direct key fields: keys are based
  on operation semantics and input content. Audio hashes cover Sample Rate,
  channel/frame shape and ordered raw sample content; positioned outputs also
  carry start position. Runtime Audio, Control and Analysis signals have
  type-specific hash paths. A Runtime output bundle is cached at node
  granularity and ports are selected from that bundle.
- A downstream node's ordered input hashes propagate upstream value changes
  through a new key. Sample-rate and module/implementation parameters are
  represented. Project Sequence/Voice expansion and its generated source
  buffers are prepared before the Composition graph render and do not use the
  Runtime Cache. Thus Note/Instance, tempo/tuning, renderer defaults and
  source edits still incur Project work and graph reconstruction in a fresh
  process even when the final change is local.
- The key is not a complete Project fingerprint. Graph/Node logical labels,
  Sequence and Instance IDs, render CLI mode, Preview/Exact labels, file path,
  PCM output format, and Analysis settings are not direct RuntimeKey fields.
  Range/Preview effects appear only insofar as they change the actual rendered
  source signal or operation inputs. Exact/Pure/Impure eligibility is a
  runtime policy, not a hash component. Audio and Control have distinct
  canonical input-content paths; type/port wiring determines which ordered
  input hashes reach a consumer.
- External PCM sample content participates after it has been loaded as a
  source signal; the Runtime Cache key does not itself encode an Asset path or
  filesystem state. Early Reader Asset validation, content loading and the
  project-declared hash are separate from a hypothetical persistent entry.
- Full Render, Exact Range and Preview have different operational meanings.
  Exact Range currently full-renders then crops: W04 vs W05 measured 1.268 s
  vs 1.250 s and both peaked near 123 MiB, while output shrank from 9.22 MB to
  1.15 MB. Preview skips non-overlapping Notes/crops Samples and resets
  composition Effect history at the boundary: it measured 0.176 s and 20.8
  MiB but is not an equivalent Exact crop.
- Validation/Preflight and the AI4c.2 resource summaries occur before or
  alongside selected Root evaluation. Cache Hit/Miss does not include Project
  parse, validation, Sequence expansion, WAV encode, file I/O or Analysis.

No final decision is made about persistent key contents, cache format,
invalidation, storage, retention, or whether Node, Sequence, Voice, or Analysis
artifacts should be cached. Before persistent reuse, candidate compatibility
dimensions still need explicit decisions: project/schema and reader behavior,
DSP implementation/runtime identity, target/environment for non-Exact work,
asset bytes and asset resolution, algorithm/version evolution, exact range and
Preview semantics, output encoding/quantization, and Analysis method/settings.
The current process-local RenderKey version does not by itself define a durable
artifact format or migration policy.

At 48 kHz stereo, 32 seconds is 1,536,000 frames. One full-range Q4.28 payload
at four bytes per sample is 12,288,000 bytes (11.72 MiB); five Stem payloads
are approximately 58.6 MiB. This is an estimate from shape, not measured cache
entry allocation. It excludes renderer/source/intermediate buffers, graph and
map overhead, alignment, temporary WAV/analysis data and allocator overhead.
Each corresponding PCM24 WAV is 9,216,044 bytes including its header.

## Profiling findings and limits

There are no per-phase native timers in the normal Release CLI report for
Project Read/JSON Parse, Validation, Preflight, Lowering, Sequence expansion,
Voice generation, Node DSP, Mix, cache lookup, PCM conversion, WAV I/O, SHA-256
or individual Analysis substeps. `perf` was absent and no safe, existing
flamegraph/profile command was available. The following are therefore measured
CLI end-to-end intervals, not attribution to exclusive code phases. A code
inspection can identify that each CLI execution performs these phases, but
cannot state their individual time share from this run. Nested phase times
were not fabricated or added.

Verified or observed:

- W07 repeats process initialization, Project reading/validation, source
  preparation and root evaluation for each stem; W08 collapses these into one
  multi-root CLI call, one lowering, and a shared runtime cache.
- W08/W09 artifacts and every measured output are retained only for the
  workload's temp lifetime. No WAV is reread by the benchmark harness. W10
  intentionally reads/decodes five existing WAVs for `stems analyze`.
- `analyze` phases each read a full 32-second WAV in the current contract.
  Measured separate-process analysis medians were 0.074 s time-domain, 0.113 s
  spectral/features, 0.197 s loudness/true-peak and 0.237 s combined. These
  totals include CLI/WAV read and report; they are not pure algorithm timings.
- The multi-output implementation writes WAVs one at a time and retains the
  root buffers needed for the Manifest, which aligns with the measured
  roughly 123 MiB W08/W09 RSS. This is code inspection plus process RSS, not an
  allocation trace.
- No measured evidence established duplicate SHA-256 work, unnecessary Audio
  clones, early-release opportunities, or repeated FFT on the same in-memory
  signal. Such optimizations require phase/allocation profiling before action.
- W13–W15 validations and semantic edit CLI operations were about 2.5–3.4 ms
  per process on the selected small fixtures. Their repeated process startup
  is visible in the workflow sums; these are not a measure of validation on a
  large Project.

Profiling with internal phase instrumentation, allocation tracing or a
sampling profiler remains unmeasured. The next profiling pass should first
add a bounded, opt-in, non-audio-affecting phase breakdown only if an available
external profiler cannot identify the dominant in-process stage.

## Bottleneck ranking from the evidence

1. **Large-project rendering and retained working set.** Jazz took 10.69 s
   and 240.6 MiB; Afterglow took 3.74 s and 125.0 MiB; FBlue took 1.27 s and
   123.0 MiB. These are the largest observed render costs, but phase ownership
   is unknown.
2. **Independent repeated Node Taps.** Five processes took 5.63 s versus 1.75
   s for the same five-output shared Render, an observed 3.23× total-time
   difference for these exact conditions. W08 had 1 lowering, 7 hits, 5
   misses/renders. This supports reusing a single multi-output process where
   possible; it does not prove persistent caching would help.
3. **Exact Range does not save render work today.** W05 time and RSS were
   essentially full-render values although the artifact was one eighth the
   size. Preview is much faster but has different effect-history semantics.
4. **Analysis is material but smaller than the corresponding render here.**
   FBlue combined analyze took 0.237 s and ~27.3 MiB, while its full render
   took 1.268 s and ~123 MiB. Stem bundle reanalysis took 1.182 s and ~28.1
   MiB; render plus WAV analysis took 2.719 s. These results are for one
   32-second stereo fixture, not a general workload law.

## AI5b+ candidate comparison (proposal, not implementation)

Priority below is tentative and based on the available evidence. Expected
effects are hypotheses, not measured speedups.

| Candidate | Evidence / expected effect | RSS / disk | Size and risk | Tentative order |
|---|---|---|---|---|
| In-process phase profiling and source/voice preparation reuse | Large renders dominate; multi-output sharing already amortizes Project work. Identify and then reduce repeat preparation/lowering in a supported iterative call. | May lower repeated peak work; no persistent disk cost | Medium; must preserve seed, ordering, exact DSP and Preflight behavior | AI5b first, with phase attribution before changing hot path |
| Runtime Cache scope/reuse improvements | Multi-root cache is effective within a call (7 hits/5 misses), but single process-local calls have no cross-run reuse | More retained entries can raise peak RSS | Medium; avoid unbounded retention and unsafe Impure/Pure reuse | After AI5b measurements |
| Node-output persistent cache | W07 vs W08 shows value-based multi-root reuse opportunity, but not persistent benefit. | Each 32s stereo Q4.28 node is ~11.72 MiB; five ~58.6 MiB plus metadata/disk I/O | Large; identity/invalidation and crash-safe storage unresolved | Only after AI5c identity/invalidation decision |
| Sequence/Voice cache | Source buffers are prepared outside Runtime Cache; small edits currently rerun the Project path. Potentially avoid broad Voice expansion/render work. | Could retain many Note buffers; may increase peak RSS substantially | Large; Note/Instance/tempo/tuning/default/effect dependencies and order must be captured | Measure in AI5b before design |
| Analysis cache | W11 combined analysis 0.237 s vs 0.074–0.197 s single feature processes, but combined avoids repeated CLI/WAV setup. | WAV-derived reports small for this fixture; cache adds disk | Medium; exact domain, range and all analysis settings must be keyed | Lower priority for this fixture; revisit broader stem workflows |
| Full-to-Exact Range reuse / range-aware render | Exact Range currently costs full-render time; could lower work for range-only iteration | May lower working set or require checkpoints | Large semantic risk with effects, Sequence context, tails and stateful nodes | High candidate only after range semantics profiling |
| Preview reuse | Preview measured 0.176 s vs 1.268 s but resets effect history, so not interchangeable with Exact Range | Smaller output and ~20.8 MiB process peak here | Medium; constrained approximation/preview contract | Preserve as Preview; do not treat as exact cache entry |
| WAV partial read / streaming analysis | Current analyze reads a whole bounded WAV; W10 processes five WAVs serially at 1.182 s | Could reduce simultaneous decoded data; likely lower RSS | Medium/large; decoder, hash verification and range behavior need design | Based on larger-than-32s datasets, not this timing |

Recommended AI5b scope: first obtain an attributable phase profile for a
large Composition and one multi-output Render, then address the largest
confirmed in-process repeat work (likely Sequence/Voice source preparation or
graph setup) under a benchmarked no-hash-change regression. Do not select a
persistent artifact boundary until AI5c defines its identity and invalidation
requirements. No implementation is part of this AI5a result.

## AI5a verification and remaining work

- Benchmark harness: all W01–W16 completed successfully; every timed child
  exited zero. W15 was rerun after extending it with a source render, then its
  full 1+5 records replaced the initial W15 records.
- The main matrix has 252 child records; W15's supplemental phase brings the
  final file to 258. Each phase has one warm-up and five measured trials; all
  values are retained.
- Artifact checks: 60 expected SHA-256 comparisons and 90 Manifest Stem
  comparisons, all passed.
- Harness/runtime Stats: W08/W09 consistently reported 1 lowering, 7 hits,
  5 misses and 5 renders. Other single-root paths do not all expose equivalent
  counters.
- Internal phase profiling: Not executed; `perf` and GNU `time` were not
  available, so per-phase cost attribution is an explicit remaining item.
- `cargo fmt`, workspace tests, strict Clippy, portable compile/build checks,
  WASI smoke and the separate Nix package build passed. `nix flake check`
  evaluated the Linux package/check derivations but ran 0 runnable flake check
  actions; the package was built separately. `git diff --check` passed before
  staging; staged diff verification is recorded at commit time.
- Production tests/builds: no Rust code changed. The repository checks are
  listed in the task verification record; any environment-blocked check must
  remain Not Run rather than implied passed.

Exact verification commands and outcomes:

| Command | Result |
|---|---|
| `nix develop -c cargo build --release -p functone-cli --locked` | Passed; build excluded from benchmark time |
| `nix develop -c cargo fmt --all -- --check` | Passed |
| `nix develop -c cargo test --workspace --locked` | Passed |
| `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| `nix develop -c cargo check --target wasm32-unknown-unknown -p functone-core -p functone-dsp -p functone-seq -p functone-project -p functone-wasm --locked` | Passed |
| `nix develop -c cargo build --target wasm32-unknown-unknown -p functone-wasm --release --locked` | Passed |
| `nix develop -c cargo check --target wasm32-wasip1 -p functone-core -p functone-dsp -p functone-seq -p functone-project -p functone-wasm --locked` | Passed |
| `nix develop -c cargo build --target wasm32-wasip1 -p functone-wasm --bin wasm-smoke --release --locked` | Passed |
| `nix develop -c wasmtime run target/wasm32-wasip1/release/wasm-smoke.wasm` | Passed, exit 0 |
| `nix build .#functone --no-link` | Passed |
| `nix flake check` | Exit 0; 0 runnable check actions, Linux package/check derivations evaluated; package built separately |
| `git diff --check` | Passed before staging; final staged review performed at commit |

AI5a is Complete as a performance baseline and code-level cache survey, with
the per-phase attribution limitation above. AI5b and later stages are not
started by this report.
