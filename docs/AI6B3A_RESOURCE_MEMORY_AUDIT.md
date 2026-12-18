# AI6b.3a Resource Accounting & Buffer Lifetime Audit

Status: complete as an implementation audit. No production code, DSP,
Resource limits, cache contract, or CLI behavior was changed.

## Scope and evidence

This audit follows the implementation at the AI6b.3a starting revision. The
reproducible small probe is [`../benchmarks/ai6b3a/README.md`](../benchmarks/ai6b3a/README.md)
and `resource_probe.py`; captured standard-profile output is
`../benchmarks/ai6b3a/small_probe_results.json`. It runs checked-in examples
through the current Release CLI and records CLI estimates and output hashes.
The four-byte payload arithmetic is derived from `Sample = i32`; it is not a
heap, allocator, peak-live, or RSS measurement. Large-scale measurement is
reserved for AI6b.3b.

Relevant implementation entry points:

- `crates/functone-cli/src/resource_limits.rs`: `ResourceLimits` profiles.
- `crates/functone-cli/src/sequence_render.rs`: `validate_project_selection_and_samples`,
  `prepare_sample_renderers`, `preflight_composition_graph_dimensions`,
  `render_project_outputs`, `render_voice_graph`, and GM source reuse.
- `crates/functone-cli/src/project_render.rs`: `validate_project_selection`,
  `render_project_outputs`, `render_node_outputs`, and `render_bytes_with_prepared`.
- `crates/functone-dsp/src/lib.rs`: `AudioGraph::render_signal`,
  `render_node_outputs`, `render_audio_node`, `pad_audio`, and `mix_in_range_iter`.
- `crates/functone-core/src/lib.rs`: `AudioBuffer`, `PositionedAudio`, WAV
  decoding and encoding.
- `crates/functone-cli/src/sample_assets.rs`, `stems.rs`, `stems_analysis.rs`,
  `analyze.rs`: asset, Stem, and Analysis bounded paths.

## Terminology

| Quantity | Meaning | What it does not mean |
|---|---|---|
| Input size | Bytes/JSON nodes/assets/WAV bytes accepted by readers | Audio working-set size |
| Cumulative calculation/work | Expanded notes, voice-node frames, partial work, analysis work | Simultaneously live memory |
| Cumulative produced data | Sum of logical output channel-frames charged for graph nodes, placements, and decoded assets | Unique physical allocation bytes; shared or dead outputs can still be charged |
| Peak live audio payload | Maximum Q4.28 payload whose allocations are simultaneously reachable | Currently estimated by `intermediate_channel_frames` (it is not) |
| Final output | Selected output frames and encoded WAV bytes | All intermediate or scratch space |
| Scratch/state | e.g. compressor peaks, FFT arrays, delay lines, filter states | Generally represented by the same channel-frame budget (it is not) |
| Cache retention | Render-local Arc references retained for reuse | Total process memory or only one owner of a buffer |

For a planar `AudioBuffer`, its logical payload is `frames × channels × 4`
bytes. Vec capacity, one Vec header per channel, `PositionedAudio`, Arc/BTreeMap
overhead, temporary clones, f64/i128 workspaces, and allocator/RSS behavior are
additional. Dropping the last owner ends the Rust allocation's live lifetime;
it does not guarantee an immediate RSS decrease.

## Resource registry

Default and large are the CLI `standard` and `large` profiles. “N/A” means a
separate fixed limit or no direct counter, not unlimited. The configurable
profile limits and hard override ceilings are in `resource_limits.rs`. Reader
and operation restrictions are separately checked and are not raised by
selecting `large`.

