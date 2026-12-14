# AI5b.3 — GM Source Runtime Reuse

## Scope and result

This change adds render-local reuse of immutable GM Melodic and GM Percussion
Source buffers. It does not cache Voice Graphs, Envelopes, Sequence output,
Composition output, WAVs, or analysis. The Runtime Render Key and its Cache
contract are unchanged. The AI5b.3 implementation is complete; AI5c onward
remains pending.

Baseline: `e5b81fef674ae44c92c7e2555f9c4bec16bf2b00`.

## Reuse identity and safety

The GM preset module documents deterministic rendering from the declared
arguments; stochastic layers use explicit deterministic seeds and have no
host or OS entropy dependency. The preset functions consume program (melodic),
frequency (melodic), velocity, frame count, and sample rate. Percussion
consumes note number, velocity, frame count, and sample rate. They do not
receive Note, Sequence, Instance, Renderer, or placement identifiers. The
lowering functions return a mono `PositionedAudio` at frame zero. Existing
Voice Graph validation still checks the note extent, parameters, preset range,
and resource limits before looking up or generating a source.

The private typed `GmSourceKey` has distinct Melodic and Percussion variants.
Melodic keys contain the 1-based program number; percussion keys contain the
GM note number. Both include exact `f64::to_bits()` velocity, output frame
count, and sample rate; Melodic additionally includes exact frequency bits.
No rounding, tolerance, crop, velocity scaling, Project hashing, or reuse
across sample rates is used. Note/Sequence/Instance identity and placement
are omitted because the source functions do not receive them; placement,
Envelope, Pan and later mixing continue for every Note.

The cache is created inside one `render_project_outputs` call. It is shared
while that request prepares all renderer sequences, including multi-output
render preparation, and is dropped when preparation finishes. Validation-only
does not create or populate it. Failed generation is never inserted. A new
render request starts with a new cache.

Cache values are `Arc<PositionedAudio>`. AudioGraph Source evaluation now
clones the `Arc` rather than deep-copying its AudioBuffer. When a Voice has no
Envelope, the sequence mixer borrows the shared buffer and its independent
frame position; it does not turn the cache hit into a deep clone. The borrowed
mix path uses the same ordered i128 accumulation and Q4.28 conversion as the
existing owned path. An Envelope still produces its normal independent output.

## Bounded memory and counters

Limits are 256 entries, 16 MiB of logical Q4.28 payload, and 4 MiB per entry.
Payload is checked with overflow-safe `frames * channels * size_of::<Sample>()`;
only the existing mono/frame-zero GM source shape can be inserted. The limits
bound logical payload and entry count, not total allocator overhead. If an
entry is oversized, arithmetic overflows, or capacity is exhausted, generation
continues normally and the new result is not retained. Existing entries are
kept; there is no eviction. Resource preflight and the lowerer’s frame/preset
checks are unchanged and are not skipped on a hit.

With `render-profiling`, separate Melodic/Percussion counters report requests,
hits, misses, bypasses, generated buffers, insertions, capacity/oversize skips,
generated/reused channel-frames, current entries and peak logical payload.
`gm_voice_audio_generation` and `gm_drum_voice_audio_generation` cover only
actual generation, not a hit. On successful requests,
`requests = hits + misses + bypasses` and `generated = misses + bypasses`.
Counters are reported only by the opt-in profiling output; the normal CLI
report is unchanged.

## Benchmark results

The same-machine Release comparison used the baseline commit built from an
archive in `/tmp` and the modified checkout, with the same Nix toolchain,
binary profile, harness, fixture bytes, normal OS page-cache policy, one
warm-up and five measured trials. The harness ran one CLI child at a time and
measured each child’s `wait4` CPU and Peak RSS. Profiling comparisons used the
opt-in feature and are not substituted for ordinary Release timings.

Environment: AMD Ryzen 9 5900X, Linux x86_64 kernel 6.18.67 with glibc 2.44,
24 logical/affinity CPUs, 64 GiB system memory; no cgroup CPU or memory limit
was reported. Rust/Cargo 1.85.1. The OS page cache was left warm after the
first run; no cache flush or CPU governor change was made. Baseline plain
Release binary SHA-256:
`97ef3cf7dd31db22edce1ac3e60069e77ee58d7efc45512666ad369c0308a893`.
Modified plain Release binary SHA-256:
`831f7fb8cf3c925a6f053b48e03f8bd5dcfd88b6d438cdc6e55c7ab43952f560`.
The modified binary was built at the baseline HEAD plus the task source
changes. Profiling Release binaries were built separately with the feature
enabled: baseline
`06246910877a2a0e5a5865962eb3b6f33498f150f1b47d53f1632810e691301f`, modified
`e6037cae97f404b17f2ce5abad8d612c86bbfdd0088b8190897824f522ec05e6`.

