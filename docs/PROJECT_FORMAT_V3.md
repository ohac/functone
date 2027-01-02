# Project Format v3 — Current Engine Wire Contract

Project v3 is the sole current stateful Engine Project format. It is a strict,
frame-addressed UTF-8 JSON document that describes bounded Plugin and Audio
Graph execution. It is not the high-level music-authoring model; an SDK may
lower Notes, Beats, Tempo Maps, Tracks, and Arrangements into this format.

Project v1 remains temporarily accepted by its legacy non-Plugin path until
AA3c.2. Project v2, missing/malformed versions, and unknown versions are
rejected. No version fallback or implicit conversion is performed. The
historical Project v2 details remain in [`PROJECT_FORMAT_V2.md`](PROJECT_FORMAT_V2.md).

## Root and strict parsing

The root has `format_version: 3`, `settings`, `nodes`, `connections`,
`outputs`, and optional `audio_connections` and `data_bindings`. The existing
wire shape is unchanged by AA3c.1. Unknown fields, duplicate keys, wrong JSON
types, missing required fields, invalid IDs, and out-of-range values are
rejected. The bounded input is at most 16 MiB. Version probing and strict v3
parsing use the same acquired byte buffer; the root is parsed directly as the
Project v3 model without an intermediate Project v2 model.

`settings` declares an integer `sample_rate` and positive integer
`output_frames`. Engine time and every event position use integer sample
frames. Project sample rate is 8,000–384,000 Hz. The render extent is explicit;
Plugin tails do not extend it automatically.

## Node and graph model

- `event_producer` owns a finite event array.
- `plugin_instrument` names a Manifest v3 / ABI v2 Instrument identity, seed,
  and static Parameters.
- `plugin_audio` names a Manifest v3 / ABI v2 Effect or Resonator and static
  Parameters.
- `connections` are typed Event Producer-to-Instrument edges.
- `audio_connections` are typed Audio edges.
- `outputs[].nodes` declares ordered render roots.

Node and output IDs are unique. References and ports must exist. Each
Instrument has one Event input; each Audio Plugin has one Audio input. Audio
connections form a DAG, support fan-out, and do not implicitly mix or convert
channels. Port shape is resolved from the authenticated Manifest. Mono and
Stereo L/R planar Q4.28 are supported where the Manifest and Host agree.

Events are ordered by `(absolute_frame, sequence)`; duplicate pairs are
rejected. Event frames must be inside the declared extent. Note ID lifecycle,
event type capability, payload, and per-block count are checked before Guest
execution. A block-boundary event is sent at offset zero in the next block.
Persistent state is reconstructed from frame zero for Exact Range.

## Static Parameters and Data

Static Parameter types are `i64`, `f64`, `bool`, and `string`, validated
against the authenticated Manifest v3 declaration, including defaults,
requiredness, range, maximum string length, and `allowed_values`.
`data_bindings` uses the PD2 contract: inline UTF-8, canonical Base64,
authorized local files, or Manifest-declared Bundle files. Manifest owns
asset ID, kind, format, media type, and byte limits. Content is bounded,
hashed, resolved/pinned before Create, and passed unchanged through the ABI v2
Create Asset table. A present zero-byte asset is distinct from missing data.

## Validation and execution boundaries

Project validation performs bounded parse, graph/event semantic validation,
Bundle and Module authentication/structure checks, Asset resolution and hash
checks, and Resource Preflight. It does not call Guest Create, Process, or
other DSP exports. Full/Repeat, Node, Stem, and Exact Range share the Project
v3 scheduler. Failure remains atomic: failed renders do not publish partial
WAVs or replace existing destinations.

Limits remain finite: 16 Plugin Nodes, 16 Event Producers, 100,000 events,
16 outputs, 64 static bindings, 16 MiB aggregate Create Assets, 12 MiB inline
encoded data, 64 MiB transient Create-data estimate, and the existing
Resource Profile limits for frames, buffers, Guest Memory, Fuel, and output
bytes. Checked arithmetic is used for resource estimates. No limit was raised
for the direct-model change.

The CLI currently owns this strict Project parser and scheduler. AA4 remains
responsible for deciding and stabilizing the Portable Public Validator API;
AA3c.1 does not move types between crates or claim browser Plugin execution.
