# AI5b.1 — Phase Profiling & Reuse Survey

## Scope and outcome

AI5b.1 adds an opt-in, Native-only profiling build and measures the existing
AI5a render workloads plus three large-project before/after edits. It makes no
production optimization, Cache implementation, Render Key change, DSP change,
or analysis algorithm change. AI4 remains complete for its existing Early CLI
scope; independent-AI evaluation, listening evaluation, and formal EBU
conformance are still unfinished. AI5b.1 is complete; AI5b.2 onward remain
pending and their order may change with the evidence below.

The data is descriptive of the recorded host and fixtures. Inclusive Phase
measurements may overlap and must not be summed. Wall-time medians are from
separate child processes after one warm-up; no outlier was removed.

## Start state and environment

- Requested baseline / initial HEAD: `4734d1a08cb0f76374794505392531017bbacc8d`.
- Branch `main`; local `origin/main` matched HEAD; working tree clean.
- No external Git state lookup was performed.
- No pre-existing user changes were present or changed.
- OS/kernel/architecture: Linux 6.18.67, x86_64, glibc 2.44.
- CPU: AMD Ryzen 9 5900X; 24 logical/affinity CPUs.
- Host RAM: 65,724,328 KiB total; cgroup CPU/memory limits not readable.
- Toolchain: rustc/cargo 1.85.1; Python 3.13.18.
- Build profile: Native Release; one measured child at a time.
- Timing/RSS: AI5a Python `fork` + `wait4`; child wall, user/system CPU,
  per-child `ru_maxrss` in KiB. Harness RSS is excluded.
- OS page cache remained at normal state; it was not flushed. Fresh CLI
  processes do not constitute cold-I/O tests.

Plain benchmark binary SHA-256:
`3b7789b0a389033d9fa4319b16091b3e61ffe0d03d1db5279ab7a5ed4bf5ff16`.

Render-profiling benchmark binary SHA-256:
`22ec5f8c222642f1621481aba3dec16ba2826c566c8e48ef6f871641c27599b6`.
The later analysis-phase profile binary SHA-256 is
`dea1334edf69145e44d61cc7034c69d3e962e2262b559391763dadcce54661eb`.

Both binaries used the same source revision and release settings; the profiler
binary enables only `render-profiling`. Build time is outside measurements.
AI5a's saved baseline was not overwritten.

## Harness and repeatability

[`benchmarks/ai5b1/README.md`](../benchmarks/ai5b1/README.md) documents Nix
builds and exact rerun commands. The AI5a harness has a backward-compatible
`--profile` switch. It writes a unique JSON sidecar for each child and retains
the normal Render Report separately. Profiling results use a bounded set of
static phase names, saturating counters, and aggregate timers; no per-sample
records are allocated. Instrumented scopes are inclusive. Some per-Note
scopes aggregate using a Mutex at scope completion, so instrumentation cost is
not zero. The plain-vs-profiled comparison below bounds its observed effect.

Raw per-child result sets:

- [`current_unprofiled.json`](../benchmarks/ai5b1/current_unprofiled.json)
- [`current_profiled.json`](../benchmarks/ai5b1/current_profiled.json)
- [`edit_workflows_verified.json`](../benchmarks/ai5b1/edit_workflows_verified.json)
- [`analysis_profiled.json`](../benchmarks/ai5b1/analysis_profiled.json)

W02–W08 use one warm-up and five measured runs. B08–B10 use one warm-up and
three measured runs per source variant. All edits, WAVs, sidecars, and output
directories were temporary. Input fixtures were read-only.

## End-to-end results

Wall seconds are median [min, max]. RSS is the median per-child high-water
resident set; it is neither allocation volume nor a sum of live audio buffers.
CPU values are median user/system seconds. The same exact WAV hashes were
produced by plain and profiled binaries.