| Workload | Before median (wall; user+system CPU; Peak RSS) | After median (wall; user+system CPU; Peak RSS) | Change |
|---|---:|---:|---:|
| Jazz 32-bar Full | 10.492 s; 10.020+0.418 s; 246,084 KiB | 1.126 s; 0.973+0.150 s; 180,916 KiB | 9.32×; −89.3% wall, −65,168 KiB |
| Afterglow Full | 3.637 s; 3.465+0.152 s; 128,012 KiB | 1.568 s; 1.488+0.070 s; 103,304 KiB | 2.32×; −56.9% wall, −24,708 KiB |
| Frequency of Blue Full | 1.156 s; 1.032+0.115 s; 125,832 KiB | 0.952 s; 0.842+0.103 s; 118,024 KiB | 1.21×; −17.6% wall, −7,808 KiB |
| FBlue Exact 8–12 s | 1.134 s; 1.009+0.115 s; 126,096 KiB | 0.926 s; 0.836+0.089 s; 117,972 KiB | 1.23×; −18.4% wall, −8,124 KiB |
| FBlue Preview 8–12 s | 0.157 s; 0.138+0.017 s; 20,980 KiB | 0.146 s; 0.127+0.017 s; 23,344 KiB | 1.08×; −7.3% wall, +2,364 KiB |
| FBlue five Stem multi-output | 1.695 s; 1.530+0.148 s; 126,244 KiB | 1.473 s; 1.358+0.101 s; 117,920 KiB | 1.15×; −13.1% wall, −8,324 KiB |

The Preview timing difference is small and its Peak RSS increased by about
2.4 MiB; it is not treated as a memory improvement. All compared full,
preview, and Stem WAV hashes matched their established values. Exact Range
has no independent canonical hash; before and after both emitted the same
SHA-256 `d3d8f44651f2aca477a82714d24c3b01c827530fc33f5b96b98386546b852648`.

On Jazz, profiling measured 832 source requests: 576 Melodic and 256
Percussion. The existing preset identity plus exact generation parameters
produced 45 Melodic and 3 Percussion keys. Thus 531 Melodic and 253 Percussion
requests hit (784 total), matching the 48 repeat groups from the earlier
temporary signature without using that signature as the Cache Key. Actual
generation fell from 576 + 256 calls (about 8.634 + 1.164 seconds) to 45 + 3
calls (about 0.494 + 0.013 seconds). The saved generation time is about
9.29 seconds. Cache payload peaked at 5,184,000 bytes; no capacity bypass
occurred. The profile’s remaining dominant work is Runtime Graph processing
(about 0.34 seconds for Mix and Reverb combined), Sequence Mix (about
0.12 seconds), plus CLI, encode and write work.

Afterglow profiled 128 requests per source kind; 82 melodic and 112
percussion requests hit. It generated 46 melodic and 16 percussion sources,
held 62 entries / 10,045,832 logical bytes, and had no bypasses.

Frequency of Blue Full Render and the five-Stem preparation both profiled 328
Melodic plus 128 Percussion requests. Before reuse, source generation took
about 0.440 + 0.189 s; afterward it took about 0.443 + 0.012 s because the
Melodic cache reached capacity before most later repeats. It still reused 1
Melodic and 120 Percussion requests. This is the measured high-cardinality,
lower-Melodic-reuse case; no synthetic “all-unique” score is claimed.

The five-Stem composition had more distinct durations: it requested 328
Melodic and 128 Percussion sources. It hit 1 melodic and 120 percussion
requests, inserted 256 entries (248 Melodic, 8 Percussion), and bypassed 79
additional Melodic requests after the entry cap was reached. It peaked at
15,398,400 logical payload bytes. Capacity bypass preserved the output; the
five canonical Manifest WAV hashes were unchanged. This workload demonstrates
that the simple no-eviction cap is safe but can limit reuse when many distinct
durations arrive before later repeats.

The five independent FBlue Node Tap processes took a median sum of 5.180 s
before and 4.259 s after; the maximum Peak RSS among those sequential
processes was 126,400 KiB before and 118,100 KiB after. These are not summed
or simultaneous memory values. Each process had its own render-local cache,
so there was no cache sharing across the five CLI invocations.

Profiling overhead was modest but visible on short workloads. Jazz ordinary
vs profiled medians were 10.492 vs 10.529 seconds before and 1.126 vs 1.136
seconds after (about 0.4% and 0.9% overhead). FBlue multi-output was 1.695 vs
1.714 seconds before and 1.473 vs 1.489 seconds after (about 1.1%). FBlue Full
was 1.156 vs 1.171 seconds before and 0.952 vs 0.982 seconds after (about
1.3% and 3.1%). The per-run ranges overlap in the larger cases and are
separate or nearly separate on the shorter FBlue case; instrumentation costs
should therefore be treated as approximate 1–3% here, not as a fixed
correction factor. Plain measurements used separately built no-feature
binaries and did not include profiler code or counters.

Raw per-run samples and profiling JSON are in
[`benchmarks/ai5b3/`](../benchmarks/ai5b3/). Re-run with
[`benchmarks/ai5a/run.py`](../benchmarks/ai5a/run.py), for example:

```sh
python3 benchmarks/ai5a/run.py --binary target/release/functone \
  --output benchmarks/ai5b3/repeat.json --runs 5 --warmups 1 \
  --workloads W02-W08
```

