# Project Format v2 — Stateful Instrument Subset

> Historical contract. Project v2 is no longer accepted by the current Engine
> as of AA3c.1. Its details are retained for historical comparison only.
> Current wire format and validation are documented in
> [PROJECT_FORMAT_V3.md](PROJECT_FORMAT_V3.md). Project v1 remains temporarily
> accepted through its legacy path until AA3c.2.

CY7c.2b adds a separate, strict `format_version: 2` reader for finite event
projects. It does not alter the Project v1 parser, model, or renderer. Unknown
versions, unknown fields, duplicate object fields, wrong types, unsupported
node kinds, and unsupported ports fail validation.

## Supported graph

The current subset has an integer-frame `event_producer`, a
`plugin_instrument`, and a `plugin_audio` Node. An explicit `events`
connection joins one Producer to one Instrument. A Producer may feed multiple
Instruments; each Instrument gets an independent persistent ABI v2 Instance.
An Instrument accepts exactly one Producer for now.

Audio processing is connected separately with `audio_connections`. An
Instrument exposes the `audio` port; an Effect or Resonator exposes `output`.
Each `plugin_audio` Node requires exactly one `input` connection. Inputs may
come from an Instrument or another `plugin_audio` Node. Fan-out is allowed;
audio fan-in and implicit summing before a Plugin are not. Project Outputs are
explicit render roots (`outputs[].nodes`); this subset has no separate Audio
Output Node or Output edge. An Output may sum multiple final Nodes using the
existing deterministic Q4.28 output mixer. Audio edges must form a DAG and
the scheduler evaluates each required upstream Node once per render target.
Cycle, missing-node, wrong-port, and multiple-input cases are rejected.
`plugin_audio` currently accepts no Project Event Producer; the Host's audio
input API receives an empty Event batch in this subset.

CY7c.6c.2 resolves each Node's channels exclusively from its verified ABI v2
Manifest. An Instrument has no Audio Input and one Mono or Stereo L/R Q4.28
`audio` Output. An Effect or Resonator has one Input and one Output with the
same Mono or Stereo L/R Q4.28 shape. Every Audio Connection must exactly match
the source and target port shapes; no implicit upmix, downmix, channel
conversion, or fan-in is performed. Stereo uses planar i32: all left frames,
then all right frames. The Scheduler keeps both channels in one persistent
Guest Instance and passes the planar block unchanged to a downstream Stereo
Effect or Resonator. Fan-out evaluates a shared upstream Node once per block.

Project Validate checks Stereo Manifest shapes, Audio edges, target closure,
block clamps, channel-aware Host buffer estimates, and WAV output size without
calling Guest DSP. Public render roots must all use the same layout. Mono roots
produce Mono WAV; Stereo roots produce two-channel WAV. Mixed Mono/Stereo roots
are rejected rather than converted. Multiple Stereo roots are accumulated
independently per channel in project root order using i64 sums, then saturated
once to i32; there is no automatic gain, upmix, downmix, or L/R cross-mix.
PCM16 and PCM24 use the existing planar `AudioBuffer` WAV encoder.

Full Render, Node Output, Stem Render, and Exact Range use the same scheduler.
Node Output executes only its target's dependency closure. Each Stem is an
independent target and retains its resolved channel count, including operations
that contain both Mono and Stereo Stems. Exact Range advances persistent state
from frame zero and captures `[start, end)`, so pre-range events and effect
tails are reflected in the selected samples. The Stem manifest records each
artifact's `channels`, `pcm_format`, `frames`, `sha256`, and `bytes`.

Project Validate still does not execute Guest DSP. Inspect and capability JSON
distinguish direct Host Stereo support, Project v2 graph support, and
Standalone Instrument Test support (which remains Mono-only). External audio,
sidechain, multiple ports, and other v2 capabilities remain rejected.

