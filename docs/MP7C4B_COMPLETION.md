# MP7c.4b — Configurable FormantSynth

Status: **Complete**

Baseline: `7ee39e622b830e92032f3ef211d341854fbb62be`

## Delivered

The Early CLI now exposes the existing DSP `FormantSynth` as a typed
`formant_synth` Operation in ordinary Graphs and Sequence Renderer Voice
Graphs. Parameters include glottal frequency and amplitude, open quotient,
skew, frame count, Formant keyframes, and Vibrato settings. Keyframe
`at_frame` values use decimal-string frame counts; each typed Formant carries
frequency, bandwidth, and amplitude. The existing DSP interpolation remains
logarithmic for Formant frequency and linear for bandwidth and amplitude.

Sequence Voice Graphs allow NoteField/Parameter binding for `frequency_hz`,
`amplitude`, and `frames`. Formant keyframes remain Voice-start-relative typed
literals. MP7c.4a Note Pitch Curves drive glottal F0 without changing Formant
frequencies. An active Vibrato LFO combined with a Note Pitch Curve is
diagnosed. Existing Gate-following Attack/Release extent behavior is retained.

DSP parameter and keyframe validation is available without generating audio.
The finite `formant_frames` Resource budget counts rendered frames multiplied
by the Formant count; it is reported in validation and Resource Usage. Limits
are 32,000,000 for `standard` and 256,000,000 for `large`, with a bounded
512,000,000 override ceiling. Existing Resource budgets and Project behavior
remain unchanged for Projects that do not use this Operation.

## Examples

[`configurable_formant_synth.json`](../examples/authoring/configurable_formant_synth.json)
demonstrates an authored Formant set with several Voice-local vowel-like
snapshots. [`formant_synth_pitch_curve_voice.json`](../examples/authoring/formant_synth_pitch_curve_voice.json)
demonstrates a Sequence Voice Graph combining Formant transitions, a Note
Pitch Curve, and paired Attack/Release.

The Project lowering test constructs each of the five existing vowel preset
specifications as a direct `formant_synth` and verifies the lowered DSP spec
and generated PCM match the existing preset spec. Operation and Example
Discovery include the new Operation and both examples; `operations info`
reports Sequence Note binding support for the Operation. A temporary active
Vibrato plus Pitch Curve case was rejected with the documented diagnostic,
and a temporary formant frequency at Nyquist was rejected during preflight.

## Verification

Environment: NixOS x86_64, Rust/Cargo 1.85.1, Native Release profile.
Final Native Release CLI SHA-256: `4fe32ef734842693afdb727e2c0ab24c6b6f92605ee77302b34ca202350ea652`.

The standalone example was validated with audio rendering disabled, then
rendered as mono PCM24 at 48 kHz for 48,000 frames. Its WAV SHA-256 was
`ea8092725ba47a09cdcafe9088ef60600c147b65358861357891ceab79efee19`.
The same example was rendered again with the same hash. `analyze` completed
with spectral, loudness, and true-peak reporting. An Exact Range render of
frames 6,000–18,000 contained 12,000 frames and matched the corresponding
Full Render PCM crop byte-for-byte. These generated WAVs were kept under
`/tmp/mp7c4b`, outside the repository. Its standard-Profile preflight
reported 144,000 `formant_frames` for three Formants over 48,000 frames. The
exact budget boundary accepted 144,000 and a 143,999 override rejected with
`formant_frames requires 144000 (limit 143999)`. The Sequence Voice example
preflighted 1 Note, 50,401 Voice frames (48,000 Gate + 2,400 Release + the
zero Endpoint), and 151,203 Formant frames; its repeated WAV SHA-256 was
`bc09f5bf2ef81c83f5763f98f1b42a172499dd8b0991bb7b273ed542b407a75f`.
An Exact Range render of frames 4,800–38,400 matched the corresponding Full
Render crop byte-for-byte.

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed after updating
  existing fixed Operation/Example Discovery counts for the additive entries.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- Native Release build — passed.
- `wasm32-unknown-unknown` workspace check and Release build — passed.
- `wasm32-wasip1` workspace check and Release build — passed. The Release
  `wasm-smoke.wasm` also passed under Wasmtime (exit 0).
- The AI5f canonical regression harness rerendered the four reference WAVs
  and five Frequency of Blue Stems; all nine hashes and byte sizes matched.
  Each Manifest Stem hash and byte size matched its WAV. Manifest JSON itself
  differed informationally as expected from generated metadata.
- `nix flake check` passed with one executed `x86_64-linux` check action;
  incompatible Darwin and aarch64 systems were omitted. `nix build
  .#functone --no-link` passed.

## Scope

The existing five vowel presets, MIDI loss diagnostics, schema/discovery, and
authoring guidance are updated. This stage does not add a new synthesis model,
change Q4.28/DSP behavior, or change Render Key/Cache semantics. MP7c.4c will
assess whether per-Note Gate-relative Formant transitions are needed beyond
these Voice-local frame keyframes.
