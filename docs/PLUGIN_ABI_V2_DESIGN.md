# Functone Persistent Instrument Plugin ABI v2 — Design

## Status and decision

This records the selected CY7b.2 design and the normative contract for CY7c.
It is documentation only; the current Host and portable ABI remain unchanged.
CY7c is the first implementation milestone.
The reviewed repository heads were Functone
`7e43d04e2145ef902cab9ce9dc3a1bb753a2ce30`, Cymbalium
`ad505aed6b57ee8afcf77482ec9884e523b42ff2`, and functone-sf2
`4b59fd50ed686b46f85bd55257fc7ffe81ea53db`.

ABI v2 is a separately versioned ABI, not an in-place extension to ABI v1.
An ABI v1 bundle keeps its existing Manifest, exports, requests, Project
identity, and Note-scoped lifecycle. The Host chooses an ABI implementation
from the verified Manifest `abi_version` and never guesses from exports. ABI
v2 bundles use `manifest_version: 2` and `abi_version: 2`; v1 bundles continue
to use their existing values. Plugin package version remains independent of
both.

The runtime layers are:

1. **Plugin Module** — verified immutable bytes and one render-local compiled
   Wasmtime Module, shared by matching Plugin identities.
2. **Instrument Instance** — mutable Guest state for one Project Graph Node
   occurrence for one render. Two nodes using the same Plugin ID never share
   state. If a future Project model has explicit Track/Instrument ownership,
   that object may own the node instance; Plugin ID alone is never an owner.
3. **Events and audio blocks** — an ordered timeline delivered to that
   Instrument Instance. Event ordering is independent of Host block partition.
4. **DSP state** — voices, modal banks, resonances, envelopes, pedals, PRNG
   state, and other mutable state owned by one Instrument Instance.
5. **Immutable Assets** — content-addressed inputs authorized by the Host.
   Asset bytes and mutable DSP state have separate ownership and limits.

The first v2 Host still uses Core WASM, no WASI, no ambient imports, explicit
bundle authorization, finite Memory/Fuel, and Impure reproducibility. It does
not implement realtime scheduling, persistence between renders, snapshots, or
external processes.

## Compatibility and version negotiation

The Host continues to accept ABI v1 without requiring re-export or rebuild.
The v1 Plugin Source remains Note-scoped and keeps the existing `plugin_source`
Project primitive. V2 uses distinct names for stateful calls so that a module
cannot accidentally be invoked using the wrong request layout:

- common `functone_abi_version() -> u32`, returning exactly `2`;
- common bounded `functone_alloc` and `functone_dealloc` signatures;
- required `functone_v2_instrument_create`;
- required `functone_v2_process`;
- required `functone_v2_reset`;
- required `functone_v2_instrument_destroy`;
- optional `functone_v2_query` when the verified Manifest declares query
  capabilities.

The v2 Manifest is an explicit schema version with the existing Bundle
identity and module hash fields plus declared lifecycle, event, port, and
query capabilities. Declarations are not trusted as proof: the Host checks
that the ABI version and required exports agree, then enforces the request and
Resource contract at runtime. An unsupported ABI version is rejected before
Guest execution. Unknown required capabilities fail closed; optional unknown
metadata is rejected by the strict v2 schema until a later schema version
defines it.

Manifest v2 keeps the v1 identity fields (`plugin_id`, `plugin_version`,
`module`, `sha256`) and static `parameters`, and requires `manifest_version: 2`
and `abi_version: 2`. Its closed `kind` set is `instrument`, `effect`, or
`resonator`. It declares named audio ports with Mono/Stereo L/R layout and a
closed list of Event kinds. Query capabilities are declared separately from
the required lifecycle. `reproducibility` remains descriptive and does not
promote the Plugin from Impure. ABI v1 `source` and `effect` Manifest values
are not reinterpreted by the v2 parser.

Because the current Local Store layout uses Plugin ID and package version as
its directory identity, publishing one ID/version with a different ABI is not
allowed. A Plugin moving from v1 to v2 must bump its package version (or use a
new Plugin ID); the Module and Manifest hashes then provide the exact Bundle
identity. Project Node identity also includes the v2 Module SHA-256.

