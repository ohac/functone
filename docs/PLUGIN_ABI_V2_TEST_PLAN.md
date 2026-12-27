# Functone Plugin ABI v2 — Test Plan

This plan accompanies the CY7b.2 design. It is not a report of tests already
run. CY7c must keep the existing ABI v1 and AI5f fixtures as regression
baselines.

## Test layers

### Portable ABI and SDK

- Golden byte vectors for every request, event, buffer descriptor, status,
  query result, and Asset descriptor; encode/decode in Rust and an independent
  small Guest implementation.
- Reject ABI/request version mismatch, wrong exact length, nonzero reserved
  fields, unknown flags/types/events, invalid enums, and integer overflow.
- Fuzz pointer/length/count/alignment combinations, including `u32::MAX`,
  zero-length spans, offset wrap, event-table multiplication overflow,
  output-size overflow, and spans crossing the current Memory boundary.
- Validate duplicate parameter IDs, duplicate event `(offset, sequence)`
  pairs, Note ID reuse, Note Off of unknown IDs, invalid floats, and malformed
  UTF-8 static parameters.
- Confirm SDK portable crates remain `#![forbid(unsafe_code)]`; any WASM
  export/allocator unsafe boundary is isolated in the Guest adapter crate and
  documented.

### Host lifecycle, identity, and security

- Existing v1 Sine, parameter-sine, and SF2 bundles run without modification.
- v2 Manifest/ABI mismatch is rejected before Create; v1 parser does not
  reinterpret v2 fields.
- Module, Manifest, and Asset hash mismatch are independently rejected.
- Core WASM imports, WASI, missing exports, excessive tables, excessive
  initial/grown Memory, malformed Port declarations, and unsupported
  capabilities are rejected.
- Same Module yields one compiled Module per render while two Instrument
  Nodes receive separate Stores, memories, handles, event clocks, seeds,
  parameter state, and DSP state.
- Project identity or static parameter changes cannot hit an authorization
  result from another node; Module reuse only shares immutable code.
- A trapped, invalid, or Fuel-exhausted Instance receives no more Guest calls;
  a second independent Instance still works and the render-local Module
  remains valid.
- Existing explicit bundle authorization and PM5 hash verification remain
  required. Validation and Preflight must not call Create, Process, Reset, or
  DSP Query.

### Event and DSP behavior

- One continuous Instance receives two Ride strikes while the first response
  rings; the second excitation adds to the existing modal state.
- Crash receives overlapping Strike events with nonlinear state interaction.
- Hi-Hat receives continuous Pedal values, Pedal Chick, Stick Strike,
  Open-to-Closed choke, and post-choke tail in one Instance.
- Sizzle state continues over Note Off and resets only through documented
  decay/choke/reset behavior.
- Test Note On/Off, Strike, Choke, Pedal, Control/Parameter Change, All Notes
  Off, and Reset, including several distinct event kinds at one sample offset.
- Different event order at the same frame produces a different result only
  where the explicit `sequence` order differs; duplicate order keys fail.
- Event at offset 0, final valid offset, and an event exactly on a block
  boundary land on the documented sample frame.
- A reset followed by the same event schedule yields the same PCM and state
  summary as a fresh Instance.

### Block partition and determinism

Render the same Project schedule using fixed block partitions including 1,
64, 512, 2048, and 4096 frames, plus partitions split immediately before,
at, and after every event. Compare complete planar Q4.28 output bit-for-bit.
Repeat with the same seed/parameters/assets, then vary each independently and
confirm the appropriate identity/output change.

Test silence blocks between events, empty event tables, simultaneous voices,
long tails, and process calls at the maximum block size. No random draw or
Envelope transition may depend on how many Process calls occurred.

### Project ranges, Graph outputs, and failure publication

- Full render repeated twice has the same hash on the same target/runtime.
- Exact Range equals the corresponding crop from a full render after replay
  from frame zero.
- Node Output and Stem use the same persistent state/event stream and match
  the corresponding full-render PCM slice.
- Render output is not created/replaced on validation, Create, Process,
  Query, Memory, Fuel, Trap, invalid-output, or Destroy failure.
- A range that ends before a later event does not deliver that event; an
  event before range start still affects replayed state.
- Tail query is bounded, explicit Project extent wins unless automatic
  extension is explicitly enabled, and Resource Profile ceilings are never
  exceeded.

### Audio Input, ports, latency, and assets

- Mono/Stereo L/R planar inputs, silence, multiple ports, and sample-accurate
  event/audio alignment.
- Port mismatch and implicit channel conversion are rejected; explicit
  Project channel mapping is exercised separately.
- Audio feedback cycles fail Graph validation before Guest execution.
- Constant/queried latency compensation is measured with an impulse; Exact
  Range/Node/Stem outputs retain the compensated timeline.
- Finite, unknown-decay, unbounded, and choke-shortened tail reports obey
  Project frame and Resource Profile ceilings.
- Shared Host Asset source bytes with different isolated Guest copies; verify
  hashes, license/provenance identity, per-Instance Memory accounting, and
  failure cleanup.

### Resource and Fuel

- Per-call, per-Instrument, and Project Fuel exhaustion are independently
  triggered and diagnosed; repeated Reset cannot replenish any budget.
- Event count, process-call count, active Instance count, per-instance Memory,
  aggregate Memory, Asset bytes, output frames, and Port limits reject before
  excessive allocation or Guest execution whenever they are knowable.
- Measure Fuel by export and by processed frames/events for synthetic source,
  a resonator, and audio-input effect fixtures. Distinguish Fuel from wall
  time and report Module compile/Instance create timing separately.
- The v1 Host limits and direct `plugin test` behavior remain unchanged.

## Cymbalium and existing compatibility baselines

Use Cymbalium commit `ad505ae` and the documented CY7a adapter/fixtures without
modifying that repository. Port or build the adapter as an ABI v2 test Guest
outside production Functone changes, then compare Ride, Crash, Hi-Hat and
Plate behavior. Required scenario coverage:

- Ride: two overlapping strikes on one Instrument instance.
- Crash: repeated strikes with pre-existing ring state.
- Hi-Hat: pedal trajectory, chick, strike, and choke.
- Sizzle: sustained rivet state across later strikes and Note Off.
- Existing v1 CY7a project/bundle WAV hashes unchanged.
- Functone AI5f canonical four WAVs/five Stems retain their hashes/sizes.

Record Native reference error, PCM/Q4.28 hashes, peak/RMS, cents or spectral
metrics as applicable, per-call and cumulative Fuel, Module compile count,
Instance creation, render time, and Peak RSS. Audio quality conclusions must
be separate from numerical/ABI correctness and require listening evidence.

## Completion gate

CY7c.1 cannot pass until the portable vectors, synthetic stateful Guest,
multiple-strike persistence, and partition invariance pass. CY7c.2 cannot pass
until Project integration, bounded multi-instance resource accounting,
failure isolation, Exact Range, Node/Stem and v1 regressions pass. Later
milestones must pass the domain-specific tests above. Any untested platform,
fuel case, or external Asset path is reported as unverified, not passed.
