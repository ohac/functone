# AI6b.3c — Resource Architecture Decision

Status: **Complete** as a design decision. AI6b.3a–AI6b.3c complete AI6b.3;
AI6b.4 remains conditional and not started. No Production behavior, profile
limit, numeric contract, Render Key, or Cache contract changed here.

## Decision summary

1. Keep `standard` as the default and keep the existing `large` profile and
   all fixed input, work, output, Asset, Stem, and Analysis protections
   unchanged. Never auto-escalate a profile.
2. If longer Native authoring is justified, prefer an **additional,
   explicitly selected, finite Native-oriented authoring profile** over
   raising the shared `large` limits. Treat this as a conditional AI6b.4
   candidate: do not name it, set its numbers, or implement it until its
   working-set behavior and host requirements have been measured. If that
   evidence is insufficient, retain the current two profiles.
3. For a memory improvement experiment, test **last-consumer release of
   Runtime DAG node outputs first**. Test **Graph Mix input deep-copy
   reduction separately**, after the first comparison. Neither change is
   approved in this design stage.
4. Do not introduce a simultaneous-live-audio Resource limit until the
   estimator accounts for DSP scratch/state, output and encoding overlap,
   root retention, Arc owners and Cache retention, and is validated against
   representative Peak RSS with safety margin.
5. Defer Freeze/disk intermediates and persistent Cache. AI5d remains
   Deferred; M5.1 Allocation Verification remains incomplete/deferred and is
   not reopened.

## Evidence and interpretation

The starting implementation and contracts are described in
[`AI6B3A_RESOURCE_MEMORY_AUDIT.md`](AI6B3A_RESOURCE_MEMORY_AUDIT.md). The
ordinary Release measurements and raw child samples are in
[`AI6B3B_COMPLETION.md`](AI6B3B_COMPLETION.md) and
[`benchmarks/ai6b3b/results.json`](../benchmarks/ai6b3b/results.json). The
current CLI `limits --json` was also run at both profiles on this baseline.

## Verification scope

Executed in AI6b.3c: `functone limits --profile standard --json`,
`functone limits --profile large --json`, Release binary SHA-256 check, changed
Markdown relative-link validation, `git diff --check`, and staged diff check.
The binary SHA remains
`088142edc8f673cd1698b13a3b59f691f6bf52fbdb05b7b959c58feef53af522`.
Production/build inputs and existing fixtures are unchanged. AI6b.3b's
controlled benchmark results and AI5c long-project records are reused as
cited below; no new render was needed for this design decision. Cargo tests,
Clippy, Native/WASI/WASM/Nix builds and canonical WAV/Stem hashes were not run
again. The previous Native/target and canonical verification is referenced
from [`AI6B2_COMPLETION.md`](AI6B2_COMPLETION.md) and the AI6b.2 task/commit
review; current unchanged binary and Production inputs justify reusing that
evidence, not claiming those checks ran in AI6b.3c. No CI run was initiated or
claimed.

Keep these quantities separate:

| Quantity | Evidence | Interpretation |
|---|---|---|
| Resource plan | Successful `validate --json` fields with `basis` and availability | Logical work/extent admission estimates, not a live Buffer set |
| Fail-fast value | First Resource diagnostic and its `used` / `limit` | Partial accounting at the rejection point; later work may not have been visited |
| Live-set estimate | No complete production estimate yet | Must model all simultaneously reachable Audio and non-Audio buffers; do not infer it from the cumulative plan |
| Child Peak RSS | `wait4.ru_maxrss` over a complete child process | Process high-water mark including runtime, allocator-retained pages, I/O and scratch; cannot identify an Allocation or Clone |
| `intermediate_channel_frames × 4` | Derived logical Q4.28 payload proxy | Cumulative channel-frame proxy, not physical unique bytes, peak-live memory, or RSS |

Examples from the measured evidence:

- T03 Original has 388 expanded Notes, 113,546,560 planned intermediate
  channel-frames of the `large` 128,000,000 limit (88.7%), and 483.8 MiB
  median child Peak RSS. Its four-byte cumulative proxy is 433.1 MiB.