The selected ownership / Project relationship is a graph `plugin_instrument`
Node that consumes one typed Sequence Event stream and may consume explicit
Audio ports for an Effect/Resonator. The Node carries Plugin ID, package
version, Module SHA-256, explicit Instance seed, and static parameters. A
separate Sequence Event producer expands authored sequence instances into
absolute integer frame events. Bundle paths remain Host authorization input;
Project data never contains a command or arbitrary bundle path.

The `plugin_source` v1 identity is not reinterpreted. Project Format v1
rejects unsupported `format_version` values and unknown node kinds, so v2
integration requires `format_version: 2`; treating the new node as a
backward-compatible v1 extension would contradict its current strict reader
contract. Version 2 continues to read v1 Projects without migration and keeps
all v1 render semantics unchanged. Exact JSON field order/schema is part of
the CY7c.2 Project Format v2 implementation, but the ownership and connection
semantics above are fixed. A v2 Plugin is never silently admitted through a
v1 Voice Graph.

## Instance ownership and lifecycle

One v2 Instrument Instance belongs to one persistent Plugin Graph Node
occurrence in one render. A node may receive events from one or more
sequenced sources only if the Project graph explicitly merges and orders
those events. This matches the state boundary: all notes and strikes routed to
one cymbal node can excite the same modal state; two nodes can still use the
same compiled Module while remaining isolated.

| Ownership candidate | Assessment | Decision |
|---|---|---|
| Plugin ID | Would accidentally combine unrelated graph nodes, parameters, Seeds, and tracks | Reject |
| Track | A natural UI concept, but the current Project has no Track owner and graph nodes may be composed/reused independently | Defer until a first-class Track model exists |
| Graph Node occurrence per render Target | Has explicit Project identity, parameters, ports, event routing, and render scope; separate Targets naturally get separate state | Select |

One Node shared by several event sources has one merged, deterministic event
timeline. Two Node IDs or two Target instances always have independent state,
even when Plugin ID, package version, and Module hash all match.

Lifecycle:

1. Host verifies Bundle, Manifest, Module hash, ABI/export shape, parameters,
   assets, port contract, and resource estimates without executing DSP.
2. `instrument_create` runs once with immutable node configuration, sample
   rate, channel/port layout, deterministic seed, static parameter table, and
   authorized asset descriptors. It returns a nonzero opaque handle.
3. Host sends monotonically contiguous `process` blocks. Each block contains
   zero or more events and zero or more declared audio input ports. The Guest
   retains state across calls.
4. The Reset export returns the same Instance to post-create time and state:
   it clears voices/resonances/pedals, resets PRNG streams to their create
   seed, and sets the next Process frame to 0. A Reset event performs the same
   DSP/PRNG reset at its sample offset but preserves the current Instrument
   frame clock. Both preserve static parameters and immutable assets. Reset
   itself consumes Fuel and cannot replenish cumulative budgets.
5. `instrument_destroy` is called once on a healthy Instance. After any Trap,
   Fuel exhaustion, invalid output, or failed status, the Instance is poisoned
   and discarded without further Guest calls. The compiled Module remains
   eligible for render-local reuse.

Optional query operations may report state counters, latency, or tail. They
must be bounded, side-effect-free, and Fuel-limited. State snapshot/restore is
not part of the initial v2 contract.

Graph Node ownership is selected over Plugin-ID ownership because identity is
not state ownership, and over Track ownership because the current Project
model is graph/node-oriented and a Plugin Node can be shared by explicitly
connected renderers. If shared graph evaluation would make ordering ambiguous,
preflight rejects it rather than sharing one mutable instance implicitly.

## Events and sample-accurate order

Each Process request supplies a bounded event array. An event is relative to
the first frame of that Process block. `sample_offset` must be in
`0..frame_count`; an event exactly at the block end belongs to the following
block. The Host converts the Project's absolute integer sample-frame timeline
to a contiguous node-relative timeline before dispatch.

