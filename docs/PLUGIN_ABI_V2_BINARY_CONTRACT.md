# Functone Plugin ABI v2 — Binary Contract Proposal

This document defines the ABI v2 byte-level contract. CY7c.2a adds a separate
Production Host API for Manifest v2 Instrument execution. The restricted
Project Format v2 event-timeline subset uses this Host through Full Render,
Exact Range, Node Output, and Stem Render. ABI v1 layouts and exports remain
exactly as documented in
[`PLUGIN_ABI_V1.md`](PLUGIN_ABI_V1.md).

## Scalar, pointer, and record rules

- Guest target: `wasm32-unknown-unknown`, 32-bit unshared linear Memory.
- Byte order: little-endian for all integer fields and IEEE-754 `f64` bits.
- All records are fixed-width byte records; do not use Rust/C struct layout,
  implicit padding, host pointers, or `repr(C)` as the wire contract.
- Every pointer is an unsigned `u32` byte offset in the exported `memory`.
  Every span is validated with checked `ptr + len`, then against the current
  Memory size. Pointer 0 is allowed only where an explicitly empty span is
  allowed.
- Every multiplication/addition used to derive a byte length is checked in
  `u64`/`usize` before conversion to `u32`. Alignment is stated per field;
  record arrays are 8-byte aligned; audio planes are 4-byte aligned.
- Non-finite floats, invalid enums/flags, nonzero reserved bytes, and
  unsupported request versions/sizes are rejected.
- The Host bounds memory before copying or decoding a variable-count record.
  No record may direct the Host to read outside Guest Memory.

## Versioning and exports

`functone_abi_version() -> u32` returns `2`. ABI version and request version
are distinct. All v2 requests use request version `1` initially. Any
incompatible layout change increments the request version or ABI version; it
does not change the Plugin package version.

Required exports:

```text
memory
functone_abi_version() -> u32
functone_alloc(size:u32, align:u32) -> ptr:u32
functone_dealloc(ptr:u32, size:u32, align:u32) -> status:u32
functone_v2_instrument_create(request_ptr:u32, request_len:u32) -> handle:u32
functone_v2_process(request_ptr:u32, request_len:u32) -> status:u32
functone_v2_reset(request_ptr:u32, request_len:u32) -> status:u32
functone_v2_instrument_destroy(request_ptr:u32, request_len:u32) -> status:u32
```

`functone_v2_query(request_ptr:u32, request_len:u32) -> status:u32` is
optional. It is required only when Manifest v2 declares `state_query`,
`latency_query`, or `tail_query`. Imports remain forbidden in the first v2
Host. The Host builds a fresh bounded Store/Instance for every Instrument
Node; only `Module` is reusable.

All status-returning exports use the v1 status values where they retain the
same meaning: 0 success, 1 invalid request, 2 unsupported, 3 invalid handle,
4 invalid buffer/event, 5 resource limit, 6 Plugin error. Values outside this
set are Host errors. Create returns a nonzero handle on success and zero on
failure.

## Common Request Header — 16 bytes

| Offset | Width | Field | Rule |
|---:|---:|---|---|
| 0 | 4 | `abi_version` | exactly 2 |
| 4 | 4 | `request_version` | exactly 1 |
| 8 | 4 | `request_bytes` | exact size for this record |
| 12 | 4 | `flags` | zero in request version 1 |

The header is included at offset zero of each request, never pointed to by a
second header. Export `request_len` must equal `request_bytes`.

## Instrument Create Request — 64 bytes

| Offset | Width | Field |
|---:|---:|---|
| 0 | 16 | Common Header |
| 16 | 4 | `sample_rate_hz` |
| 20 | 4 | `maximum_block_frames` (1..=4096) |
| 24 | 4 | `channel_count` (1 or 2) |
| 28 | 4 | `channel_layout` (1=Mono, 2=Stereo L/R) |
| 32 | 8 | `instance_seed` |
| 40 | 4 | `parameter_table_ptr` |
| 44 | 4 | `parameter_count` (0..=64) |
| 48 | 4 | `asset_table_ptr` |
| 52 | 4 | `asset_count` |
| 56 | 8 | `reserved`, zero |

