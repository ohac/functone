# MP7c.1 Completion: Per-note Pitch Curve — Sine Integration

Status: **Complete**
Baseline: `df0ef1ce237b3b737f9a21b3bb180d0a89e4cd3f`

## Delivered

- The Early CLI Sequence Composition Project Reader accepts an optional Note
  `pitch_curve` containing 1–256 points. `at_gate_fraction` is a rational
  string in `[0,1]`; the first point is zero and later points are strictly
  increasing. `ratio` is finite and positive.
- Each point is mapped against the expanded effective Gate frame count with
  the existing ties-to-even rule. Colliding frame positions, non-finite or
  non-positive frequencies, and keyed frequencies at or above Nyquist are
  rejected before rendering.
- The supported voice is a Voice Graph with a Sine `frequency_hz` connected
  to the resolved Note Field `frequency_hz`. Tuning and Instance Transpose
  resolve the base frequency first; each curve ratio multiplies it. The
  existing Controlled Sine accumulates phase continuously, linearly
  interpolates between points, and holds the last ratio through the Gate and
  Voice Release. Notes without a curve retain the existing Sine path.
- Curve data follows Instance, Repeat, Swing, and Transpose expansion and is
  planned once for Validation/Preflight, rendering, and Timeline reporting.
  Unsupported or fixed-frequency Voice graphs, GM Instruments, and GM
  Percussion are rejected rather than silently rendered at a fixed pitch.
- MIDI Export uses the existing loss-reporting and `--allow-lossy` path.
  The curve is not represented in Standard MIDI.
- Added the discoverable `sine-pitch-curve` example and documented its
  constraints in the [AI Authoring Guide](AI_AUTHORING_GUIDE.md),
  [Quickstart](AI_QUICKSTART.md), and [Early CLI reference](EARLY_CLI.md).

## Verification

- New integration coverage checks deterministic repeated rendering, curve
  dependent output, exact-range PCM equality to the matching Full Render crop,
  invalid fractions/ratios, post-rounding point collisions, unsupported
  fixed-frequency voices, GM Percussion rejection, Timeline offsets and
  transpose, and MIDI loss opt-in.
- The runnable example validated under `standard`: 48 kHz, 9 expanded Notes,
  maximum Gate polyphony 3, 288,000 output frames, 231,609 Voice Graph Node Frames, and 288,000
  intermediate channel frames. Full render was mono PCM24. Two renders had
  SHA-256 `4f1ca95cd22ffaf0c158e23fe07a6513ae0594896caed298b01c96d6536b553f`.
  Sample Peak was −6.1069 dBFS and RMS was −19.5302 dBFS. Two different
  curves overlap in time and are retained independently after Swing expansion.
- The example includes a bend/vibrato curve, a paired Attack/Release Envelope,
  a second steady Note, a tempo change, repeated swung Instances, and a
  transposed Instance.
- AI5f canonical regression was run with
  `benchmarks/ai6b4a/run_canonical_regression.py` using the new Release CLI.
  All four canonical WAVs and five Stem WAVs matched their recorded SHA-256
  and byte sizes. Every Stem Manifest entry matched its corresponding WAV
  hash and byte size. The Manifest JSON hash differed from the historical
  informational value, while its required Stem set and artifact references
  were consistent.
- Passed: `cargo fmt --all -- --check`; `cargo test --workspace --locked`;
  strict workspace Clippy; Release workspace build; tests and strict Clippy
  with `render-profiling`; portable `wasm32-unknown-unknown` check and Release
  build; `wasm32-wasip1` Release smoke build and Wasmtime run; `nix flake
  check`; and `nix build .#functone --no-link`.
- Nix flake check completed successfully with one check action. The flake
  omitted `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` as incompatible
  systems. The first Nix check attempt failed because the new embedded example
  was not yet staged in the flake source; after staging the example, the same
  check passed.
- The native Release CLI used for the canonical/example checks was
  `target/release/functone`, version `0.1.0`, SHA-256
  `b1c94858aa595e0925adcdc7ad40254391d3275bc650d9c16e28dad6bd915afa`.

## Scope and next stage

The integration applies to NoteField-frequency Sine Voice graphs only. It
does not change GM synthesis or the source-generation contract. Oscillator
support should be a separate proposal after its waveform phase and frequency
semantics are checked against continuous control. GM Instrument support needs
representative source/cache compatibility and reproducibility measurements;
GM Percussion is not a frequency-bearing source for this curve design.

No Resource limits, numeric contracts, Render Key/Cache contracts, or
Production DSP algorithms outside the controlled-Sine integration were
changed. Manual listening and independent AI authoring were not required for
this milestone.