Event records are ordered by `(sample_offset, sequence)`. The Host sorts by
that pair and rejects duplicate pairs. Sequence is an explicit stable `u32`
assigned by deterministic Project expansion; file or hash-map iteration order
must not become an implicit tie breaker. The Guest applies all events at an
offset in sequence order before producing that frame. Thus Note Off/On at the
same frame has an explicit Project order, not a hard-coded type priority.

The event vocabulary is Note On, Note Off, Strike, Choke, Pedal, Control
Change, numeric/bool Parameter Change, All Notes Off, and Reset. Parameter
Change addresses a Manifest parameter ordinal and type; string parameters are
static-only in v2.1 because a variable-length value cannot fit the fixed
event record. Unknown event kinds, flags, reserved fields, parameter indices,
or value types are rejected. Event count has both a per-block and total
Project ceiling.

V2 does not pass an unbounded MIDI stream. A render is a finite, preflighted
event schedule. Note IDs are stable `u64` values unique within an Instance for
the lifetime of a render; wrap is an error. Repeated strikes may use one
existing Note ID or independent IDs according to the event source, but that
choice is explicit in the Project mapping.

Manifest v2 declares the accepted event capabilities. Note On may itself
excite a source, or may only register a Note ID for later Note Off; Strike is
an independent excitation capability. An Instrument declaring both does not
receive an implicit duplicate excitation: only the authored event kind is
delivered. The CY7c.1 synthetic resonator declares Strike as its excitation
event and uses Note On only to register the Note ID.

For any partition of the same contiguous timeline, the Host must preserve the
same absolute event frame, sequence, and ordering. Guest state must not reset
at block edges. Acceptance tests compare rendered Q4.28 buffers under several
block partitions.

## Physical instrument mapping

- **Ride:** a Strike excites the existing mode bank at one sample offset while
  the already ringing mode state continues. A second strike must add energy
  to that state, not replace it or create a fresh Instrument Instance.
- **Crash:** repeated Strike events enter the same nonlinear state and couple
  with existing vibration. The order of simultaneous events is explicit.
- **Hi-Hat:** Pedal updates carry a normalized, sample-offset value. Strike
  excites the current opening; Pedal Chick is a distinct articulation; Choke
  damps active state. Pedal trajectories and their interpolation rule are
  represented as event/sample data, not Guest wall-clock input.
- **Sizzle:** Rivet/chain state belongs to the Instrument Instance and
  continues through Note Off. It is reset only by explicit Reset or the
  instrument's own bounded decay/choke rules.
- **SF2:** v1 remains unchanged. A v2 adapter can retain shared read-only PCM
  assets and dispatch Note/Velocity/Parameter events to multiple voices in
  one Instance. Zone selection and sample voice allocation are Guest state;
  no v1 per-Note source is automatically migrated.

## Audio Input, Source, Effect, and Resonator

Source and Effect are scheduling/port roles, not different memory models.
V2 declares zero or more input ports and one or more output ports. A Source
has no audio input; an Effect has at least one audio input; a Resonator is an
Effect whose declared event/control input also excites persistent state.
Manifest and Project graph port declarations must match exactly.

Audio buffers are planar Q4.28 `i32`. Each input and output descriptor names a
port, channel count, layout, format, pointer, and exact byte length. Initially
support Mono and Stereo Left/Right layouts only. No implicit channel mapping
or downmix occurs: explicit Project channel-map nodes handle duplication,
selection, and gain. Silence is a valid input and must not cause a special
state reset.

The Project Graph remains a DAG. A plugin cannot create a graph edge or call
another plugin. Cycles and feedback are rejected during graph preflight. A
legal Resonator node receives its audio and event inputs for each block in the
same timeline, then produces output. Block order is the topological order of
the Project graph. Input/event offsets use the same frame origin.

The v2 contract does not expose the Host's files, Network, Clock, or random
source. All source audio, events, and Assets arrive through validated buffers
or descriptors.

## Latency, Tail, and range rendering

V2 may declare constant latency in the Manifest. If latency varies by static
parameter, the Host queries it after create and before audio processing; a
parameter change that changes latency during a render is rejected unless a
future capability defines a synchronized latency transition. Query results
are in integer sample frames.