Static parameters reuse the v1 24-byte Parameter Entry and the existing
`f64`/`i64`/`bool`/UTF-8 validation rules. V2 static parameter tables are
owned by the Host for the complete Create call. Parameter Change events use
the stable Manifest ordinal; no string bytes are placed in an event.

### Asset Descriptor v2 — 32 bytes

| Offset | Width | Field |
|---:|---:|---|
| 0 | 4 | `asset_id_ptr` |
| 4 | 4 | `asset_id_len` (1..=64 UTF-8 bytes) |
| 8 | 4 | `sha256_ptr` |
| 12 | 4 | `sha256_len` (exactly 32 raw digest bytes) |
| 16 | 4 | `data_ptr` |
| 20 | 4 | `data_len` |
| 24 | 4 | `asset_kind` (Manifest-defined closed enum) |
| 28 | 4 | `flags`, zero in request version 1 |

Asset IDs are unique per request and hashes are verified by the Host before
Create. Data is an explicit bounded span in Guest Memory for this call; the
Guest must copy or parse what it retains before the Host deallocates temporary
upload spans. A zero `asset_count` requires a zero pointer. Aggregate Asset
bytes are bounded before allocation. This table does not grant path access.

Manifest v3 may declare the IDs, numeric kinds, formats, requiredness, byte
limits, and expected payload digests carried by this existing v2 Asset table.
Manifest v3 does not alter the 64-byte Create Request, 32-byte Asset
Descriptor, request version, or exports. The Host validates declared Asset
sets before Create; payload format parsing remains Guest-owned. See
[`PD1_STATIC_DATA_CONTRACT.md`](PD1_STATIC_DATA_CONTRACT.md).

## Process Request v2 — 64 bytes

| Offset | Width | Field |
|---:|---:|---|
| 0 | 16 | Common Header |
| 16 | 4 | `instrument_handle` |
| 20 | 8 | `block_start_frame` (Instrument-relative, contiguous) |
| 28 | 4 | `frame_count` (1..=4096) |
| 32 | 4 | `event_table_ptr` |
| 36 | 4 | `event_count` (0..=1024 per block; total is separately capped) |
| 40 | 4 | `input_buffer_table_ptr` |
| 44 | 4 | `input_port_count` |
| 48 | 4 | `output_buffer_table_ptr` |
| 52 | 4 | `output_port_count` |
| 56 | 8 | `reserved`, zero |

`block_start_frame` must equal the next expected frame. ABI v2 request version
1 does not permit gaps, overlaps, or random access. A render beginning at a
later Project range still replays the earlier timeline (see the design
document). All input/output ports have the same `frame_count` for one call.
Static Parameters are sent only during Create; dynamic changes use ordered
Parameter Change events.

## Event Record v2 — 48 bytes

| Offset | Width | Field | Rule |
|---:|---:|---|---|
| 0 | 4 | `sample_offset` | `0 <= offset < frame_count` |
| 4 | 2 | `event_type` | closed enum below |
| 6 | 2 | `flags` | zero in version 1 |
| 8 | 4 | `sequence` | explicit tie-breaker within the offset |
| 12 | 4 | `reserved` | zero |
| 16 | 8 | `note_id` | stable within this Instrument render |
| 24 | 8 | `payload0` | event-specific bits |
| 32 | 8 | `payload1` | event-specific bits |
| 40 | 8 | `payload2` | event-specific bits |

The Host sorts by `(sample_offset, sequence)` and rejects duplicate pairs.
At equal offset the Guest applies events in ascending sequence before
rendering the sample at that offset. Original JSON/map order is not a tie
breaker.