- T02 Original→Revision keeps 1,186 Notes but changes 6→10 Renderers and
  46,080,000→71,588,568 intermediate channel-frames; Peak RSS changes
  320.8→506.8 MiB. The Revision is also longer and adds ending Renderers, so
  this pair does not isolate Renderer count alone.
- At equal planned intermediate frames, the matched serial/2-branch graphs
  used 27.0/38.1 MiB RSS; serial/4-branch used 38.1/60.0 MiB. This is
  consistent with branch/Mix cost and the audited Mix copies, but does not
  prove those copies caused the full RSS delta.
- T03 Final and six-root T03 Node Tap rendering used 483.8/483.5 MiB RSS on
  this host, while the six-root case wrote 101,826,163 bytes including its
  manifest versus 17,953,628 bytes for Final and took 8.444 versus 6.884 s.
  Multi-root output increased time and bytes without a measurable RSS increase
  in this one comparison. Node Taps remain non-additive observations.
- AI5c repetitive Jazz at 192 s rendered at about 505 MiB RSS. AI5c's 320 s
  fixture first failed `intermediate_channel_frames` at 153,600,000; 640 s
  first failed `cumulative_voice_graph_node_frames` at 128,001,600.
- T03-derived repeated arrangements estimate about 187.02 s and 311.69 s
  from the original output extent. The 3-repeat case first failed
  `intermediate_channel_frames` at 128,315,072 / 128,000,000. The 5-repeat
  case first failed `cumulative_voice_graph_node_frames` at 128,086,816 /
  128,000,000. These are fail-fast diagnostic values, not complete demand.
  Neither project was rendered.

The exact limits are in the runtime `limits --json` output and the audited
Resource registry. The key currently configurable values remain:

| Resource | `standard` | `large` |
|---|---:|---:|
| `expanded_notes` | 1,024 | 8,192 |
| `output_frames` | 8,000,000 | 32,000,000 |
| `renderer_output_frames_sum` | 16,000,000 | 128,000,000 |
| `cumulative_voice_graph_node_frames` | 16,000,000 | 128,000,000 |
| `intermediate_channel_frames` | 16,000,000 | 128,000,000 |
| `harmonic_stack_partial_frames` | 32,000,000 | 256,000,000 |
| `maximum_gate_polyphony` | 64 | 128 |

These duration/work limits do not replace fixed protections: Project JSON
input remains 64 MiB; Sample WAV assets remain 64 MiB each/total; Stem count,
selected-root channel-frames and encoded bytes remain 32 / 64,000,000 /
268,435,456; WAV input remains 64 MiB; standalone Analysis remains bounded by
its existing 16,000,000 selected channel-frames and other report/work caps.
`large` already leaves those fixed protections in place. More profile values
are in `functone limits --profile PROFILE --json` and
[`AI6B3A_RESOURCE_MEMORY_AUDIT.md`](AI6B3A_RESOURCE_MEMORY_AUDIT.md).

## Long-form profile choices

| Choice | Decision | Reason / guardrails |
|---|---|---|
| Keep current `standard` and `large` only | Adopt as the present contract and fallback | Existing default behavior remains predictable and finite. T03 and repeated long-form Projects may still reject; use the existing Diagnostic. |
| Raise current `large` limits | Reject | It expands admission for every `large` user without establishing a safe host memory envelope. `large` remains finite but does not mean “fits any machine.” The T03 fail-fast values do not justify a global increase. |
| Add an explicit Native-oriented authoring profile | Preferred direction; conditional on AI6b.4 evidence | It can opt in to longer projects while preserving existing profiles. It must be finite, explicit, discoverable in `limits`, and keep independent caps for parser/input, note expansion, graph shape, voice/cumulative work, output, assets, Stems and Analysis. Profile values and minimum host expectations are not chosen yet. |

An added profile must not be an unbounded “unlimited” switch or a limit-bypass
path. Before setting values, AI6b.4 needs complete plans for intended projects,
successful Native renders and measured Peak RSS on representative constrained
hosts, including headroom for concurrent applications and output writing. A
separate live-payload cap is optional only if the estimator below is validated.
The profile should raise only the independently justified duration/work
ceilings; it should not silently raise Asset, Stem, Analysis, parser, graph,
polyphony, or output-byte protection. If Native-only availability would make
CLI discovery or cross-target behavior misleading, keep the shared profiles
until a clear target contract is designed. No exact `~3 minute` or `~5 minute`
duration is promised: music density, channels, Voice Graphs, Effects, tails
and output roots are part of the admission envelope.