The event order key is `(absolute_frame, sequence)`. Duplicate keys are
rejected. Events are sorted before validation and then delivered at their
block-relative sample offsets. At a block boundary, an event is delivered at
offset zero of the next block. The current render block is at most 4096 frames
and is further reduced to the smallest selected Manifest block limit. CY7c.6a.1
adds the optional Native Host CLI setting `--plugin-block-frames N` for Project
v2 render, Node Output, Exact Range, and v2 Stem Render. `N` must be one of
256, 512, 1024, 2048, or 4096. The common effective block size is
`min(requested_host_or_4096, every selected Manifest max_block_frames, 4096)`.
An explicit request above a Manifest limit is safely clamped. The Create
request's `maximum_block_frames` and every Process call use this same effective
size. With no option, the Host ceiling remains 4096 and the prior Manifest
minimum is unchanged. The option is v2-only; v1 commands reject it as unknown.
Project Validate applies the same preflight calculation without executing Guest
DSP. Event offsets, continuous frame clocks, Reset behavior, and persistent
Instance state do not depend on block size. JSON render summaries include
`requested_plugin_block_frames` (`null` when omitted),
`effective_plugin_block_frames`,
`manifest_limited_plugin_block_frames`, and the existing actual `process_calls`.
Before Guest Create, the selected Resource Profile checks the retained target
capture (`frames × target channels`), one current block for each scheduled
Node (`frames × that Node's channels`), and a temporary target block against
`intermediate_channel_frames`, using checked arithmetic. A source in a
fan-out dependency closure is scheduled once per render target, not once per
outgoing edge. Guest Memory reservation, Process Call, and Event limits remain
unchanged.

Supported events are `note_on`, `note_off`, `strike`, `choke`, `pedal`, `all_notes_off`,
and `reset`. `note_on` registers a nonzero Note ID; `strike` excites the
instrument. `note_off` removes a registered Note ID but does not ask the
Instrument to discard its tail. `choke` currently supports class zero. Reset
clears Guest DSP state while preserving the continuous Process clock. Events
must be within `output_frames` and declared in the Plugin Manifest.

## Pedal events (CY7c.4a)

An Event Producer can send the following event to an Instrument whose
Manifest v2 `events` array includes `"pedal"`.

```json
{
  "absolute_frame": 12000,
  "sequence": 3,
  "event_type": "pedal",
  "position": 0.75,
  "ramp_frames": 2400
}
```

- `position` is a required finite JSON number in [0, 1]. The Instrument
  defines the physical meaning of each endpoint. `note_id` is absent or
  zero. Other event payloads are invalid.
- `ramp_frames` is an optional unsigned JSON integer. Omission means zero.
  Null, fractional values and strings are invalid. The maximum is
  `u64::MAX - absolute_frame`. The event itself must occur before
  `output_frames`. A later ramp endpoint does not extend the render or
  shorten the specified interpolation time.
- A zero duration sets the position immediately, before the sample at frame
  F. For N > 0, let A be the current interpolated position at F and B the
  target. At absolute frame F+k the value is A + (B-A) × k/N for 0 ≤ k ≤ N.
  It reaches B at F+N and holds. An intervening Pedal starts from the value
  at its own frame, cancelling the unfinished ramp. The example reaches
  0.75 at frame 14400 if uninterrupted.
- Same-frame events run in increasing sequence order, with no interpolation
  time between events. A Strike observes preceding steps. A Reset cancels
  the ramp and restores the Instrument's Create-time position while the
  Process clock continues. The Reset export also resets the clock to zero.
- The Host sends one existing 48-byte ABI v2 event (type 5, note ID zero,
  payloads `position.to_bits()`, `ramp_frames`, zero). The block containing
  F receives offset F minus block start. At a boundary this is zero.
  The Guest carries the ramp across calls. No intermediate events are
  generated. Exact Range replays the original timeline from frame zero.
  Existing per-block and Project event limits count each event once.
  Validation checks the capability without running Guest DSP.

## Standalone Instrument test (CY7c.6b.2)

`functone plugin test BUNDLE` accepts an ABI v2 Instrument Bundle and can run a
strict event file with the same Project v2 scheduler, event conversion,
Production Wasmtime Host, resource ledger, and PCM24 encoder. The command starts
at frame zero, keeps one Instance and its Frame Clock across Process calls, and
does not provide Exact Range behavior. Event files use the same event fields
and lifecycle rules as Project producers, wrapped as `{"events":[...]}`.
Duplicate object keys and unknown fields fail closed. The supported Event
types are Note On, Note Off, Strike, Choke, Pedal, and Reset, when declared in
the Bundle Manifest; `all_notes_off` is currently rejected by this standalone
command. Assets are not loaded externally. Standalone testing accepts only a
Mono Instrument, not an Effect or Resonator. It writes a new PCM24 WAV only
after the full render and Instance destruction succeed.

Standalone CLI options are documented in
[`PLUGIN_AUTHORING_GUIDE.md`](PLUGIN_AUTHORING_GUIDE.md), and the executable
synthetic comparison against Project v2 is recorded in
[`CY7C6B2_COMPLETION.md`](CY7C6B2_COMPLETION.md).