| Workload | Wall s [min, max] | User / system CPU s | Peak RSS MiB [min, max] | Output |
|---|---:|---:|---:|---|
| W02 Jazz 32 bars Full, large, plain | 10.682 [10.668, 10.711] | 10.189 / 0.432 | 240.0 [239.8, 240.8] | 18,432,044 bytes |
| W02 Jazz 32 bars Full, large, profiled | 10.761 [10.743, 10.837] | 10.204 / 0.426 | 240.3 [240.2, 241.3] | same hash/size |
| W03 Afterglow Full, plain | 3.712 [3.708, 3.735] | 3.551 / 0.143 | 124.9 [124.4, 125.4] | 9,372,248 bytes |
| W03 Afterglow Full, profiled | 3.781 [3.742, 3.830] | 3.575 / 0.171 | 125.0 [124.4, 125.5] | same hash/size |
| W04 Frequency of Blue Full, plain | 1.278 [1.274, 1.298] | 1.153 / 0.117 | 123.1 [122.7, 123.3] | 9,216,044 bytes |
| W04 Frequency of Blue Full, profiled | 1.286 [1.276, 1.313] | 1.161 / 0.121 | 123.4 [123.0, 123.6] | same hash/size |
| W05 FBlue Exact 8–12 s, plain | 1.255 [1.254, 1.278] | 1.137 / 0.114 | 122.8 [122.7, 123.0] | 1,152,044 bytes |
| W05 FBlue Exact 8–12 s, profiled | 1.265 [1.262, 1.266] | 1.144 / 0.110 | 123.3 [123.0, 123.6] | same hash/size |
| W06 FBlue Preview 8–12 s, plain | 0.177 [0.177, 0.182] | 0.159 / 0.019 | 20.5 [20.3, 20.7] | 1,152,044 bytes |
| W06 FBlue Preview 8–12 s, profiled | 0.178 [0.176, 0.180] | 0.162 / 0.015 | 20.5 [20.3, 20.9] | same hash/size |
| W07 five independent stem processes, plain | 5.655 [5.640, 5.672] | 5.119 / 0.497 | sequential child max 123.2 | five 9,216,044-byte WAVs |
| W07 five independent stem processes, profiled | 5.698 [5.682, 5.721] | 5.145 / 0.516 | sequential child max about 123.2 | same five hashes |
| W08 five stems in one process, plain | 1.762 [1.745, 1.771] | 1.604 / 0.149 | 123.2 [123.0, 123.8] | 46,087,579 bytes incl. manifest |
| W08 five stems in one process, profiled | 1.768 [1.744, 1.793] | 1.601 / 0.157 | 123.0 [122.9, 123.4] | same manifest/artifact hashes |

The five W07 processes were sequential. Their RSS values must not be summed
as if simultaneous. Stem-level median wall times are in the raw JSON. W08
reported one graph lowering, seven cache hits, and five cache misses/renders.
That multi-output benefit is shared preparation and process-local Runtime
Cache use, not an incremental/persistent cache result.

## Phase timing and instrumentation overhead

Observed profiled samples below are representative individual trials; the
raw file includes every run. Timings are inclusive and nested. “Other/residual”
includes work not instrumented, process/CLI setup, JSON/report work, file
statistics, synchronization, and phase boundaries.

| Phase (profiled) | Jazz 32-bar | Frequency of Blue | FBlue 5-root |
|---|---:|---:|---:|
| Render pipeline inclusive | 10.654 s | 1.259 s | not separately wrapped for stems CLI |
| Voice graph lower + render inclusive | 9.910 s / 832 notes | 0.871 s / 456 notes | 0.855 s / 456 notes (shared once) |
| GM voice synthesis | 8.626 s / 576 calls, 17,971,200 channel-frames | 0.440 s / 328 calls, 5,641,600 channel-frames | 0.431 s / 328 calls |
| GM drum synthesis | 1.154 s / 256 calls, 5,529,600 channel-frames | 0.188 s / 128 calls, 768,000 channel-frames | 0.186 s / 128 calls |
| Voice Graph Runtime evaluation | 0.086 s / 832 calls | 0.238 s / 456 calls | 0.234 s / 456 calls |
| Sequence expansion | 0.00032 s / 6 | 0.00027 s / 3 | 0.00030 s / 3 |
| Sequence voice mix | 0.115 s / 6 calls | 0.075 s / 3 calls | 0.074 s / 3 calls |
| Composition graph lowering | <0.0001 s / once | <0.0001 s / once | <0.0001 s / once |
| Composition Runtime graph | 0.557 s | 0.280 s | 0.353 s / five roots |
| PCM encode | 0.047 s | 0.023 s | 0.082 s / five WAVs |
| WAV write/sync | 0.009 s | 0.004 s | 0.020 s / six artifacts |

### W11 analysis phase profile