| Type | Value | Payload semantics |
|---|---:|---|
| Note On | 1 | `payload0=f64 frequency_hz`; `payload1=f64 velocity [0,1]`; `payload2=0` |
| Note Off | 2 | `note_id` identifies active note; payloads zero |
| Strike | 3 | `payload0=f64 intensity [0,1]`; `payload1/2` are Manifest-defined bounded articulation values |
| Choke | 4 | `payload0=u32 choke class` in low bits; others zero |
| Pedal | 5 | `payload0=f64 normalized position [0,1]`; `payload1=u64 ramp_frames` (0=step, otherwise linear ramp to the value over this many frames, allowed to cross blocks); payload2=0 |
| Control Change | 6 | `payload0=u32 control ordinal`; `payload1=f64 value`; `payload2=0` |
| Parameter Change | 7 | low `u32(payload0)=parameter ordinal`, high `u32(payload0)=type tag`; `payload1` contains f64/i64/bool bits; payload2 zero |
| All Notes Off | 8 | all payloads zero; release every active Note ID at this offset while preserving unrelated resonator tail |
| Reset | 9 | all payloads zero; semantics equal Reset export at this offset |

Parameter Change types are f64=1, i64=2, bool=3. String values are static
only. Each event kind has a schema-defined finite/range check. Note On must
have a nonzero Note ID not already active; Note Off must identify an active
ID unless the Manifest explicitly declares idempotent release behavior.

## Buffer Descriptor v2 — 24 bytes

| Offset | Width | Field |
|---:|---:|---|
| 0 | 4 | `port_ordinal` |
| 4 | 4 | `channel_count` (1 or 2) |
| 8 | 4 | `channel_layout` (1=Mono, 2=Stereo L/R) |
| 12 | 4 | `sample_format` (1=planar signed Q4.28 i32 LE) |
| 16 | 4 | `data_ptr` |
| 20 | 4 | `data_len_bytes`, exactly `frame_count * channel_count * 4` |

Channel planes are contiguous, each `frame_count` samples, with channel 0
first. The Host validates port ordinal, declared channel/layout, uniqueness,
expected port count, pointer alignment, checked byte-count multiplication,
and the full Guest-memory span. Audio is never interleaved. Output values
must satisfy the v2 Q4.28 contract; invalid output/status invalidates the
Instance and the output file is not published.

CY7c.6c.1 uses this existing descriptor unchanged for direct Host Stereo
processing. Mono is `(channel_count=1, channel_layout=1)`; Stereo L/R is
`(2,2)`. Create and Process preserve this selection for one persistent
Instance. Instrument has no input and one matching output; Effect/Resonator
have one input and one output of the same selected layout. The Host does not
convert channel counts. Legacy Mono Host methods still negotiate Mono, while
layout-aware methods explicitly opt into Stereo. Project v2 and standalone
CLI rendering remain Mono until later milestones.

## Reset and Destroy Requests — 24 bytes each

| Offset | Width | Reset | Destroy |
|---:|---:|---|---|
| 0 | 16 | Common Header | Common Header |
| 16 | 4 | `instrument_handle` | `instrument_handle` |
| 20 | 4 | `flags`, zero | `flags`, zero |

Reset preserves static parameters/assets and returns every mutable state and
PRNG stream to post-Create state **and resets the Instrument clock to frame 0**.
By contrast, a Reset event clears mutable DSP/PRNG state at its event offset
but preserves the monotonically advancing Instrument frame clock. It does not
replenish Host Fuel, frame, event, or Project budgets. Destroy invalidates the
handle exactly once.

## Optional Query Request / Result