### Conditions for practical ~3-minute / ~5-minute authoring targets

Use duration as one axis, with explicit fixture conditions: sample rate and
channel count, expanded Notes and Instance expansion, renderer/Voice Graph
counts, gate polyphony and Release tails, Effect Chain and tail padding,
reachable versus unused graph nodes, requested roots/Stem count, Sample asset
bytes/placements, and output format/size. Benchmark repetitive and varied
arrangements separately. Keep all current input, cumulative work, output,
Asset, Stem and Analysis protections active. Collect successful full plans
and native renders; for rejected fixtures record the first rejection as
fail-fast and separately derive later constraints only from audited formulas
with explicit assumptions. The current 187/312 s rejections do not give a
complete plan or a safe profile number.

## Buffer-lifetime experiments for AI6b.4

### 1. Last-consumer Runtime DAG output release — first experiment

`AudioGraph::render_signal` builds the backward-reachable subgraph, evaluates
it topologically and holds each output bundle in a local `BTreeMap` until the
root returns. There is no consumer count or last-use eviction. On a successful
node evaluation, inputs can be considered dead only after all edges/ports that
consume them have been evaluated. A correct experiment must:

- Count every input edge, including two ports or repeated list entries that
  refer to the same `(node, port)`; duplicate edges are distinct consumers.
- Preserve branch inputs until their final consumer and preserve mix/sidechain
  ordering and the current i128 accumulation order.
- Pin requested root outputs until the caller has emitted/encoded them.
  Multiple Roots can share upstream nodes; root references cannot be reclaimed
  merely because an internal consumer finished.
- Account for `Arc` owners in `MemoryRenderCache`, GM Source reuse, root lists
  and callers. Removing a node from `values` only frees a payload when its
  last `Arc` owner drops. Cache-held pure outputs may keep it alive across
  roots.
- Release only after a consumer succeeds in producing its result. Existing
  error return already drops the local map; an experiment must preserve that
  cleanup and must not leave partial output/cache state visible.
- Cover no-cache one-root, duplicate-input, diamond/fan-out, join, multiple
  roots/Stem, shared Source, and an error during evaluation.

Measure this candidate alone against the same baseline binary and fixtures.
Require byte-identical output hashes and unchanged Preflight/Resource reports,
then compare median/range wall and child Peak RSS. A lower RSS is evidence of
a process-level change, not proof of a specific reclaimed Buffer; if RSS does
not move, use controlled larger fixtures or abandon the optimization rather
than claim it worked.

### 2. Graph Mix input deep-copy reduction — independent experiment

The audited graph path clones borrowed `PositionedAudio` inputs into owned
values before mixing. `AudioBuffer`/`PositionedAudio::clone()` deep-copies
planar payloads. The DSP layer already has borrowed mixing support, but the
caller/ownership contract must be checked. Implement and benchmark this as a
separate candidate after the last-use baseline, not in the same patch. Preserve
duplicate references, channel/range union, ordered i128 accumulation,
saturation and output hashes. Compare runtime and Peak RSS for 2/4 branches,
T03 and a multi-root case. Resource plans must remain the same; Cache and
Render identity must remain unchanged.

### Live-audio budget and other candidates

Do not translate `intermediate_channel_frames × 4` into a new “peak memory”
limit. Any live-set estimator must account for simultaneous:

- Runtime node output Arcs, all requested Roots, GM Source Cache-held Arcs,
  Sample asset/placement buffers, and WAV/Q4.28/PCM output overlap.
- DSP temporary storage: i128 Mix accumulators; Compressor/Limiter f64 peak
  arrays, queues/lookahead; Delay/Reverb lines and state; filter state; and
  analysis/FFT scratch when combined workflows are admitted.
- Stem collection, WAV conversion/encoding and report/manifest construction.