The additional W11 matrix profiles the same 32-second stereo FBlue PCM24
input with separate Time-domain, spectral/features, loudness/True Peak, and
combined requests. The final binary used for this matrix is the later
`analysis_profiled.json` build. Median wall/RSS values:

| Analysis request | Wall s [min, max] | Peak RSS MiB [min, max] |
|---|---:|---:|
| Time-domain only | 0.077 [0.076, 0.078] | 24.4 [24.2, 24.6] |
| Spectral/features | 0.118 [0.116, 0.119] | 25.0 [24.7, 25.1] |
| Loudness + True Peak | 0.200 [0.200, 0.204] | 26.7 [26.4, 27.0] |
| Combined | 0.242 [0.241, 0.270] | 27.0 [27.0, 27.3] |

One representative combined process attributes 7.9 ms to WAV input read,
14.7 ms to decode, 43.2 ms to Time-domain analysis, 40.2 ms to spectral
analysis, 124.1 ms to the combined Loudness/True Peak Core call, 4.5 ms to
WAV SHA-256, and 0.13 ms to JSON report construction. Header inspection was
about 4 μs. The remaining wall time includes CLI setup, preflight for
analysis-specific limits, JSON output and process overhead. Loudness and True
Peak are not separated from each other inside their shared Core call.

Compared with AI5a's same-host report, profiled W11 medians were about 0.077 s
Time-domain, 0.118 s spectral/features, 0.200 s loudness/True Peak and 0.242 s
combined, versus 0.074/0.113/0.197/0.237 s. These are close but not a strict
same-binary overhead experiment; analysis feature instrumentation and source
build identity differ. Raw trial-level values are retained in
`analysis_profiled.json`.

The W08 first-trial source preparation, expansion, voice generation, Sequence
mix, lowering, and multi-root evaluation are performed in one command. Runtime
Cache reported 12 lookups, 7 hits, 5 misses/renders, and one Graph lowering.
Five independent W07 commands repeat Project setup and voice generation; their
timings total about 5.65 s. Timed `cache_lookup` itself rounds below 1 ms at
12 calls; input hashing, operation work, and cache-miss evaluation are
separate. Cache is in-memory for the render call and not carried to another
CLI process.

For FBlue's single-root render, `input_hash` took 0.0742 s in 861 calls,
approximately 5.8% of the 1.278 s plain median; Runtime operation categories
were Mix 0.101 s/201 calls, Reverb 0.111 s/1 call, source synthesis
0.138 s/200 calls, and Source 0.019 s/459 calls. In the current implementation
input hashes are computed even when no cache is passed, while Render Keys are
created only with a cache. This is a measurable, narrowly bounded candidate
for AI5b.2; output hashes must be regression-tested if this path is changed.

Plain/profiled median differences were +0.86% Jazz, +1.86% Afterglow,
+0.66% FBlue, +0.77% Exact Range, +0.15% Preview, +0.76% for the sequential
five-stem total, and +0.34% W08. These observed differences do not isolate
instrumentation from system variation; the per-Note locking makes the
profiling build unsuitable for microbenchmark comparisons. Profiled RSS
changes were small (generally below 1 MiB), not a reliable allocation effect.
Hash and size equality did establish that instrumentation did not change the
observed audio artifacts. Phase timing of each per-Note scope adds a timer and
aggregation lock when enabled, so very short phases are not suitable for
microbenchmark claims.

## Actual call structure and reuse boundaries

Composition Render currently follows this relevant path:

1. CLI reads Project bytes, then the preflight reader parses/models and a
   separate preflight plan expands composition and prepares Samples.
2. The render call reads/parses/models the Project again; decoded prepared
   Samples are passed through to avoid preparing those samples twice.
3. Sequence renderer definitions expand Instance trees into occurrence Notes.
   Planning expansion also runs during Preflight for resource accounting.
4. Each Note lowers and evaluates a Voice Graph. GM/GM Drum source audio is
   synthesized during Voice lowering; a separate Runtime graph evaluation
   follows. Envelope creates note audio; positioned voices are then mixed to
   a Sequence buffer.
5. Sequence Source buffers are made available while the Composition graph is
   lowered once.
6. Graph output roots are evaluated. The multi-root route shares a single
   `MemoryRenderCache`; single-root `runtime.render` does not use that cache.
7. PCM encoding and artifact write/sync happen per output.