Tail query distinguishes `finite(frames)`, `decaying/unknown`, and
`unbounded`. The Host never renders without a finite ceiling. For an unknown
or effectively infinite decay, the Project must provide an explicit maximum
tail or an `audio_pad`/render extent. Choke may shorten audible state but does
not alter the already allocated render extent. Plugin-reported tail is a
planning input, not permission to exceed the Project or Resource Profile
limit.

CY7c initial range behavior is deterministic replay from the Instrument
timeline origin through the requested range end, followed by an exact crop.
This reconstructs modal, pedal, and effect state for Exact Range and Node/
Stem output without a snapshot ABI. It can cost more than rendering only the
requested interval, so preflight accounts for the full pre-roll. Random-access
start is not supported. Optional snapshots can be designed later with a
versioned State Blob, size ceiling, Plugin/asset identity, and reset/failure
rules; a raw Guest memory dump is not a valid snapshot contract.

Cymbalium reports SAV/Hi-Hat causal latency of 12 frames and zero for other
paths in the referenced handoff. These values are supplied by a v2 query or
verified static Manifest metadata; the Host does not infer them from the
Plugin ID. Oversampling or internal delay is compensated only through the
declared latency behavior.

## Determinism, reproducibility, and cache

V2 is classified Impure by the Host initially, regardless of a Guest
reproducibility claim. No persistent renderer cache or snapshot cache stores
v2 output. Render-local compiled Module reuse remains safe because it shares
immutable compiled code only.

Each Project v2 Plugin Node supplies an explicit static `u64` Instance seed;
the Host passes it unchanged to Create. There is no implicit machine or
render-time entropy and no Project-global seed invented by the Host. A Plugin
may derive deterministic substreams from this seed and stable event sequence
or Note IDs, but must document its algorithm. The Plugin may not use OS
entropy.

Determinism requires:

- stable event expansion and `(frame, sequence)` order;
- no block-edge reset or block-size-dependent random draw;
- same parameters/assets/sample rate/seed and event schedule produce the same
  Q4.28 PCM on the same declared target/runtime;
- explicit reset restores the create-time state;
- a failure discards the Instance and all partially produced output.

The initial Host does not promise bit identity between different CPU targets,
Wasmtime versions, SIMD paths, or Plugin builds unless a later compatibility
profile explicitly establishes it. Module/Manifest/Asset hashes and Host
runtime identity belong in diagnostics and any future cache key.

## Resource policy and sandbox

Retain the v1 ceilings unless separately measured and approved: Core WASM,
no WASI, no ambient imports, Module at most 32 MiB, Manifest at most 64 KiB,
Guest linear Memory at most 64 MiB per Instance, one Guest Memory and bounded
tables, Process blocks at most 4096 frames, finite per-call Fuel and
project-scoped aggregate Fuel. V2 adds finite per-Instrument Fuel and total
event/Instance budgets; Reset cannot restore any budget.

V1's Note Fuel is not a suitable sole budget for persistent DSP. V2 accounts
for:

- per-export call Fuel (create, process, reset, query, destroy);
- cumulative per-Instrument Fuel and processed-frame count;
- cumulative Project Fuel, active Instance count, total event count, and
  process-call count;
- Guest Memory per Instance plus an aggregate Project Guest Memory ceiling;
- block/event/port/channel and output-frame limits.

Each Process call gets the existing finite v1 policy default of 10,000,000
Fuel (Host maximum 1,000,000,000) and also consumes non-replenishing
Instrument and Project budgets. Instrument cumulative default/max reuse the
v1 Note defaults/maxima (1,000,000,000,000 / 10,000,000,000,000); Project
cumulative default/max reuse 10,000,000,000,000 / 100,000,000,000,000. CY7c
may lower v2 defaults after measurement, but cannot raise these ceilings
without a separate Resource Policy decision. Event count, finite Project
frames, and a bounded number of Process calls stop a valid but excessive
render from making an unbounded number of cheap calls. Fuel is an instruction
budget, never a wall-clock guarantee. Strict wall-clock isolation remains
process isolation or a separately designed interrupt policy.