Compare predicted conservative live payload with measured Peak RSS on diverse
small/large projects and constrained Native hosts, then include explicit
non-audio/process headroom. Keep cumulative work and output caps independently
enforced. Until that model is validated, a new simultaneous-audio Resource
limit is Deferred.

In-place effects, generic buffer pools, output-buffer reuse, broad effect
scratch changes and streaming/checkpointing are Deferred: aliasing, state,
numeric ordering and WASM portability risks are not addressed by these
measurements. A zero-tail Pad copy is concrete but the small control was not
large enough to show an RSS benefit; consider it only as a separate targeted
measurement, not a bundled cleanup.

## Freeze / disk intermediates

Freeze-to-memory does not bound memory if all frozen Q4.28 outputs remain
resident. Freeze-to-disk can reduce a long-lived in-process DAG working set,
but it introduces a storage protocol and invalidation problem. Persisting
intermediates would need to identify the entire upstream dependency closure,
including Project edits, external Asset bytes, renderer parameters, Sample
Rate/channel layout, frame extent, DSP and binary compatibility, Exact/Pure/
Impure behavior, and stateful Effect history. A single DAG may have shared
nodes, sidechains, fan-out and multiple Roots; invalidating one input must
invalidate all dependent frozen results without dropping unrelated valid
outputs.

Persisting PCM WAV would cross the internal Q4.28 boundary, quantize/saturate
and add a format/header/domain conversion; it cannot be presumed byte-identical
to an internal `AudioBuffer`. Persisting internal Q4.28 planar data avoids
that conversion but requires a versioned binary format, bounds, corruption
handling and more disk space. Freezing a shared stateful Effect must preserve
one evaluation and its full history, not independently restart the Effect for
each branch or Stem. These are architectural concerns beyond the current
single-DAG evaluation and overlap with deferred Cache identity/invalidation.
Therefore disk Freeze is Deferred, is not part of AI6b.4's default scope, and
does not reopen AI5d Persistent Render Cache.

## AI6b.4 staged implementation and acceptance

1. **Baseline and fixture gate.** Freeze representative existing fixtures and
   exact hashes; add bounded synthetic fan-out/duplicate-edge/root/error
   fixtures. Keep standard/large unchanged. Record complete Resource reports.
2. **Last-use release prototype.** Change only Runtime DAG value lifetime.
   Validate all input-edge and root/cache cases; require byte-identical
   Full/Node/Stem outputs and unchanged Resource decisions. Compare at least
   three Release runs after warm-up using the same binary conditions and
   Child Peak RSS/time method as AI6b.3b.
3. **Mix copy prototype, separately.** After recording step 2, change only
   Mix ownership/borrowing and repeat the hash, Resource, time and RSS matrix.
   Do not combine the two deltas before each has its own result.
4. **Profile calibration.** Use measured post-change memory and explicit
   target-host requirements to decide whether an additional Native-oriented
   profile is safe and useful. If chosen, keep `standard` and `large` byte-for-
   byte unchanged; set finite hard ceilings and retain all independent
   protections. If no defensible host envelope exists, do not add the profile.
5. **Architecture checkpoint.** Compare the two memory candidates and profile
   against no-change. Adopt only evidence-backed candidates. Record rejected
   candidates and rerun native/WASI/WASM, exact-output hashes and Resource
   boundary tests for any Production change.

AI6b.4 is acceptable only if every adopted change preserves exact output
hashes for existing fixtures, Resource acceptance/rejection and diagnostics,
Cache identity/lifetime and error cleanup; demonstrates repeatable benefit on
its target workload without material regression elsewhere; and has Native,
WASI and WASM coverage. A new profile additionally needs explicit selection,
finite discoverable limits, complete refusal diagnostics, documented minimum
host requirements supported by measurements, and tests showing existing
profiles are unchanged. If no candidate meets these conditions, record a
no-change decision rather than raising limits or shipping an unproven memory
estimate.

## Preserved deferred state

- AI5d Persistent Render Cache: **Deferred / not implemented**.
- H.3g.8b.2 Step 3: **Not started**.
- F-H3G8A-01: **Open**.
- H.3g / H.3: **Incomplete**.
- M5.1: **Incomplete / Deferred**; allocation verification was not resumed.
