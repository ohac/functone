# CY7c.5b — Project v2 Audio Graph Integration

## Result

Project Format v2 can now connect an inputless mono Instrument Node to a
Manifest v2 Effect or Resonator Node through an explicit `audio_connections`
edge. The Project renderer routes planar mono Q4.28 buffers through the
existing CY7c.5a Production Host API. The Plugin ABI and Project Format v1
were not changed.

## Project contract

- `plugin_audio` Nodes declare Plugin ID, Version, Module SHA-256, seed, and
  static parameters. They do not contain external paths or commands.
- Each `plugin_audio` Node has exactly one explicit mono input connection.
- Instrument output port is `audio`; Effect / Resonator input and output ports
  are `input` and `output`.
- A source may fan out. Audio fan-in is rejected. `outputs[].nodes` are the
  explicit terminal render roots; this subset has no separate Audio Output
  Node or Output edge. An Output can sum multiple final Nodes.
- Audio edges must form a DAG. Missing Nodes, wrong ports, cycles, duplicate
  Node IDs, absent inputs, and multiple inputs are rejected before Guest DSP.
- Node Output needs `--node ID --port output` for an audio-processing Node.
- Current Project v2 audio Nodes receive an empty Event batch. Event Producer
  connections to audio-processing Nodes are deferred; no implicit control
  routing is performed.

The existing Bundle resolution path verifies explicit or installed Bundle
identity, ABI/Manifest, Module Hash, capabilities, parameters, Module
structure, and resources. An explicit Bundle identity mismatch is an error.
Validation checks structure without executing Guest DSP.

## Scheduling and outputs

For each render target, the scheduler computes its upstream dependency closure,
then processes every required Node in deterministic topological order. A Node
is evaluated once per target render, and its block output is passed directly
to downstream Nodes. Every target gets fresh Instrument/Plugin state. Full
Render, Exact Range, Node Output, and Stem use the same scheduler. Exact Range
reconstructs the dependency state from frame zero through the range end before
cropping. Persistent Plugin rendering remains Impure and bypasses persistent
Sequence Renderer Cache.

Process blocks remain at most 4096 frames and respect all selected Manifest
limits. Aggregate Guest Memory reservation remains capped at 256 MiB; selected
Plugin Node count, Process calls, Project Frames, Fuel, and output size retain
their existing finite limits. Failure occurs before WAV publication. Before
Guest Create, host audio-buffer accounting checks the retained capture buffer
plus one current block per scheduled Node and one temporary output-mix block
against the selected Resource Profile's `intermediate_channel_frames`.

## Supported and deferred

Supported: mono Q4.28, one explicit input edge per Effect / Resonator, DAG
scheduling, source fan-out, deterministic output selection and mixing,
explicit/installed Bundle authorization, and Full/Exact/Node/Stem execution.

Deferred: external audio input, Stereo execution, audio fan-in, Event Producer
connections to audio-processing Nodes, Cymbalium adapter wiring, automatic
latency/tail negotiation, and real-time execution. No ABI v1 behavior or v1
Project parsing/rendering was changed.

## Verification

- Project v2 unit tests: 10 passed with `plugin-wasmtime` enabled and 10 passed
  with the feature disabled. The disabled build parses the graph but refuses
  Plugin execution.
- `cargo test --workspace --features functone-cli/plugin-wasmtime`: passed.
- `cargo test --workspace --no-default-features`: passed.
- Strict Clippy (`--workspace --all-targets`, with and without
  `functone-cli/plugin-wasmtime`): passed.
- `cargo fmt --all --check`: passed.
- Native Release builds with and without `plugin-wasmtime`: passed.
- Workspace `wasm32-unknown-unknown` and `wasm32-wasip1` Check/Release builds:
  passed with Plugin execution disabled, preserving the portable target path.
- `nix build .#functone .#functone-tiny --no-link`: passed; `nix flake check`
  passed on `x86_64-linux`.
- `scripts/test-cy7c2b-smoke.sh` (in `nix develop`): passed. It checks the
  existing persistent Instrument flows and the new real Wasmtime audio edge.
  Two Nodes using the same compiled Effect Module were chained after one
  Instrument. Their Instances were independent. The final 96,000-frame PCM24
  WAV hash was `5d6e1d56c7a50a2fab7ebdc605c37c19eb6ecfa3eea45ac70986aa9d2cc6587a`
  on repeat render; it equaled Node Output and the final Stem. Its Exact Range
  PCM equaled the corresponding Full Render slice. The upstream Instrument
  Stem equaled the direct Instrument render. The intermediate Effect hash was
  `8ccf7e0890f06c37c72f17030aa6d1a3cdd8f8428fccd0eeaae8d1cb53c2d31a`, which
  differs from both source and final chained output. The final run reported
  three Instances, 72 Process calls, 20 MiB reserved Guest Memory, two Module
  Cache misses (one per distinct Module), and 84,412,439 Fuel consumed. A Fuel
  failure preserved a pre-existing output file.
  The fixture now also covers one Instrument fanning out to two independent
  Effects selected by one Output. It reports 3 Instances and 72 Process calls
  across 24 blocks, demonstrating that the shared source runs once per block;
  repeated fan-out renders are byte-identical.
  Fan-out Exact Range matches the Full Render crop, and each fan-out Node
  Output matches its corresponding Stem. A 512-frame Manifest cap produces
  the same fan-out WAV as the 4096-frame cap. A reduced profile limit is
  rejected by Validate and Render before publication, preserving a sentinel
  output.
- AI5f canonical regression: all 9 canonical WAV/Stem artifacts matched their
  expected hashes and sizes. The run also recorded 7 workflow phases and
  16 derived artifacts; generated report is `/tmp/cy7c5b-ai5f-canonical.json`.
- `nix flake check`: passed on `x86_64-linux`; the check reports
  `aarch64-linux`, `aarch64-darwin`, and `x86_64-darwin` as incompatible and
  omitted.

The integration fixture uses only the tracked CY7c.1 Resonator and CY7c.5a
Audio Probe Bundle. It includes no external sound source, piano source, or
independent Plugin Bundle. Cymbalium CY7c.5c commit
`190b8bfe8c74f92ace11db0098734e7f0f460b9e` was reported as local by the
requester, but its repository and Bundle were unavailable here. Real
Cymbalium external-excitation integration remains pending.