### Standalone ABI v2 diagnostics (CY7c.6b.3)

`plugin test` accepts `--plugin-diagnostics --json` for the ABI v2 Instrument
path. The diagnostics reuse the Project v2 bounded 65-bucket histogram,
Lifecycle Fuel ledger and Host-observed Guest Linear Memory sampler. The
flag is opt-in; without it the detailed histogram and Memory observations are
not collected. Standalone summaries retain their 6b.2 fields and add the
common `requested_plugin_block_frames`, `effective_plugin_block_frames`, and
`fuel` object, including `fuel.diagnostics` when requested. Diagnostics do not
call Guest DSP a second time. Output WAV bytes and Fuel use are invariant with
diagnostics on or off.

On failure, `--json` emits a structured error on stdout and exits nonzero.
`code` differentiates invalid input/Bundle, unsupported capability, resource
limit, Fuel exhaustion, Guest trap, and invalid output. `stage` identifies
validation or lifecycle stage; `budget_kind`, `process_block_start_frame`, and
`frame_count` may be null when that information is unavailable. A Fuel error
reuses the existing `fuel_diagnostic`. No precise sample offset inside a
failed Guest call is inferred. Failed output remains unpublished and any
existing destination is unchanged.

Run `nix develop -c python3 scripts/test-cy7c4a.py` to build the
[probe project](../examples/cy7c4a/pedal.json) and verify the raw PCM,
WAVs and rejection paths. See [CY7c.4a results](CY7C4A_COMPLETION.md).

## Example

`examples/cy7c2b/stateful_resonator_project_v2.json` is a runnable example. Its
`@MODULE_SHA256@` marker is replaced after building the synthetic Guest:

```sh
nix develop -c sh scripts/test-cy7c2b-smoke.sh
```

The script builds the CY7c.1 Guest and Plugin-enabled CLI, creates a temporary
Manifest v2 Bundle and an isolated Plugin Store, then validates and renders the
Project through the Production Host. It checks repeated strikes, Note Off,
Choke, Reset, state isolation, explicit and installed Bundle resolution,
Full/Exact Range, Node Output, Stem, and deterministic output. Generated WASM,
Bundle, Store, and WAV files remain under a temporary directory.

The essential schema is:

```json
{
  "format_version": 2,
  "settings": { "sample_rate": 48000, "output_frames": 96000 },
  "nodes": [
    { "type": "event_producer", "id": "strikes", "events": [
      { "absolute_frame": 0, "sequence": 0, "event_type": "note_on", "note_id": 1, "frequency_hz": 440.0, "velocity": 0.8 },
      { "absolute_frame": 0, "sequence": 1, "event_type": "strike", "intensity": 0.9 },
      { "absolute_frame": 16384, "sequence": 2, "event_type": "strike", "intensity": 0.6 },
      { "absolute_frame": 24000, "sequence": 3, "event_type": "note_off", "note_id": 1 }
    ]},
    { "type": "plugin_instrument", "id": "resonator",
      "plugin_id": "org.functone.cy7c1.resonator", "plugin_version": "0.1.0",
      "module_sha256": "<verified module hash>", "seed": 77, "parameters": [] }
  ],
  "connections": [
    { "event_node": "strikes", "event_port": "events",
      "instrument_node": "resonator", "instrument_port": "events" }
  ],
  "outputs": [{ "id": "audio", "nodes": ["resonator"] }]
}
```

An audio-processing Node is explicit and refers to a verified Effect or
Resonator Bundle by identity. For example, connect `resonator` to `effect` and
select the latter as the output:

```json
{
  "type": "plugin_audio",
  "id": "effect",
  "plugin_id": "org.example.mono-effect",
  "plugin_version": "1.0.0",
  "module_sha256": "<64 lowercase hex digits>",
  "seed": 12,
  "parameters": []
}
```

At Project top level, add:

```json
"audio_connections": [
  {"source_node":"resonator", "source_port":"audio",
   "target_node":"effect", "target_port":"input"}
]
```

For a source fan-out, connect multiple Plugin nodes to the same source and
list the final nodes to mix at the Output:

```json
"audio_connections": [
  {"source_node":"resonator", "source_port":"audio",
   "target_node":"delay_a", "target_port":"input"},
  {"source_node":"resonator", "source_port":"audio",
   "target_node":"delay_b", "target_port":"input"}
],
"outputs": [{"id":"audio", "nodes":["delay_a", "delay_b"]}]
```