| Resource (JSON/CLI name) | Definition / default → large | Unit and calculation | Stage / overflow / failure | Protection and memory relation |
|---|---|---|---|---|
| `expanded_notes` | `ResourceLimits`; 1,024 → 8,192 | Expanded occurrence count | Sequence expansion; checked count; `resource_limit_exceeded` | Bounds work/voice requests, not polyphony or bytes |
| `output_frames` | `ResourceLimits`; 8,000,000 → 32,000,000 | Max logical output extent in frames | Sequence/graph preflight and runtime checks; checked frame arithmetic | Guards duration; mono/stereo affects memory but not this number |
| `renderer_output_frames_sum` | `ResourceLimits`; 16,000,000 → 128,000,000 | Sum of renderer extents | Sequence/sample planning; checked addition | Work/output planning; can charge overlapping renderer timelines repeatedly |
| `cumulative_voice_graph_node_frames` | `ResourceLimits`; 16,000,000 → 128,000,000 | For each expanded note, voice frames × number of Voice Graph nodes | Voice preflight; checked multiply/add; fail-fast Resource diagnostic | Cumulative per-note graph work; not a simultaneously-held estimate |
| `intermediate_channel_frames` | `ResourceLimits`; 16,000,000 → 128,000,000 | Graph unique-node output frames × channels, plus decoded Sample asset channel-frames and placement source channel-frames | Composition/sample preflight; checked multiply/add; first excess stops planning | Mixed-purpose cumulative output/placement budget. Four-byte multiplication yields a logical cumulative payload proxy, not live allocation |
| `harmonic_stack_partial_frames` | `ResourceLimits`; 32,000,000 → 256,000,000 | Harmonic partial frames × partial count (implementation's partial-work accounting) | Voice lowering/preflight; checked arithmetic | Bounds CPU/work and associated partial generation, not a direct payload tally |
| `maximum_gate_polyphony` | `ResourceLimits`; 64 → 128 | Maximum simultaneous Gate intervals from start/end events | Expanded sequence planning; event/count checks | Bounds active Gate voices. Release tails can overlap after Gate ends and are not counted as Gate polyphony |
| Graph node / connection counts | `project_render.rs` fixed 256 / 256 | Structural count | Reader/lowering/preflight; count checks; Graph limit diagnostic | Bounds graph topology and runtime maps, not audio frames |
| Project JSON bytes / depth / tokens / JSON nodes | Reader defaults; 64 MiB / 128 / 4 KiB number / 8 MiB string / 1,000,000 values | Input bytes and parser structure | Bounded read/JSON parser; rejected before rendering | Protects input parsing allocation; Project JSON is still held during calls |
| Sequence/Graph definitions; authored notes/items; instance depth | Reader limits: 256 sequences, 257 graphs, 1,024 notes per definition, 1,024 items, depth 32 | Definitions, entries, nesting | Reader / expansion; bounded parser and expansion checks | Prevents pathological project shape; not rendered note total (which can expand through Instances) |
| Mix output channels / coefficients per row | fixed 16 / 256 | Output dimensions and matrix coefficients | Mix lowering and dimension resolution | Bounds output channel multiplicity and matrix work; each output channel increases audio payload |
| Sample asset bytes | `sample_assets.rs`: 64 MiB each and 64 MiB total | File byte lengths | Asset preparation before render; bounded reads and checked aggregate | Bounds input bytes; decoded AudioBuffers additionally retained and charged to intermediate channel-frames |
| Expanded Sample placements | Profile usage entry, maximum follows `expanded_notes` | Placement count | Sequence expansion / sample planning | Bounds placement list and per-occurrence rendering |
| WAV input bytes | `analyze.rs` / `stems_analysis.rs`: 64 MiB | Whole WAV bytes | Read before inspect/decode; bounded read | Range analysis still reads/hashes whole WAV; input byte cap remains |
| WAV analysis channels / frames / window-channel records | `analyze.rs`: 64 / 16,000,000 / 32,768 | Channels; selected frames × channels; records | Header/range/analysis planning; checked arithmetic | Bounds decoded analysis payload and report/window work; Range Decode allocates selected Q4.28 range only |
| FFT size / spectrogram windows / analysis values | DSP analysis: 65,536 / 65,536 / 4,194,304 | FFT frames, windows, scalar values | Analysis validation/allocation | Bounds scratch and report work; does not bound whole WAV bytes by itself |
| Stem request bytes / count / ID bytes | `stems.rs`: 1 MiB / 32 / 64 ASCII bytes | Bytes, entries, ID length | Request parser before render | Bounds request metadata |
| Stem selected-root channel-frames / total WAV bytes | `project_render.rs` / `stems.rs`: 64,000,000 / 268,435,456 | Sum root frames × channels; sum encoded WAV bytes | Multi-output runtime and each emitted Stem; checked arithmetic | Bounds outputs; root buffers are in memory before emission and are not equivalent to output bytes |
| Stem analysis manifest/report/channel-frames/work/bins | `stems_analysis.rs` and `stems.rs`: 4 MiB / 32 MiB / 64,000,000 / 1,000,000,000 / 65,536 | Bytes, selected frames × channels (per requested domain), spectral work, bins | Manifest read and per-Stem analysis/report generation; checked aggregate | Bounds analysis input and outputs; actual FFT/serialization scratch may be additional |
| GM Source reuse entries / logical payload / entry | `sequence_render.rs`: 256 / 16 MiB / 4 MiB | Arc buffer logical channels × frames × 4 bytes | Render-local `GmSourceCache::insert`; oversize/overflow skips insert, render continues | Bounds cache's own accounting only. Other Arc owners can retain the same payload; cache bytes are not additive physical bytes while shared |
| Single-operation implementation caps | e.g. early sine frames 8,000,000; HarmonicStack/Mix/renderer limits above | Operation-specific frames/partials/shapes | Lowering/Preflight before execution | Defense in depth for paths not captured by one global byte bound |

The Resource Usage report labels values estimated/measured; project Preflight
does not measure memory. It is fail-fast. Values populated before a limit trips
are work observed up to the rejection point; null/not-computed fields are not
the total hypothetical demand. Successful project plans distinguish exact
counts from estimated extents. `output_frames` can be an upper-bound estimate
for compositions while renderer extents are separately planned. Inspect the
report's `basis` and availability fields rather than inferring completeness
from a partial status. Project validation/preflight emits
`resource_limit_exceeded` at `preflight`; WAV analysis uses
`analysis_resource_limit_exceeded` for its channel/frame/byte budgets; Stem
JSON reports use `resource_limit_exceeded` for limit failures (the underlying
message can retain a subsystem-specific Resource name). Parser, malformed
input, and DSP allocation/non-finite failures use their respective non-Resource
diagnostics rather than pretending to be a budget overflow.

## `intermediate_channel_frames` accounting

`preflight_composition_graph_dimensions()` traverses the graph definitions in
topological-ready order, records one `(frames, channels)` dimension per unique
node, then checked-adds `frames × channels` for each node output. It does not
multiply a shared node by consumer count, but separately produced nodes each
contribute. In the Sequence composition path this graph total is then combined
with unique decoded Sample asset channel-frames and a placement charge for
every expanded Sample placement. In the primitive graph fallback, the simpler
graph preflight sums each lowered node output once.

Dimension propagation follows these rules:

- Source / Sequence Renderer / Sample Renderer use their planned extent and
  channel count. A Sequence Renderer extent includes the logical sequence
  length and any Note voice ending later (including explicit release).
- Sine / Oscillator / Noise / HarmonicStack use configured frames/channels;
  HarmonicStack partial work is separately charged.
- Gain, Reverse, Biquad, Compressor, Limiter, Delay, Modulated Delay, Reverb,
  FDN Reverb and other extent-preserving DSP inherit their main audio input's
  start/end and channel count. They add another output's channel-frames even
  though input and output have equal extent.
- Audio Pad extends the end by its configured tail; checked frame addition is
  used. Delay/Reverb do not themselves extend output length; the input must be
  padded if the decay tail should be represented.
- Mix takes the union of input start/end ranges and matrix row count as output
  channels. A shared upstream node is charged once, its branch outputs and Mix
  output are charged separately.
- Control values are not Audio channel-frames. Some DSP/control operations
  allocate additional scalar vectors (e.g. compressor detector peaks) not
  counted as audio channel-frames.
- Definitions not selected as the requested output can still be included by
  the composition dimension preflight; a selected output changes the target
  extent check but does not turn the total into a runtime last-use estimate.
  Runtime evaluation, in contrast, visits only nodes reachable from the
  requested root.

Start and end positions determine union extents; silent gaps inside a
`PositionedAudio` are represented by samples in the planar buffer, not sparse
holes. Mono versus stereo changes the charge linearly. A node referenced by
multiple roots is one graph node for preflight, while requested Root outputs
and final Stem output totals are separately bounded.

## Buffer ownership and lifetime

| Buffer | Allocation / owner | Sharing or copy behavior | Consumer and current release point | Resource relation |
|---|---|---|---|---|
| Project/Stem request bytes | bounded CLI file read, local `Vec<u8>` | borrowed by parser/readers; JSON structures own parsed strings/maps | command scope; can overlap runtime objects during command | input bytes cap, not intermediate audio |
| Sample WAV bytes | `sample_assets.rs` bounded read | decoded then byte vector drops after preparation/hash work | normally before graph render; if hash/decode scope extends, short-lived | per/total asset bytes cap |
| Decoded Sample asset | `PreparedSamples.assets: BTreeMap<AssetId, AudioBuffer>` | owned planar `Vec<Vec<i32>>`; unique referenced asset retained across render | `PreparedSamples` lifetime, typically all selected roots | `decoded_channel_frames` |
| Sample placement source | Sampler constructs a `PositionedAudio` per placement | owned payload; placement list holds each until renderer mix completes | placement vector drops after Sample Renderer output formed | placement buffer charge per occurrence |
| GM raw Source | render-local `GmSourceCache` stores `Arc<PositionedAudio>` | `Arc::clone` is pointer/refcount clone; source Key includes generation parameters including actual frames | cache dropped at render function end; note/source Arc may release later | cache logical 16 MiB/256 entry/4 MiB entry; also part of voice graph work plan |
| Per-note Voice graph outputs | `AudioGraph::render_signal` local `BTreeMap<NodeId, Vec<SignalValue>>`; voice lowering holds result | Runtime Audio Signals use Arc, but most DSP operations produce a fresh AudioBuffer; graph values retained until evaluation returns | end of each voice graph evaluation; result passed into note placement | `cumulative_voice_graph_node_frames` counts every note×node extent |
| Envelope output | `control_gain` creates a new planar output for that voice | does not mutate raw source; raw GM Source may remain held by cache | after note positioned and final renderer mix no longer needs it; cache can retain raw source until render ends | release frames increase voice extents/work |
| Positioned voice/note list | per-renderer `Vec<PositionedVoiceAudio>`; owned or Arc-shared | Note placement changes start by move for owned; shared entries clone Arc | all voices held until renderer `mix_in_range_refs` produces mix, then list drops | note/voice work; not a peak-memory estimate |
| Sequence renderer output | `Arc<PositionedAudio>` in `rendered_parts` map | graph Source values alias the Arc | retained through composition lowering/render; map/function scope end | renderer frames and graph Source node channel-frames |
| Runtime Graph node output | each `render_signal` has `BTreeMap<NodeId, Vec<SignalValue>>` | argument `SignalValue::clone` shares Arc; operation outputs usually allocate a new Arc payload; no last-consumer eviction | all reachable outputs held until whole `render_signal` returns; on error map drops at function exit | graph-node cumulative channel-frame estimate |
| Runtime Audio/Control cache | `MemoryRenderCache`: BTreeMaps to Arc audio or Arc output bundles | Arc pointer clones; cache holds exact/pure outputs reused among roots | local cache lifetime, for multi-output usually across all selected roots | no general byte cap; node/profile bounds indirectly constrain it |
| Effect output | `AudioBuffer` built by each extent-preserving operation | usually a full new planar payload; no general in-place mutation | downstream graph retains both upstream and output until evaluation ends | each node output charged cumulatively |
| DSP scratch/state | locals inside DSP call | compressor/limiter `Vec<f64>` peaks and `VecDeque`; biquad scalar states; delay lines/reverb arrays | drops at operation return; output remains | not directly represented as Q4.28 channel-frames |
| Mix output/work | output planar buffer plus block-local `Vec<Vec<i128>>` accumulator in `mix_in_range_iter` | sequence mixing uses borrowed `PositionedAudio` references; graph Mix currently clones each input `PositionedAudio` before owned `mix`, causing deep payload copies | input graph values persist too; local accumulator drops after mix | node output charged; i128 scratch is extra |
| WAV encode bytes | `render_bytes_with_prepared` returns full encoded `Vec<u8>` | separate from Q4.28 output; `encode_wav` iterates/encodes into allocation | file path keeps returned bytes until atomic write completes; Q4.28 output exists during encode | output frame cap; encoded size separately bounded for Stems, ordinary render relies on output/resource limits |
| WAV Analysis bytes/range | full bounded WAV `Vec<u8>`; full-file hash; selected `AudioBuffer` via `decode_wav_range` | input bytes retained while selected Q4.28 buffer and analysis scratch are made | command/report generation scope; bytes and decoded range overlap | 64 MiB WAV bytes, selected channel-frame cap 16m |
| FFT/Analysis scratch/report | DSP-local f64 arrays, windows, spectra; JSON report `String` | temporary allocations may coexist with source/range buffer and report | individual operation/report scope | FFT/window/value/work/report limits; not a byte-exact RSS cap |
| Stem root outputs | `Vec<Arc<PositionedAudio>>` returned from multi-root evaluation | Arc shared via root/cache where keys match; all requested outputs collected before loop emits them | held until output conversion/emission/analysis has processed outputs; analysis report bytes are accumulated for manifest | max 32 stems, selected roots 64m channel-frames, total WAV 256 MiB; may overlap encoded output and analysis |

`AudioBuffer::clone()` and `PositionedAudio::clone()` are deep clones because
they contain `Vec<Vec<Sample>>`. `Arc::clone()` is shallow. This distinction is
important: Runtime `SignalValue` copies are usually Arc copies, while graph
Mix explicitly clones its borrowed input payloads into an owned input Vec
before invoking `mix`. Also `pad_audio(input, 0)` returns `input.clone()`, a
deep clone in this path. These are concrete allocation candidates; their
workload impact and whether an API/ownership change preserves semantics remain
to be measured in AI6b.3b/3c.

### Runtime DAG lifetime

`AudioGraph::render_signal()` identifies the backward-reachable subgraph of a
requested output, topologically schedules it, and stores each computed
node's complete output bundle in `values: BTreeMap<NodeId, Vec<SignalValue>>`.
Consumer counts are not tracked and values are not removed after their last
consumer. Thus a straight chain keeps the Source and every intermediate output
live until the requested root returns, even without Runtime Cache. Only then
are non-returned entries dropped. On an error, stack unwinding drops the local
map. Unreachable graph nodes are not executed by runtime evaluation, though
composition Preflight may account for their definitions.

For multi-output rendering, `render_project_outputs()` evaluates roots in
sequence and uses one `MemoryRenderCache`. That allows Exact/Pure outputs to
remain alive across root evaluations; `Impure` outputs are not reusable by
the cache. Root Arcs are accumulated in a Vec and processed after evaluation,
so simultaneously requested results also extend lifetimes. In a one-root
path the runtime cache is absent, but the per-evaluation `values` map still
retains all reachable outputs. Stem rendering writes/analyzes each output in
the emit loop but the root vector from the completed multi-render remains in
scope while emission runs.

In `render_project_outputs()` the Sequence Renderer output map retains each
part as an Arc through graph rendering. The render-local GM Source cache also
survives to function exit. Sample asset decoded buffers live in PreparedSamples
through all selected outputs. These owners can overlap with graph outputs,
encoded WAVs, or analysis products.

## Effect and operation memory shape

| Operation | Output allocation | Additional live memory/state | Notes |
|---|---|---|---|
| Gain / Control Gain | new full-length output | control Arc/curves as applicable | extent preserved; no input mutation |
| Reverse | new full-length output | channel iteration state | extent preserved |
| Mix / Mix Matrix | new output plus block accumulator | graph Mix also deep-clones all input PositionedAudio payloads into owned vector | sequence-level `mix_in_range_refs` borrows inputs; behavior differs by call path |
| Biquad | new full-length output | per-channel scalar filter history and coefficient cache | control arrays can be separate; no long state buffer |
| Compressor | new full-length output | `Vec<f64>` peak per output frame + monotonic `VecDeque`, scalar envelope | peak vector is O(frames), not in audio-channel count |
| Limiter | new full-length output | same peak vector/deque pattern | lookahead changes detection but not output extent |
| Delay / Modulated Delay | new input-length output | delay/ring arrays and controls sized from sample rate/delay parameters | no tail extension without Pad |
| Reverb / FDN | new input-length output | comb/allpass or multi-line f64 delay memory sized mainly by sample rate / size | tail needs input silence padding; state is fixed relative to input duration |
| Audio Pad | new output sized input + tail | none beyond output | tail directly raises node channel-frames; zero-tail currently deep-clones input |
| Control Source | Arc ControlSignal / curve data | f64 vectors or shared control arrays depending source | not Q4.28 audio; control dimension is separately limited/validated |
| Sampler | new output per placement | source asset retained and controls | placement count plus decoded/placement channel frames are charged |

`intermediate_channel_frames` is not a complete bound for f64 or i128 scratch.
Relevant protections include graph/node/input caps, output/frame caps,
operation-specific shape checks, analysis windows/values/work caps, and Stem
caps. There is no single Resource Usage field that translates all these
temporary allocations into a peak-byte bound.

## Render-path differences

| Path | Plan / buffer behavior |
|---|---|
| Validate / Preflight | Builds dimensions and plans but does not render GM Sources or graph Audio. It may read/decode Sample assets to establish valid metadata and dimensions. Failed reports are often partial because checks fail fast. |
| Full render | Renders requested reachable graph, holds graph outputs through root completion, converts complete Q4.28 output to full encoded WAV bytes, then atomically writes. Audio and encoded bytes overlap at encode. |
| Full + stats | Same full render/encode; stats inspect encoded WAV. Additional scan/report work but no intentional whole Q4.28 copy for stats. |
| Preview | Skips non-overlapping Notes and crops Samples, but composition effect history resets at the Preview boundary; it is not a general bounded-memory streaming renderer. Preflight/resource rules still apply to its selected render plan. |
| Exact Range | Full render then WAV decode/crop/re-encode. It does not reduce composition render work or peak Q4.28 graph buffers. |
| Node Output | Renders reachable dependencies for the selected root. One root has no Runtime Cache; multiple roots use a shared render-local cache and retain returned roots. |
| Multi-Stem | Shared graph preparation and Runtime Cache across Roots; root output Arcs are collected before emission. Root-output and encoded-output aggregate limits apply. |
| Stem + PCM Analysis | Stem WAV bytes and selected/full decode/analysis products can overlap with still-held root Arcs; analysis counters are cumulative for requested domains. |
| Stem + internal Q4.28 Analysis | avoids PCM decode for internal domain but shares root AudioBuffer with render path; internal Loudness/True Peak remain unsupported. |
| WAV Full Analysis | whole WAV bytes + whole-file Q4.28 decode + analysis scratch/report (subject to input and frame caps). |
| WAV Range Analysis | still reads and hashes whole WAV bytes and validates whole RIFF; AI5e only decodes selected Q4.28 frames, so decoded payload shrinks but input-bytes memory remains dependent on file size. |

## Small probe results and representative DAGs

Re-run with:

```sh
python3 benchmarks/ai6b3a/resource_probe.py \
  --binary target/release/functone --profile standard \
  --output /tmp/ai6b3a-probe.json
```

The captured result uses binary SHA-256
`088142edc8f673cd1698b13a3b59f691f6bf52fbdb05b7b959c58feef53af522`.
All five checked-in probes validated and rendered at standard profile:

| Probe / representative structure | Planned output frames | `intermediate_channel_frames` | Logical cumulative Q4.28 proxy | WAV bytes |
|---|---:|---:|---:|---:|
| D1 `sine_gain_project` (Source→Gain) | 48,000 | 96,000 | 384,000 B | 144,044 |
| D2 generated Source→Gain×3 chain | 48,000 | 192,000 | 768,000 B | 144,044 |
| D3 `mp2a_effects_project` (Biquad→Compressor→Limiter) | 96,000 | 384,000 | 1,536,000 B | 288,044 |
| D4 generated shared Source→2 branches→Mix | 48,000 | 240,000 | 960,000 B | 288,044 |
| D5 generated shared Source→4 branches→Mix | 48,000 | 336,000 | 1,344,000 B | 288,044 |
| D7 `multi_part_project` (multi-renderer branches and Mix) | 192,000 | 1,057,201 | 4,228,804 B | 1,152,044 |
| D9 `mp2b_delay_reverb_project` (explicit pad and effects) | 288,000 | 1,248,000 | 4,992,000 B | 864,044 |
| D10 `one_shot/functone.json` (Sample asset/placement) | 192,000 | 624,000 | 2,496,000 B | 576,044 |

These are real CLI plan/render observations, not a complete isolated D1–D10
synthetic matrix (D6 dry/wet and D8 many-voice use implementation/fixture
analysis rather than isolated probe rows). In particular the probe does not measure maximum simultaneous
allocations. The formula check is that each reported graph/asset logical
channel-frame contributes four bytes to the derived cumulative proxy; some
fixture plans include stereo branches, renderer voices, or overlapping extents.
The serialized WAV size is output-format size plus its WAV header and is not
the same quantity.

Known top-level graph nodes and output channels for the isolated small cases:

| Case | Top-level audio nodes | Output channels | Peak live Q4.28 payload inferable from the small DAG |
|---|---:|---:|---|
| D1 | 2 | 1 | 384,000 B graph payload at root completion; Source and Gain outputs coexist |
| D2 | 4 | 1 | 768,000 B at root completion; Source plus all three Gain outputs coexist |
| D3 | 4 | 1 | 1,536,000 B graph outputs coexist; Compressor and Limiter additionally hold O(frames) f64 peak arrays, excluded here |
| D4 | 4 | 2 | 960,000 B retained outputs plus up to 384,000 B temporary deep copies of the two mono Mix inputs during Mix: 1,344,000 B audio payload |
| D5 | 6 | 2 | 1,344,000 B retained outputs plus up to 768,000 B temporary input copies during Mix: 2,112,000 B audio payload |
| D7 | 5 top-level audio nodes | 2 | Not bounded from `intermediate_channel_frames` alone: per-note Voice lists, GM cache Arcs and graph outputs have different ownership scopes |
| D9 | 5 | 1 | Cumulative graph payload is 4,992,000 B; graph outputs coexist, with additional sample-rate-sized f64 delay/reverb state |
| D10 | 3 | 2 | Not exactly reducible from plan alone: decoded assets, all placement buffers, renderer output and graph Mix copies overlap in separate phases |

The D1–D5 figures are code-derived logical payload sizes from this exact
fixture topology, not RSS observations. Temporary Mix copies are separately
counted because the evaluator makes owned deep copies before calling Mix.
They do not include Vec capacity/metadata, encoded WAV overlap, OS pages, or
other scratch. D7/D10 demonstrate why one scalar plan field cannot substitute
for a per-stage owner/liveness model. D6 (dry/wet branch) is structurally
covered by the same branch+Mix rules, but not isolated as a separate probe;
D8's representative is the multi-Sequence renderer case D7.

For DAGs not isolated by these examples, code-derived accounting is:

| Structure | Planned contribution | Likely live-set consequence in current evaluator |
|---|---|---|
| Source→Gain | Source output + Gain output | Both live until root finishes; no last-use reclamation |
| Source→Gain×3 | each unique node output once | All chain buffers coexist until render returns |
| Source→Biquad→Compressor→Limiter | all four outputs charged | Compressor/limiter peak scratch additionally overlaps each node's output and inputs |
| shared Source→2/4 branches→Mix | one Source + every branch + Mix output | Source stays for branches; graph Mix currently deep-copies each branch input before summing |
| Dry/Wet branches | shared input, effect branch, Mix output | branch buffers retained; not a peak-live estimate |
| Multi-root/Stem | each unique DAG node once in graph plan, plus root totals | Runtime cache may keep Pure outputs across roots; all returned roots are collected |
| Sequence renderer + multiple voices | voice node-frame work per note; renderer output extent | per-note voice outputs held through renderer mix; renderer output Arc then retained for composition |
| Pad/Delay/Reverb | padded input extent + every effect output extent | fixed effect state plus duration-scaled full planar outputs |
| Sample source | decoded asset + each placement charge + graph output | decoded assets and placements overlap; each placement gets its own positioned output until renderer mix |

The “possible after last use” ideal for a pure serial chain is approximately
the larger of the input/output buffers plus operation scratch, rather than the
sum of all graph-node output payloads. This is a design estimate only: Arc
owners, caching, fan-out, errors, multi-root retention, and required output
ownership must be included in an implementation before adopting it.

## Observed candidates and exclusions

| Candidate | Evidence / possible benefit | Risk / proof needed | Priority for 3b/3c |
|---|---|---|---|
| Last-consumer graph-output reclamation | `values` map holds all reachable node bundles until return; could reduce serial-chain live outputs | Must preserve fan-out, repeated input edges, requested outputs, error cleanup, cache insertion, Exact/Pure/Impure and multi-root reuse; benchmark RSS and identical output hashes | High investigation priority |
| Avoid graph Mix input deep clones | Explicit `.cloned()` over `PositionedAudio`; borrowed `mix_in_range_refs` exists and preserves ordered i128 accumulation | Confirm no caller relies on owned API mutation; compare exact output, peak RSS and runtime across fan-in | High evidence-backed candidate |
| Avoid zero-tail Pad clone | `pad_audio(...,0)` deep clones | Could return/share input only if operation/output ownership contract permits; key and cache identity unchanged | Small, medium priority |
| In-place effects/output-buffer reuse | Most DSP operations allocate full output; may reduce peak memory | Aliasing and shared Arcs make mutation hazardous; can alter rounding/order/cache purity; measure first | Medium, only after clear ownership design |
| Consumer-count / last-use plan | Makes reclamation explicit and may inform peak-live preflight | Duplicate edges, multiple roots, sidechains, Graph outputs, caches, errors and Control/Analysis ports complicate counts | High design dependency of last-use reclamation |
| Peak Audio Payload Resource estimate | Current intermediate budget is cumulative work; a separate bound could better model live audio | Runtime scratch/cache and output encode overlap; new estimate must conservatively cover ownership states, not under-protect | High design investigation, no limit change here |
| Reduce Root retention in multi-output | Root Vec keeps all selected outputs before writing | Need output emission ordering, transactional manifest semantics, shared Cache dependencies, and retry/error guarantees | Medium |
| Effect scratch reduction | Compressor/Limiter allocate O(frames) f64 peak arrays; can perhaps stream detector window | Changes DSP iteration/state/order; bitwise output contract must be proven | Medium/high correctness risk |
| Borrowed sequence mixing | Already uses `mix_in_range_refs` for voices | Confirm other project Mix paths; no blanket “all mix clones” claim | Low additional work; leverage existing API |
| Buffer pool | Could reduce repeated allocator churn | Requires alias/lifetime proof; may retain memory and complicate WASM/no_std portability | Low until measurements show allocator churn |
| Streaming Render / DSP checkpoints | Can bound long-duration buffers | Stateful effect history, exact/range semantics, Cache identities and errors are architectural scope | Separate future stage; not AI6b.4 default |

The audit found concrete full-payload copies in graph Mix and zero-tail Pad,
and whole-reachable-DAG output retention without Cache. It does not establish
that these dominate any target workload or that changing them is safe without
measurement. Arc sharing itself is already shallow where Runtime/GM cache
paths use Arc; counting each Arc reference as a separate payload would
overstate memory. Conversely the GM cache's 16 MiB counter does not bound
buffers additionally reachable from renderer/graph outputs.

## AI6b.3b benchmark plan (executed)

This was the proposed plan at the AI6b.3a audit. The bounded matrix was
executed and recorded in [`AI6B3B_COMPLETION.md`](AI6B3B_COMPLETION.md) with
raw results and a rerunnable harness under `../benchmarks/ai6b3b/`. The
measurement does not add allocator instrumentation or establish peak-live
payload; AI6b.3c still owns the architecture decision.

Use one pinned Release binary/build and the existing AI5a command harness,
AI5b.1 profiler, and AI5c fixture generator where possible. Record commit,
binary hash, Rust/Nix versions, CPU/OS, cgroup limit, profile, full command,
warm-ups, repetitions, median/min/max wall and user/system CPU, Child Peak RSS,
Resource Usage, output SHA-256, encoded bytes, and (where available) phase
timings. Alternate baseline/candidate order. Do not disable Resource limits or
resume M5.1 allocation verification.

Recommended minimal matrix (not a Cartesian product):

1. Chain-depth sweep at fixed 48 kHz, stereo, 30 s: Gain depths 1/4/8/16 and
   real Biquad→Compressor→Limiter; validates output retention and scratch
   hypotheses. Keep under the existing profile.
2. Fan-in sweep: one shared Source to two/four Gain branches and Mix; isolates
   graph Mix clone cost. Compare actual graph-channel-frame sum with RSS.
3. Root sweep: one, two, and five related output roots; compare uncached
   single-root, cached multi-root, output-root payload and cache statistics.
4. Existing real projects: T01 original/revision, T02 original/revision, T03,
   Jazz 32 bars, Afterglow, Frequency of Blue; do not recreate private trial
   data in the public repository. Include large profile where already
   required and standard rejection as a separate outcome.
5. Duration scaling using matched existing/generated fixtures at 5/15/30/60 s
   and only then 120/180/240/300 s if preflight and host memory indicate safe
   execution. Do not force all durations through one topology.
6. Pad/Delay/Reverb sweep with explicit tail lengths and one versus multiple
   effect stages; isolate duration-scaled output from fixed/sample-rate state.
7. Sample path: one asset reused at 1/4/16 placements versus distinct assets;
   report input bytes, decoded assets, placement frames and RSS.

Run one warm-up and at least three measured repetitions for small cases; five
for short stable cases. For long songs explain any reduced repetition count.
`/usr/bin/time -v` Child Peak RSS is process-level and page-granular; it includes
launcher/runtime/file I/O effects, allocator-retained pages, and does not
identify allocation sites. `intermediate_channel_frames × 4` is cumulative
logical payload, not expected Peak RSS. Use `render-profiling` for CPU phase
attribution only, and explicitly note its overhead. Do not introduce a Global
Allocator Adapter.

## Decisions and carry-forward

- Keep current Resource limits and diagnostics unchanged during 3a.
- Do not call cumulative intermediate channel-frames a memory peak.
- First quantify last-use retention, Mix deep-clones, zero-tail Pad copies,
  effect scratch, and multi-root retention against actual workloads.
- AI6b.3c should decide whether a separate conservative live-payload estimate
  is feasible and which narrowly evidenced changes belong in AI6b.4.
- Resource limits protect several distinct risks (duration, cumulative CPU,
  source expansion, graph shape, analysis, output bytes); replacing them with a
  single memory number would erase protections.
- AI5d persistent Render Cache remains deferred. H.3g.8b.2 Step 3 remains not
  started; F-H3G8A-01 remains open; H.3g/H.3/M5.1 remain incomplete/deferred.
