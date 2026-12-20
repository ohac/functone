# MP7c.2a — Per-note Pitch Curve: Basic Oscillator Integration

Status: Complete

## Scope and behavior

The existing NoteField-following `pitch_curve` plan now supports the basic
`oscillator` Voice operation for Triangle, Square, Sawtooth, and Pulse. Each
sample uses the existing integer phase increment conversion for the current
controlled frequency, and the phase accumulator advances continuously across
curve points. Fixed-frequency Oscillator projects continue through the
existing operation path.

The controlled path reuses the existing oscillator phase initialization,
waveform equations, Q4.28 amplitude multiplication, and Pulse Duty conversion.
It requires finite positive frequencies below Nyquist that are representable
by the phase accumulator. Invalid controls fail; fixed-frequency or otherwise
unsupported Voice sources are not substituted silently. Pitch-curve validation
checks the supported NoteField-frequency Sine/Oscillator Voice graph without
rendering an audio buffer. The implementation remains Pure. No band-limiting
or anti-aliasing was added, so discontinuous waveforms retain their existing
band-unlimited behavior.

## Example

`examples/authoring/oscillator_pitch_curves.json` is a runnable 48 kHz example
with four selectable Graph Outputs (`audio`, `square`, `sawtooth`, `pulse`).
It includes overlapping Notes with independent curves, a paired
Attack/Release Envelope, Repeat, Swing, Transpose, and a Tempo Map. Discovery:

```sh
functone examples show oscillator-pitch-curves
functone project validate examples/authoring/oscillator_pitch_curves.json --json
functone project render examples/authoring/oscillator_pitch_curves.json -o /tmp/oscillator-pitch-curves.wav --output audio
```

The other Graph Outputs can be selected with `--output square`, `sawtooth`, or
`pulse`.

## Verification

- DSP unit tests compare constant-frequency Control output to the existing
  fixed Oscillator byte-for-byte for all four waveforms.
- DSP tests cover rising and falling frequency, zero and non-zero initial
  phase, continuous phase at keyed boundaries, Pulse Duty, and invalid or
  unrepresentable frequency controls.
- CLI integration tests cover all four waveforms, deterministic repeated
  rendering, Full versus Exact Range PCM equality, Nyquist and phase-resolution
  rejection, and a mixed Sine/Oscillator Voice graph.
- The example is included in the discoverable example catalog and is
  validated/rendered by the workspace example integration tests.
- Existing fixed-frequency Oscillator rendering remains on the unchanged
  project lowering path; AI5f canonical hashes are checked separately below.

Verification on NixOS x86_64 with Rust/Cargo 1.85.1:

- `nix develop -c cargo test --workspace --locked` — passed (all workspace
  unit, integration, vector and doc tests, including the four-waveform and
  mixed Voice graph cases).
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --workspace --release --locked` — passed.
- `cargo check` and Release build passed for both `wasm32-unknown-unknown`
  and `wasm32-wasip1`; Debug and Release `wasm-smoke.wasm` ran under Wasmtime.
- `nix flake check` — passed; one x86_64-linux check action ran. The check
  omitted `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin`.
- `nix build .#functone --no-link` — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` using the Release CLI — all
  four canonical WAVs and five Frequency of Blue Stems matched their expected
  SHA-256 and byte sizes; Manifest-to-WAV Hash and size checks passed. The
  Manifest JSON's own Hash remains informational because it contains generated
  metadata.
- Release CLI `examples show oscillator-pitch-curves`, `project validate`,
  and renders of `audio`, `square`, `sawtooth`, and `pulse` — passed. All four
  WAVs were 48 kHz PCM24 mono, 288,000 frames (6 seconds), and their SHA-256
  values were respectively `0bceb9b355591f4d4809d1e9b86045b0ee5fd840f0447c2261c9bc40ccc0c9fc`,
  `e40ac931420d3da6437be5a973e060c613b706022e3786a4368f6e08022fe681`,
  `d5aaf83b1818f3d789e68eba77ff1931703be658c7fdf5f74a16529172f7e56e`, and
  `afbf9085dccfc3f4fffea51ac0f1e75c2c712fab342a37038544dcf25db7fbcf`.
- Release CLI SHA-256: `18854d6adfe4e4646dcd62814fd72172051a0d11c6534476e272742ef2b05718`.
- `cargo fmt --all -- --check`, JSON parsing, Markdown relative-link checks,
  and `git diff --check` passed.

The MP7c.1 Sine pitch-curve behavior and its existing completion evidence are
retained unchanged.

## Follow-up source integration proposals

- **HarmonicStack:** consider extending the NoteField frequency control to the
  base frequency used to derive all partials, keeping harmonic ratios stable.
  A follow-up should specify whether a single shared phase trajectory or
  independent partial phases are authoritative, validate all partials against
  Nyquist and the phase increment range, and test Cache identity, Resource
  planning, and range rendering. This needs a separate design and test stage.
- **GM Instrument:** evaluate source-specific controlled-frequency APIs rather
  than applying a post-render pitch shift. GM voices may have preset-specific
  partials, envelopes, noise and generated-frame dependencies. A proposal
  should first identify which instruments can support a common curve without
  changing existing source output, then test source Cache keys, Resource
  accounting, reproducibility and musical semantics. No GM Instrument support
  is included here.

Both proposals are deferred; neither is an implementation commitment.