Runtime Cache maps `RenderKey` values to Arc-backed typed output bundles and
tracks entries/hits/misses/renders. It is scoped to the current render call,
has no persistent storage or cross-process lifetime, and has no eviction
policy needed for a short-lived instance. Exact/Pure outputs can be inserted;
Impure results are not inserted. Cache key material includes a version/domain
tag, module and implementation identity, canonical operation parameters,
ordered input hashes, Sample Rate, an environment component for non-Exact
operations, and output Port. User-facing Graph/Node IDs are not the identity.
Input values are hashed by their typed value; this includes Audio content,
Control values, and other signal kinds.

Voice source generation, Sequence expansion/mix, and Source preparation are
outside the Runtime Cache. Note amplitude/pitch/gate/duration, position,
tempo/tuning conversion, Automation/Control dependencies, renderer graph and
source operation behavior can affect reuse. Drum sources also depend on GM
Note Number. A matching temporary signature is only a candidate grouping,
not proof of safe Cache identity.

The 32-bar Jazz Project has 21 Sequence Definitions, six top-level sequence
renderer instances, and 832 expanded Notes. A measurement-only grouping by
voice graph, tuning, tempo map, authored pitch/amplitude/gate/duration found
48 repeated candidate groups and 784 additional repeated occurrences across
the 832 Notes. Per renderer, extra repeated candidates were piano 360/384,
guitar 59/64, bass 112/128, kick 63/64, snare 63/64 and hat 127/128. This
signature does not prove equality of all lowered graph inputs or safe
cross-position reuse. Position may be applied outside source audio for these
per-Note sources, while envelope/control/effect history and source
reproducibility still need exact dependency analysis.

AudioGraph Render Key input hashes are computed even for the uncached
single-root route; RenderKey construction and Cache lookup/insert only occur
when a cache is supplied. Runtime Operation scopes capture miss execution;
the Source and Mix categories are visible in FBlue, while Jazz's composition
graph is a single Mix/Reverb path. Controls participate in typed inputs, but
these fixtures provide no separate Control-operation timing breakdown.

## Voice and buffer survey

AI5b.1 does not install a Global Allocator or claim allocation counts. Frame
units below estimate the logical Q4.28 payload at four bytes per channel-frame;
Rust object, allocator, vector capacity, alignment, metadata, and overlapping
temporary buffers are excluded.

| Buffer / phase | Ownership and approximate payload | Lifetime / caveat |
|---|---|---|
| Per-Note Voice audio | Generated during Voice Graph lowering; Jazz 23,500,800 channel-frames summed, ~94.0 MB raw payload | Stored in positioned-note collection until Sequence Mix completes; simultaneous logical payload can be large |
| Envelope output | New Audio Buffer per enveloped Note; Jazz covers 23,500,800 channel-frames, ~94.0 MB if all copies co-reside | Overlaps source Voice collection until replaced/dropped; phase time is <0.1 ms total in fixture |
| Sequence Mix | One mono renderer buffer per renderer; Jazz mix work 18,432,000 channel-frames total (~73.7 MB of summed renderer payload) | Sequence outputs are retained as Arc-backed Source Buffers for graph lowering/evaluation |
| Composition Runtime Cache | Arc-backed `PositionedAudio` typed outputs | Shared roots may retain cache bundles; Cache lifetime is local to composition evaluation |
| Final Node/Graph output | FBlue stereo 1,536,000 frames = 3,072,000 channel-frames, ~12.3 MB Q4.28 per output | Multi-root cache/selected roots may share Arc data |
| PCM conversion | Encoder uses intermediate integer bytes/frames | FBlue five WAV payloads are ~46.1 MB total; sequential per-artifact encoding, no need to hold all file bytes together |
| Exact Range | Full render is encoded, then WAVE is read/decoded, cropped, and re-encoded | Dedicated timer exists; memory can include full WAV/decode/crop buffers concurrently |

An Arc clone does not duplicate its sample payload. An ownership conversion can
clone audio if another strong owner prevents unwrapping. These payload
estimates cannot be added and called an observed simultaneous heap size. Peak
RSS is separately measured: Jazz ~240 MiB; FBlue ~123 MiB; Preview ~20 MiB.
The large Jazz RSS is consistent with many note buffers and renderer/runtime
state but is not proof of a single buffer's allocation.

## Large-project edits (B08–B10)