Query Request is 32 bytes: Common Header (16), handle `u32` at 16, query kind
`u32` at 20, result pointer `u32` at 24, result capacity `u32` at 28. The
Host initializes the output span and validates it before and after the call.
Query Result v1 is 32 bytes: Common Header (16), echoed kind `u32` at 16,
result type `u32` at 20, `value0:u64` at 24. Kinds are 1=state summary,
2=latency frames, 3=tail. Tail result type is 1=finite frames, 2=unknown
decay, 3=unbounded; a non-finite tail reports no frame count. State summary
is a Plugin-defined bounded integer field only when the Manifest declares its
meaning. Queries are read-only, bounded and Fuel-metered.

## Errors, memory safety, and limits

Before any read, the Host validates request size/version, table count ceiling,
array multiplication, all offsets/lengths/alignments, and checked output
lengths against 32-bit Guest Memory. The Host also rejects aliasing that would
make an output span overlap request/event/input spans unless a future
capability defines in-place processing. The Guest repeats validation and
never trusts Host pointers.

The request layout does not change existing v1 limits: Module 32 MiB,
Manifest 64 KiB, 64 MiB Guest Memory per Instance, one table up to 10,000
elements, no imports/WASI, and at most 4096 frames per Process call. Initial
v2 additions are at most 16 active Instances per Project, 256 MiB aggregate
linear Memory, 1024 events per block, 1,000,000 total events per Project,
1,000,000 Process calls per Project, at most 8 input and 8 output ports per
Instance, and 16 MiB of explicitly supplied Asset bytes per Instance. The
Project Resource Profile may impose lower ceilings. Per-call Fuel defaults to
10,000,000 and is capped at 1,000,000,000; cumulative Instrument Fuel defaults
to 1,000,000,000,000 and is capped at 10,000,000,000,000; cumulative Project
Fuel defaults to 10,000,000,000,000 and is capped at 100,000,000,000,000.
These are ceilings, not an entitlement for every Project. Aggregate Memory,
frame, call, event, port, and Asset accounting must be enforced before work
exceeds the selected Resource Profile. Measurements may justify lowering v2
defaults; raising these ceilings needs a separate Resource Policy decision.

## Export call and ownership contract

Every Guest call has a fresh finite per-call Fuel budget plus non-replenishing
Instrument and Project budgets. Host-owned request, event, parameter,
descriptor, and audio spans are allocated in Guest Memory for the call and
released only after a successful export. If an export traps or returns an
invalid result, the Store is poisoned and discarded; Host makes no later
dealloc/query/reset/destroy call into it. The verified compiled Module remains
independent and reusable.

Create and every event/process call are bounded; Destroy is also Fuel-limited.
The Host can serialize all live Instrument calls initially. This avoids
reentrancy and concurrent Guest memory access while permitting many
state-isolated instances. No wall-clock deadline is implied by Fuel.

### Lifecycle accounting addition (CY7c.6a.2)

Host Fuel usage partitions calls into Create, Process, Reset Export, Destroy,
Allocation/Deallocation, and Other. Reset Event has no independent Export and
is included in Process. Instantiate/start and ABI/version checks are metered
Guest work categorized as Other; Wasmtime Module compilation and host-only
validation are not Guest Fuel. After each call, including a trap, the Host
records the Wasmtime consumed delta once before propagating its status. A
poisoned Instance is never called for cleanup.

For each call, effective Fuel is the minimum of configured per-call budget,
remaining cumulative Instrument budget, and remaining cumulative Project
budget. The stable v2 budget key is the Project Instrument Node ID so
recreation cannot replenish its budget; distinct Nodes have independent
Instrument counters. The Project ledger is shared by all Plugin Instances in
the same render operation. Equal limiting budgets are diagnosed in the order
per-call, per-Instrument, then per-Project. Reset does not replenish any
counter. ABI v1 retains its Note-lifetime interpretation of `per-note`.

On a v2 Process Fuel exhaustion, diagnostics report the Process block's start
frame and count when known. A Guest trap does not identify the exact sample
within that block, so no intra-block position is inferred. These additions
change Host reporting only; ABI v2 binary records and Manifest schema do not
change.
