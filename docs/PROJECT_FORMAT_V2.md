# Project Format v2 — Stateful Instrument Subset

CY7c.2b adds a separate, strict `format_version: 2` reader for finite event
projects. It does not alter the Project v1 parser, model, or renderer. Unknown
versions, unknown fields, duplicate object fields, wrong types, unsupported
node kinds, and unsupported ports fail validation.

## Supported graph

The current subset has an integer-frame `event_producer` and an
`plugin_instrument`. An explicit `events` connection joins one Producer to one
Instrument. A Producer may feed multiple Instruments; each Instrument gets an
independent persistent ABI v2 Instance. An Instrument accepts exactly one
Producer for now. Audio outputs can select and sum Instrument nodes. No graph
cycles can be formed by this subset because it has no audio-output-to-input
edges. Other node/operation types and port names are rejected.

The event order key is `(absolute_frame, sequence)`. Duplicate keys are
rejected. Events are sorted before validation and then delivered at their
block-relative sample offsets. At a block boundary, an event is delivered at
offset zero of the next block. The current render block is at most 4096 frames
and is further reduced to the smallest selected Manifest block limit.

Supported events are `note_on`, `note_off`, `strike`, `choke`, `all_notes_off`,
and `reset`. `note_on` registers a nonzero Note ID; `strike` excites the
instrument. `note_off` removes a registered Note ID but does not ask the
Instrument to discard its tail. `choke` currently supports class zero. Reset
clears Guest DSP state while preserving the continuous Process clock. Events
must be within `output_frames` and declared in the Plugin Manifest.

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
Process, and Destroy consumption; top-level Fuel is the Project total.

## Bounds and unsupported features

- Project JSON: at most 16 MiB.
- Nodes: at most 16 total; Instrument instances: at most 16.
- Event Producers: at most 16; total Events: at most 100,000.
- Outputs: at most 16; output frame count also follows the selected Resource Profile.
- Guest Memory uses Manifest reservation; aggregate reservation is at most 256 MiB.
- Maximum block: 4096 frames and no more than each Manifest permits.
- Project Process calls: at most 1,000,000.
- Fuel uses the finite ABI v2 per-call, per-Instrument, and per-Project policy.
- Runtime is inputless, mono Q4.28 Instrument only.

Preview Range, audio-input/effect/resonator execution, stereo output, automatic
tail extension, multiple Producers merged into one Instrument, and Event
Automation are not supported. No ABI v1 Project can implicitly activate ABI v2.
