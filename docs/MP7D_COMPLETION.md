# MP7d Per-note Amplitude Curve Completion

Status: Complete. MP7 remains in progress.

Baseline: `88d501d54c6a25621c969756eee44c7f9bae2eb0`.

## Implemented behavior

Sequence Notes may contain an optional `amplitude_curve` with 1–256 points.
Each point has a Pitch Curve-compatible rational `at_gate_fraction` and a
finite, nonnegative `gain`. The first fraction is zero, later fractions must
increase strictly, and all fractions are at most one. Positions are mapped
from the expanded Note Gate to frames with ties-to-even; a collision after
frame quantization is rejected. Gain is linearly interpolated and its final
value is held during Release.

Gain uses the existing `ControlGain` linear-multiplier contract. There is no
project-level maximum; values greater than one are valid. A non-finite sample
product is rejected by the existing processing path. The curve is independent
of Note amplitude, GM Velocity, Pitch Curve, Formant Curve, and Attack/Release.
It is applied in Voice-local frames after the existing Voice Envelope, before
Pan and Sequence Mix. It does not alter Gate, Voice extent, or Release. Notes
without a curve retain the previous processing path. A unity curve is PCM
identical to the same Note without a curve.

The feature applies to regular Sequence Voice Renderers, including Sine,
FormantSynth and GM Instrument sources. Sample Sequence Renderers are outside
this milestone. Expanded Instances, repeats, swing, and transposition retain
the authored Note curve. Timeline inspection reports the effective curve;
Semantic Edit preserves the field when editing other Note properties; MIDI
Export reports the existing lossy-conversion diagnostic unless loss is allowed.

## Resource accounting

The additional Voice-sized output is charged per expanded curve-bearing Note
to the existing `intermediate_channel_frames` estimate as
`voice_frames * renderer_output_channels`. Arithmetic is checked. Existing
limits are unchanged. Curve-free Notes incur no extra planned output or
runtime curve processing.

## Example

[`examples/authoring/per_note_amplitude_curve.json`](../examples/authoring/per_note_amplitude_curve.json)
demonstrates individual crescendo and diminuendo curves, including zero gain,
with GM Electric Piano, a Sine Voice without an Attack/Release Envelope,
stereo Pan, Pitch Curve, Formant Curve, and paired Attack/Release.

## Verification

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed, including the
  amplitude curve render, validation, semantic edit preservation, MIDI-loss,
  timeline, and exact-range coverage.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --workspace --release --locked` — passed.
  The tested native Release CLI SHA-256 was
  `47ec210711908fcbc8b26d63ea5cbaf13e92f0c97dfdb914c80ccf0c23b3d52d`.
- `wasm32-unknown-unknown` Workspace check and Release build — passed.
- `wasm32-wasip1` Workspace check and Release build — passed. The Release
  `wasm-smoke.wasm` ran under Wasmtime with exit 0; the WASI CLI also printed
  `functone 0.1.0` under Wasmtime.
- `nix flake check` — passed with one check action on `x86_64-linux`.
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` were omitted as
  incompatible with this host.
- `nix build .#functone --no-link` — passed using the staged source tree.
- Release CLI `examples list`, `examples show`, and `project validate` for the
  new example — passed. `project validate --json` reported 9 expanded Notes,
  162,000 output frames, and 1,261,812 planned `intermediate_channel_frames`
  under `standard` (limit 16,000,000); validation did not render audio.
- Two Release CLI Full Renders of the new example were byte-identical:
  48 kHz, stereo PCM24, 162,000 frames, 1,296,044 bytes, SHA-256
  `0ac375b0f1fa31a75607a07555dd89a97fb9606cebd02c67e489295f9c509f00`.
- `benchmarks/ai6b4a/run_canonical_regression.py` with the Release CLI — all
  four AI5f canonical WAVs and five Frequency of Blue Stem WAVs matched their
  SHA-256 and byte sizes. Each Manifest-declared Stem WAV hash and size
  matched its file. The generated Manifest JSON hash/size differed
  informationally because it contains generated metadata.
- MP7c Pitch/Formant examples retained their prior hashes. The four selectable
  Oscillator outputs matched `0bceb9b355591f4d4809d1e9b86045b0ee5fd840f0447c2261c9bc40ccc0c9fc`,
  `e40ac931420d3da6437be5a973e060c613b706022e3786a4368f6e08022fe681`,
  `d5aaf83b1818f3d789e68eba77ff1931703be658c7fdf5f74a16529172f7e56e`, and
  `afbf9085dccfc3f4fffea51ac0f1e75c2c712fab342a37038544dcf25db7fbcf`.
  The Sine, HarmonicStack, GM Synth Bass, vowel, FormantSynth Voice, and
  per-Note Formant examples matched respectively
  `4f1ca95cd22ffaf0c158e23fe07a6513ae0594896caed298b01c96d6536b553f`,
  `991dc8ac938d4cefd248f4234afdcc9f5227a39fdd9c64e40cd03514cd4bb061`,
  `94c53de8c3dd011bd225202a8b8e02bfbeb68689b70387669714cee7a02f958f`,
  `6aa6103daa2cf74b4e35edfcec57ad1d7184dda95ec7d76f1b11ab96ed841446`,
  `bc09f5bf2ef81c83f5763f98f1b42a172499dd8b0991bb7b273ed542b407a75f`, and
  `313d9bc45c2053eaf95429fa11d1b91e0b3cee31f1ee498b009f32990ed65371`.
- `git diff --check` and the staged diff check — passed.

Human listening was not required for this milestone.
