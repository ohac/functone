# MP7e.1 — MIDI Sustain Pedal Import

Status: **Complete**

MP7e.1 adds opt-in CC64 Sustain Pedal duration handling to
`functone project import-midi`. It reuses the existing SMF Format 0/1 parser,
Project Note duration/gate fields, Validator, Resource Preflight, and Sequence
Renderer. No pedal event type or pedal-specific DSP was added. MP7e and the
wider MP7 roadmap remain in progress.

## Behavior

Use `--sustain` independently or together with `--gm`. Values 64–127 turn the
pedal on, values 0–63 turn it off, and all channels start off. An opted-in
detailed Import API exposes each FIFO-paired Note's physical Note Off tick and
event order without changing the existing Import API return types. The CLI
orders Note Off and CC64 events by absolute tick, track index, then
track-local event order. Format 1 pedal state is shared per channel across
tracks. A physical Note Off while the pedal is on waits until pedal-off; a
pedal-off does not terminate a key that is still physically held. Program
assignment continues to use the state at Note On. In `--gm` mode, Channel 10
percussion is excluded from sustain.

The resulting endpoint is represented as the existing rational Note duration
and gate, so Sequence length and normal Resource Preflight include the
extension. The Project cannot preserve physical Note Off and pedal-held
endpoint separately. This is duration extension through the existing GM voice,
not acoustic damper modeling, sympathetic resonance, or half-pedaling. A
nonzero MIDI Port is rejected with `--sustain`, because this implementation
assumes one shared channel-state space. A file ending with the pedal on and
released Notes still pending is rejected. Other controllers, including All
Sound Off, Reset All Controllers, and All Notes Off, remain unsupported and
diagnosed separately from an applied CC64. The command's JSON summary adds
`sustain_applied` and `sustain_extended_notes` only when the option is present.

## Fixtures and checks

Public Format 0 and 1 fixtures are
[`sustain_format0.mid`](../examples/midi/sustain_format0.mid) and
[`sustain_format1.mid`](../examples/midi/sustain_format1.mid). They exercise
the CC64 threshold, cross-track ordering, per-channel state, duplicate-key
FIFO pairing, Program Change, Tempo Map, and Channel 10 handling. The CLI test
also checks an unreleased pedal refusal, nonzero MIDI Port refusal, an output
Resource limit refusal, generated Project validation, deterministic repeated
JSON and WAV output, and the case where pedal-off occurs while a key is still
held.

The existing no-option MP6a/MP6b integration tests retain their expected
Project and WAV SHA-256 values and diagnostics. MIDI Export and the canonical
AI5f WAV/Stem regression are verified separately in the completion report.

See the [MIDI Import guide](MIDI_IMPORT.md) for invocation examples, limits,
and the documented loss of the original physical Note Off endpoint.

## Verification record

Completed with Rust 1.85.1 in the repository Nix development shell.

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed. This includes the new Format
  0/1 sustain integration test and existing MP6a/MP6b import, MIDI Export,
  Sequence Renderer, and Project tests. Existing no-sustain MP6 import tests
  continue to assert their canonical Project and WAV hashes.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- `cargo build --workspace --release --locked` — passed.
- WASM `wasm32-unknown-unknown` check and Release build of the portable
  workspace crates — passed.
- WASI `wasm32-wasip1` check and Release `wasm-smoke` build — passed;
  `wasmtime target/wasm32-wasip1/release/wasm-smoke.wasm` — passed.
- `nix flake check` — passed with one executed check action on
  `x86_64-linux`; `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` were
  omitted as incompatible systems. `nix build .#functone --no-link` — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` against the Release CLI —
  all four canonical WAVs and five Frequency of Blue Stems matched SHA-256 and
  file size. Stem Manifest entries matched their corresponding WAV hashes and
  sizes. The Manifest JSON itself had an informational hash/size difference;
  it was not an audio regression.
- All 13 JSON files under `examples/authoring/` passed Release CLI Validate
  and Render; generated WAVs were kept under `/tmp`.
- Release CLI `project import-midi --help` and machine-readable Capabilities
  were inspected and report the `--sustain` option.

The Release CLI used for the final canonical run was version 0.1.0 with
SHA-256 `7931fe883dcc7720f6ac51181d4780a571320e7d87cb3263e5ef3c38a6fd25c7`.
The new fixture hashes are `95dd6339cf02e50fec50af4dea38909786dc870c5030b8337d1aadbe30d5edea`
for Format 0 and `0f76125debc410343399c173601c2e4fb6e98ad3630e9028a09dab9348758c2e`
for Format 1.