All variants use temporary Project copies. Each variant has one warm-up and
three samples. Edits intentionally trigger ordinary full recomputation; no
calculation was skipped.

| Case | Change | Median before / after | Output behavior |
|---|---|---:|---|
| B08 Jazz | Add a Gain 0.9 after the existing room Node; Graph Output alone rewired | 10.835 / 10.829 s | Before hash remains established Jazz hash; after hash `0ccc20826b410865a3980b82f3492664323960edd4296130f7d7cb79cac5c979` |
| B09 Jazz | First authored Note in `piano_a`: amplitude ×0.9 | 10.860 / 10.816 s | Before hash remains established Jazz hash; after hash `91c696799e5e7787d795bd20a18261d67f07ea0d46d7a46ed6d49823137acff9` |
| B10 FBlue | Reduce active stereo Mix Matrix coefficients for drums input by 10% | 1.620 / 1.633 s | piano/bass/drums unchanged; balance and room changed |

The first B10 probe targeted a zero-valued matrix coefficient and correctly
left output hashes unchanged. After inspecting the matrix, the verified run
scaled its active drum coefficients (row 0/column 5 and row 1/column 4).
Piano, bass, and drums retained their established hashes. Balance changed from
`a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` to
`6aa18614d4f750ab22194bc8ba7c5a2ace83de325c90caa16c4477b8ea159a2b`; room
changed from the Final Output hash
`e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` to
`e120fd993e573b893e02f390d08ce28cb3d1295d2fd09137f6873d84dcca6ff5`. The
before/after Manifest hashes were respectively
`717f0474c42f0b474265e986b569a9ff8a2a04736cbbcae89b703002b006795d` and
`02fe39a77e4e81f88abe56c3a058f34a0e6dc5172edc38e10107208ab27a5033`.

For B08 and B09, the profiled phase counts remain 832 Note Voice graph
lowerings (or 456 for FBlue), the same voice source calls, and one composition
graph lowering per render. The changed Note does not reduce the other 831
Voice evaluations; there is no incremental Runtime Cache across commands.

## Main findings and AI5b.2 proposal

1. **Voice synthesis is the dominant Jazz cost.** GM source generation accounts
   for about 9.74 s / 10.59 s render-pipeline inclusive time. Source generator
   reuse is potentially high value, but also carries high identity, duration,
   memory-retention and invalidation risk. First add a narrow proof-oriented
   experiment for repeated Pure source invocations only after documenting
   the actual source generator's complete inputs and determinism.
2. **Single-root Audio input hashing is a low-risk measured candidate.** FBlue
   spends ~74 ms across 861 input hash calls even though this route does not
   provide a Runtime Cache; an A/B implementation could skip those hashes only
   when no Cache is present. Upper bound is 74 ms (~5.8% of W04 median) before
   any integration overhead, not a forecast. AI5b.2 should first confirm
   single-root API callers do not consume these hashes for another contract
   and retain identical output hashes.
3. **Multi-root Runtime Cache and graph lowering already work.** W08 gains
   roughly 3.2× end-to-end over five sequential W07 processes. Avoid duplicating
   an already-effective reuse mechanism; investigate composition-level source
   generation reuse separately.
4. **Sequence expansion and composition lowering are negligible in these
   fixtures.** Optimizing those first has no evidence-backed payoff. Sequence
   and Voice buffer lifetime/peak RSS merits a bounded memory study before
   caching more long-lived audio.
5. **Exact Range is not an incremental render.** It costs ~1.255 s vs full
   ~1.278 s and uses similar RSS because the current path Full-renders,
   writes/reads PCM, crops and re-encodes. Full-output-to-range reuse is not a
   free optimization; it needs an artifact and dependency contract.