## Tests and limitations

Added tests cover exact key distinctions (including adjacent `f64` bit
patterns), Melodic/Percussion separation, Arc pointer sharing, same-render
hit behavior, payload and entry capacity boundaries, over-limit bypass,
overflow, render-local lifetime, failed-generation non-insertion, and exact
equality of borrowed and existing owned Q4.28 mixing. Existing Workspace
tests cover all GM Program/Percussion dispatch, deterministic preset output,
Full/Exact/Preview, Node Output, multi-output, shared Sequence, and WAV hashes.

The cache identity is local to these concrete generator inputs and this source
revision. It is not a persistent identity contract, and does not address
cross-revision preset compatibility. The logical payload cap does not promise
an exact heap cap. There is no eviction; insertion order can affect which
later unique keys fit, but cannot affect output values. AI5b.3 does not extend
reuse to other source families or decide AI5c invalidation/persistence.

## AI5c onward: measured implications, not decisions

- **Persistent GM Sources:** Jazz avoided about 9.29 s of in-process
  generation, leaving about 0.51 s of source generation in this run. Repeated
  CLI processes cannot share the current cache. Persisting unique Jazz source
  payloads would be around 5.18 MB logically, but disk lookup, validation,
  serialization and compatibility costs were not measured. Cross-revision
  generator identity and invalidation remain open.
- **Sequence / Source Buffer persistence:** No independent phase timing for
  reuse-ready Sequence buffers was measured. Sequence Mix was about 0.12 s in
  Jazz after this optimization, but repeated materialization and benefit need
  a controlled study. Placement, tempo, renderer, Effect and control
  dependencies constrain reuse.
- **Node Output persistence:** Runtime Graph Mix/Reverb took about 0.34 s in
  the Jazz profile, and current multi-output Graph Cache statistics remained
  unchanged. Persistent Root output could help repeated CLI runs, but key
  identity, external inputs and downstream-root equivalence are unresolved.
- **Full-to-Exact reuse:** Exact Range remains a full render then crop. On
  FBlue, Full and Exact medians were 0.964 and 0.936 s after this change. The
  current data shows little whole-process difference and does not measure a
  direct full-buffer crop cache.
- **Analysis Cache:** No Analysis Cache was implemented or benchmarked here.
  Analysis timing is outside selected W02–W08 runs, so prioritize only after
  measuring an analysis-heavy workflow.
- **Other source families:** Only GM keys and calls were measured. Extending
  reuse requires auditing each generator’s actual inputs and dependencies.
- **Buffer lifetime:** RSS fell by 65.5 MiB on Jazz despite 5.18 MB retained
  logical source payload, consistent with avoiding repeated generation and
  deep Source/voice copies. This is not an allocation counter or exact live
  buffer saving.

These measurements support investigating GM Source reuse across runs after
cache identity/versioning is specified, but do not decide AI5c storage,
format, or invalidation policy.

## Verification record

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed.
- `nix develop -c cargo test --workspace --locked --features functone-cli/render-profiling` — passed.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- The same strict Clippy command with `--features functone-cli/render-profiling` — passed.
- New GM cache tests — 5 passed; existing DSP Source Arc and owned/borrowed mix exactness tests passed.
- Native plain and profiling Release builds — passed.
- AI5a harness W02–W08 before/after using separately built plain Release binaries; profiling W02/W04/W08 before/after plus Afterglow profiling before/after — passed; all four canonical WAV and all five Stem hashes matched, and exact-range output hashes matched each other.
- Workspace checks for `wasm32-unknown-unknown` and `wasm32-wasip1`, both default and with `functone-cli/render-profiling` — passed.
- `cargo build --target wasm32-unknown-unknown -p functone-wasm --release --locked` — passed.
- `cargo build --target wasm32-wasip1 -p functone-wasm --bin wasm-smoke --release --locked` and `nix develop -c wasmtime run target/wasm32-wasip1/release/wasm-smoke.wasm` — passed (exit 0).
- `nix build .#functone --no-link` — passed.
- `nix flake check` — exit 0, but Nix reported `running 0 flake checks`; package/check derivations were evaluated, not executed by this command.
- `git diff --check` and `git diff --cached --check` — passed after final documentation review and staging.

## Roadmap

| Stage | Status |
|---|---|
| AI5a Performance Baseline | Complete |
| AI5b.1 Phase Profiling & Reuse Survey | Complete |
| AI5b.2 Uncached Input Hash Elimination | Complete |
| AI5b.3 GM Source Runtime Reuse | Complete |
| AI5c Cache Identity & Invalidation | Pending |
| AI5d Persistent Render Cache | Pending |
| AI5e Selective Incremental Rendering | Pending |
| AI5f Iterative Workflow Verification | Pending |

AI5b.1–AI5b.3 complete the current AI5b slice. AI5 overall remains in
progress. H.3g.8b.2 Step 3 remains Not started; F-H3G8A-01 remains Open; H.3g,
H.3 and M5.1 remain incomplete/deferred.