Each target Plugin has its own persistent Instance. The shared source is
processed once in each block for this render target, then its output is
independently passed to both branches. There is no implicit Audio Input mix;
each Plugin Input still accepts one source edge.

Node Output uses `--node effect --port output`. `--node resonator --port
audio` continues to address the source. Both are scheduled with fresh state
for each render target, and an Exact Range reconstructs every required Node
from frame zero through the requested end before cropping.

## Authorization and commands

Project JSON contains Plugin ID, Version, and Module SHA-256, never an
executable path or command. The Host resolves a matching explicit
`--plugin-bundle ID=PATH` first; if absent, it checks the local Plugin Store and
configured PM5 Registry. Explicit mismatch fails without fallback. Bundle
Manifest v2, ABI v2, kind, port contract, Module hash, static parameters, event
capabilities, and resource requirements are checked. Validation compiles and
structurally validates the Module but does not execute Guest DSP.

```sh
functone project validate example.json --plugin-bundle ID=PATH --json
functone project render example.json --plugin-bundle ID=PATH -o full.wav --json
functone project render example.json --range 10s:20s --plugin-bundle ID=PATH -o range.wav
functone project render example.json --node resonator --port audio --plugin-bundle ID=PATH -o node.wav
functone stems render example.json --plugin-bundle ID=PATH --output-dir stems --json
```

Full and Exact Range use the same scheduler. Exact Range starts a fresh
Instrument at frame zero, processes all state up to the requested end, then
crops the requested half-open interval. It does not seek or recreate state at
Range Start. Each independent render target receives fresh Instrument state.
Persistent Plugin output is Impure and bypasses the persistent Sequence
Renderer cache.

Successful JSON render reports include the Project format version, Plugin and
Node identities, Event/Process/Instance counts, Guest Memory reservation,
Module Cache hits/misses, Fuel limits and usage, per-Instrument Fuel deltas,
render extent, WAV SHA-256, and elapsed time. Fuel is Wasmtime instruction
fuel, not a wall-clock measurement. Per-Instrument entries separate Create,
Process, Reset Export, Destroy, Allocation/Deallocation, and Other Guest
consumption. A Reset Event is charged to Process because it is handled inside
that call. `total_consumed` equals the sum of those six categories; top-level
Fuel is the Project ledger total. Fuel exhaustion adds a structured
`fuel_diagnostic` object with Plugin/Node, lifecycle stage, limiting budget,
configured/available call budget, and cumulative Instance/Project values.
When Process fails it includes the block start frame and block size, never a
guessed sample offset inside the trapped block. Existing summary fields remain.

## Bounds and unsupported features

- Project JSON: at most 16 MiB.
- Nodes: at most 16 total; Instrument instances: at most 16.
- Event Producers: at most 16; total Events: at most 100,000.
- Outputs: at most 16; output frame count also follows the selected Resource Profile.
- Guest Memory uses Manifest reservation; aggregate reservation is at most 256 MiB.
- Maximum block: 4096 frames and no more than each Manifest permits.
- Project Process calls: at most 1,000,000.
- Fuel uses the finite ABI v2 per-call, per-Instrument, and per-Project policy.
- Project v2 Instruments may have inputless Mono or Stereo output. Effect and
  Resonator Nodes have one Audio Input and one Output with matching layout.
  The graph uses planar Q4.28 and exact Manifest port matching.

Preview Range, external audio input, sidechain, Audio fan-in, multiple Audio
ports, implicit channel conversion, automatic tail extension, multiple
Producers merged into one Instrument, Event Automation, and Event Producer
connections to `plugin_audio` Nodes are not supported. Standalone ABI v2
Instrument Test remains Mono-only. No ABI v1 Project can implicitly activate
ABI v2.

The ABI v2 default Fuel policy is block-aware for Process calls:
`min(1,000,000,000, 10,000,000 + actual_process_frames × 2,500,000)`.
Create, Reset Export, Destroy, allocation, and other lifecycle calls retain a
10,000,000 default. ABI v1 remains fixed at 10,000,000. Explicit
`--plugin-fuel-per-call` is a fixed override and is not increased. Instance and
Project cumulative budgets and the 1,000,000,000 per-call hard ceiling remain
in force. See [CY7c.7b](CY7C7B_FUEL_POLICY.md) for measurement basis,
diagnostics, and known hard-ceiling failures.

## Opt-in execution diagnostics