The v1 global one-Active-Instance gate is not reused unchanged for v2. A
persistent instrument must coexist with other explicitly selected graph
nodes. CY7c.2 replaces it with a bounded permit pool and aggregate Memory
accounting. The initial v2 ceiling is 16 active Instrument Instances and 256
MiB total Guest linear Memory per Project, in addition to 64 MiB per
Instance. The test plan must validate these ceilings on the synthetic
multi-instance Host; they do not relax v1. The Host serially processes blocks
initially, so simultaneous Instance means live state, not concurrent Guest
execution.

On any Trap, Fuel exhaustion, ABI violation, bad output, or Memory violation,
the Instance is poisoned. No further Guest cleanup/query/reset is attempted;
the Store is discarded. Other Instances and the render-local Module Cache
remain usable.

Structured diagnostics distinguish module compilation/verification, ABI
version/export rejection, authorization, Create, Process, Reset, Query,
Destroy, Fuel exhaustion, Memory limit, invalid pointer/length/event, and bad
output. They identify Plugin ID/version/Module hash, Graph Node, stage,
Instrument-relative block start/frame count, event frame/type/sequence when
available, and configured/consumed per-call, per-Instrument, and Project
budget. A trapped call reports only the reliable consumed Fuel exposed by
Wasmtime; it does not fabricate an exact instruction count beyond an
exhausted budget.

## Shared immutable Assets

Options considered:

| Design | Benefits | Costs / risks | Decision |
|---|---|---|---|
| Embed CMYM/CMYN/PCM in Module | Simple, offline, hash covered by Module; no Host Asset API | Larger WASM; data segments are copied into each Instance's linear Memory | Keep for small CY7c.1 fixtures and as compatibility fallback |
| Host Content-Addressed Asset Store and explicit descriptors | One verified Host copy can serve multiple instances; separate asset licensing/hash identity from DSP code | Needs a new Manifest/Project trust contract and bounded Host cache; Guest still needs bytes or a capability | Preferred scalable direction; no implicit file access |
| Host import that reads arbitrary paths | Convenient | Ambient I/O and broad attack surface | Rejected |
| Shared WASM linear memory | Could avoid copies | Weakens Instance isolation, complicates synchronization and Wasmtime policy | Rejected |

First asset-capable v2 may pass an allowlisted, SHA-256-verified Asset Blob to
`instrument_create` through a bounded Guest-memory descriptor and let the
Guest retain/copy it. Host-side source bytes may be shared, but each isolated
Guest Memory still owns its own copy. This is explicit, offline, and auditable;
it does not claim zero-copy Guest sharing. Asset license/provenance, maximum
bytes, and whether a bundle or Project pins each hash must be specified before
CY7c implements Asset delivery. No paths or URLs enter Guest memory.

## Stereo and channel layout

The v2 request format includes channel count/layout from its first version so
the ABI does not need a second structural rewrite. Initial implementation
supports one or two planar channels and explicit Mono or Stereo L/R layout.
Port count and each port's channel count are bounded and checked against the
Manifest. Samples are synchronized by one shared frame timeline; buffers are
not interleaved. Mono Plugins remain valid and need not synthesize Stereo.
More than two channels are rejected until a later ABI capability explicitly
defines layouts and Host mapping.

## Adopted and rejected alternatives

- **Adopt:** separate ABI v2 and Manifest v2; additive Project integration;
  node-owned persistent state; sample-offset event batches; no-import Core
  WASM; finite replay from frame zero for range correctness; render-local
  Module cache; no persistent output cache initially.
- **Reject:** changing v1 request sizes/semantics; making Plugin ID own one
  global mutable Instance; treating each Note as a new v2 Instance; opaque
  random-access range start without reconstructing state; unlimited tail or
  event dispatch; implicit Host file/network access; persistent mutable Guest
  memory shared across Instances.

## Implementation measurement gates

CY7c must demonstrate the 16-Instance and 256-MiB aggregate-memory ceilings,
per-call/Instrument/Project Fuel accounting, event and call caps, and Project
Format v2 node/schema in tests. It must report whether the proposed limits
cover Ride, Crash, Hi-Hat, and the expected concurrent Track count. A failed
measurement is a reason to revise v2 before release, not to relax ABI v1 or
the existing 64-MiB per-Instance and Module limits.