| Candidate | Measured basis / theoretical upper bound | Risks and recommendation |
|---|---|---|
| A Voice generation in-process reuse | Jazz GM synthesis ~9.74 s; FBlue ~0.62 s | Potentially largest. Exact argument identity, frame length, purity/seed, graph controls, memory lifetime and Envelope separation unresolved. High complexity; second-stage investigation after safe hash skip. |
| B Sequence / Source Buffer reuse | sequence expansion ~0.3 ms, Sequence mix ~73.7 ms Jazz / 73.8 ms FBlue; Source prep effectively zero in these fixtures | Limited measured target. Instance transforms/tempo/tuning, offset, automation, control/effect history; extra persistent buffers. Low-medium priority. |
| C Runtime Node Output reuse | W08 already gets 7 hits / 5 misses and one lower | Already effective within one command. Extend only with measured duplicated roots, not blanket refactor. |
| D Persistent Node Output cache | Independent five stem render 5.63 s vs shared 1.74 s | Existing CLI already batches Node taps; persistent key must include full dependencies, assets, tool/operation versions, output shape, environment. Cache validation/disk I/O unmeasured. Do not prioritize before identity. |
| E Persistent Sequence/Source cache | Jazz voice synth dominates but repeated Note candidates exist | Key and invalidation harder than arbitrary root taps; large PCM payloads, startup/restore I/O. High priority only if reuse proof and memory/disk model support it. |
| F Full to Exact Range | Exact 1.255 s vs Full 1.278 s; theoretical saving limited to duplicate full render only if an already-valid full artifact exists | Full render currently required and crop incurs WAV read/re-encode. Requires cache hit plus correct transform semantics; medium-later. |
| G Duplicate Render Key/hash | FBlue `input_hash` 74 ms, 5.8% end-to-end | Skip uncached hash work is a small and direct win candidate. Render Key cost ~10 μs/12 multi-root calls and not material. First AI5b.2 proposal. |
| H Buffer clone/retention | Logical payload and RSS show substantial Note buffers; no allocator trace | Need lifetime and live-set proof; avoiding copy may preserve ownership unexpectedly. Investigate without Global Allocator; medium priority pending evidence. |

Theoretical bounds above assume the measured interval could be omitted fully,
with zero lookup/hash/disk/restore cost. They are not predicted speedups.
Persistent storage format, Cache identity, invalidation, storage backend,
eviction, CLI and concurrency policy remain undecided.

## Regression and verification

Expected WAV SHA-256 values were checked for plain and profiling builds and
all matching artifacts retained the same bytes:

| Artifact | Expected SHA-256 | Result |
|---|---|---|
| Jazz 32-bar | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | Match |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | Match |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |
| FBlue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | Match |

The five AI4c.2 stem hashes were retained and verified in W07/W08 plain and
profiled raw results. The verified B10 re-run also checks all five stems:

| Stem | Expected SHA-256 | Plain/profiled baseline |
|---|---|---|
| piano | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | Match |
| bass | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | Match |
| drums | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | Match |
| balance | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | Match |
| room | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |

Checks run for the profiling changes:

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed.
- strict workspace Clippy (`--workspace --all-targets --locked -- -D warnings`)
  — passed.
- Workspace tests and strict Clippy with and without `render-profiling` — passed.
- Native Release plain and profiling builds — passed; digests above.
- Benchmark harness and edit workflow — passed, including verified B08–B10.
- `wasm32-unknown-unknown` and `wasm32-wasip1` checks — passed, both default
  portable workspace set and profiling-feature DSP check.
- WASM Release build and WASI Release smoke build — passed. `wasmtime run
  target/wasm32-wasip1/release/wasm-smoke.wasm` exited 0 and emitted no output.
- `nix build .#functone --no-link` — passed after staging the selected source
  files; the first attempt omitted the untracked new profiling module from
  Nix's Git source snapshot and failed at compile time. No source change was
  needed to fix that packaging input issue.
- `nix flake check` — command passed, but Nix reported `running 0 flake
  checks`; package/check derivations evaluated to the same derivation and were
  not run as checks. The package build above is separately verified.
- `git diff --check` and `git diff --cached --check` — passed before final
  staging review; rerun after documentation updates.

## Roadmap and remaining work

| Stage | Status |
|---|---|
| AI5a Performance Baseline & Profiling | Complete |
| AI5b.1 Phase Profiling & Reuse Survey | Complete |
| AI5b.2 Measured In-process Optimization | Pending; proposed first target: skip unused input-hash calculation on uncached single-root rendering |
| AI5c Cache Identity & Invalidation | Pending |
| AI5d Persistent Render Cache | Pending |
| AI5e Selective Incremental Rendering | Pending |
| AI5f Iterative Workflow Verification | Pending |

H.3g.8b.2 Step 3 remains Not started; F-H3G8A-01 remains Open; H.3g, H.3,
and M5.1 remain incomplete/deferred. AI5b.1 does not settle persistent
identity/invalidation or claim allocation verification.