`--plugin-diagnostics` opts in to a bounded Process Fuel histogram and
Host-observed Guest Linear Memory measurements for Full, Node, Exact Range,
and Stem renders. It emits the JSON render summary even when `--json` is not
also supplied. The histogram has 65 fixed log2 buckets (one exact zero bucket
and 64 positive ranges); median/P95/P99 use nearest-rank and report the bucket
upper bound as the estimate together with both bounds. Min, max, total, count,
mean, and Processed Frames are exact for successful Process calls. A trapped
call contributes actual consumed Fuel and a failed-call count, but not an
invented completed Frame count or a sample in the successful-call histogram.

The detailed JSON distinguishes Project output timeline frames from the sum
of Processed Frames across all Nodes. Process and total Guest Fuel per Frame
use that summed denominator; lifecycle Fuel is not folded into Process Fuel.
Per-Node summaries include Plugin identity, calls, Frames, Fuel categories,
distribution, and Instance linear-memory observations.

Memory fields describe Wasmtime Guest Linear Memory `data_size()` observations,
not live heap allocations, host RSS, or Wasmtime code/cache memory. The
Project peak is sampled as the sum of currently live Instance Linear Memories
after Guest calls; it is not the sum of separate Instance peaks. Manifest
reservation remains separate. The histogram retains 65 `u64` counters per
Project and Node (520 counter bytes each), excluding Rust allocator/map and
JSON overhead. Diagnostics do not issue additional Guest calls, and Validate
reports that diagnostics were requested while explicitly reporting that no
Guest DSP diagnostics were collected.

## Project Format v3 static data bindings (PD2a / PD2b)

Project v3 is an additive strict schema that retains every Project v2 graph
field and uses the same validated internal model and Scheduler. Only the
top-level `format_version` changes from `2` to `3`, and `data_bindings` may be
added. Manifest Version, Project Version, and ABI Version are independent:
Project v3 accepts ABI v2 Manifest v2 bundles when no data is bound, while any
actual static Data binding requires a Manifest v3 declaration. No v3 bundle is
validated by pretending it is a Manifest v2 bundle.

Inline bindings have `node_id`, `asset_id`, `encoding` (`utf8` or `base64`),
`payload`, and optional `sha256` over decoded bytes. File bindings instead use
`source: {"type":"local_file","path":"..."}` or
`source: {"type":"bundle_file","path":"..."}` and may include `sha256`.
Exactly one source form is allowed. UTF-8 is passed byte for byte; Base64 is
strictly decoded with canonical padding. File paths are portable relative
paths. Local files require the operation's explicit `--plugin-data-root DIR`;
Bundle files must exactly match a `bundle_file` declared by the selected
Manifest v3. JSON objects are not payloads, and the Host does not interpret or
normalize plugin data. Kind, format, media type, required status, and per-asset
limits always come from the verified Manifest v3. Unknown fields, duplicate
keys/Node-asset pairs, undeclared assets, invalid hashes, and bounds violations
are rejected before Guest Create. Empty payloads are legal when the Manifest
allows zero bytes; Required means presence, not nonempty content.

Example local-file binding:

```json
{"node_id":"fm","asset_id":"patch","source":{"type":"local_file","path":"patches/fm.bin"},"sha256":"<optional decoded-byte SHA-256>"}
```

Example Bundle-file binding:

```json
{"node_id":"fm","asset_id":"patch","source":{"type":"bundle_file","path":"data/fm.bin"}}
```

The latter path must be declared by the Manifest with a mandatory SHA-256 pin.
The Manifest authenticates the declaration and Module; the CLI separately
checks the raw file bytes against the Manifest pin. `plugin install` copies
declared data files into its staged Bundle and verifies them before atomic
publication. Inspect, Info, Verify, List, and Project resolution report or
reject missing or mismatched Bundle data without running Guest DSP.

Inline data is bounded by the 16 MiB Project JSON limit, 12 MiB encoded
aggregate, 64 binding/Asset count, 16 MiB ABI decoded aggregate, 64 MiB
checked transient encoded/decoded-copy reservation, and Manifest limits. File
sources are bounded before and during reads; decoded Asset bytes count against
the same ABI, Manifest, and transient-memory budgets. Bytes are resolved once
before Create and retained as immutable Host buffers for all render paths.
See [PD2a inline data contract](PD2A_INLINE_DATA_BINDING.md) and
[PD2b file data contract](PD2B_FILE_DATA_BINDING.md).
