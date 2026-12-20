# MP7c.3a — GM Instrument Pitch Curve: Synth Bass 1

Status: **Complete**
Baseline: `e9042cacbe6d96ed1c5c91f0cec4d12e4fe4d2ee`

## Delivered

GM Program 39 (Synth Bass 1) now supports the existing NoteField-frequency
Pitch Curve plan through MP7c.2b's controlled HarmonicStack renderer. The
existing 16 partials, rolloff, decay, Velocity scaling, internal Envelope,
and Waveshaper settings are retained. A constant frequency control dispatches
to the pre-existing fixed-frequency HarmonicStack path, preserving the
original Program 39 output byte-for-byte. Notes without a Pitch Curve and all
other GM Programs continue through their former paths.

The common GM preset API exposes Pitch Curve support and a controlled
frequency render entry point. Program 39 is currently the only supported GM
Instrument. A curved Note assigned to another Program fails with an explicit
diagnostic; it is not silently rendered at a fixed pitch.

The existing curve plan and effective-frequency Control are shared by
Validation, Resource Preflight, and Runtime rendering. Validation-only does
not render an audio buffer. Program 39 Pitch Curve Notes add their configured
16 partials per Voice frame to `harmonic_stack_partial_frames`; fixed and
non-curve GM paths keep their previous accounting. Source Cache keys include
the canonical hash of the effective frequency Control in addition to the
existing generation inputs. Equal curve conditions can reuse a Source,
different curve content cannot be accidentally joined, and existing Cache
capacity/fallback rules remain unchanged. The variable-frequency path is Pure.

Attack/Release, Instance, Repeat, Swing, and Transpose continue through the
existing Pitch Curve expansion and Envelope planning.

## Example

[`examples/authoring/gm_synth_bass_pitch_curve.json`](../examples/authoring/gm_synth_bass_pitch_curve.json)
is discoverable as `gm-synth-bass-pitch-curve`. It demonstrates rising and
falling bends, a paired Attack/Release Envelope, Repeat, Swing, Transpose,
and repeated source conditions suitable for Cache reuse.

On NixOS x86_64 with the Native Release CLI (`functone 0.1.0`), validation
reported 3 expanded Notes, 192,000 output frames at 48 kHz, 79,203 cumulative
Voice Graph Node Frames, and 1,267,248 estimated HarmonicStack partial-frames.
Validation reported `audio_rendered: false`. The rendered WAV was mono PCM24,
48 kHz, 192,000 frames. Its SHA-256 was
`94c53de8c3dd011bd225202a8b8e02bfbeb68689b70387669714cee7a02f958f`.
Analysis reported peak `0.6561257839` (-3.6603 dBFS), RMS `0.1690332652`
(-15.4406 dBFS), and DC offset `0.0000533789`. The example's resource plan is
within the standard Profile. The Release binary SHA-256 was
`fd66f823880266464c041f02295c13e6c1e1c6a87a2f0764689dea351d951454`.

## Verification

Environment: NixOS x86_64, Rust/Cargo 1.85.1, Native Release profile.

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed, including unit,
  integration, and doc tests.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --workspace --release --locked` — passed.
- The GM39 DSP tests verify that constant-control rendering matches the
  original renderer byte-for-byte, only Program 39 advertises support,
  unsupported programs reject the controlled entry point, and variable
  control is deterministic and changes the output. A Nyquist-boundary test
  checks the fixed partial selection behavior.
- CLI tests verify effective-control Cache reuse and separation by curve
  content. The Project integration test verifies validation without audio
  rendering, exact partial-frame accounting, deterministic repeated rendering,
  Exact Range equality with the corresponding Full Render crop, resource
  boundary behavior, invalid/Nyquist rejection, unsupported Program
  diagnostics, and (with `render-profiling`) Cache hit/miss behavior.
- The new example validated and rendered successfully; the integration
  coverage checks its standard-Profile resource plan. Its repeated rendering
  was deterministic.
- `wasm32-unknown-unknown`: workspace check and `functone-wasm` Release build
  passed. `wasm32-wasip1`: workspace check and `functone-wasm` Release build
  passed. Both Release `wasm-smoke.wasm` artifacts ran under Wasmtime.
- The AI5f canonical regression passed all four WAVs and all five Frequency
  of Blue Stems with matching SHA-256 and byte sizes. Manifest-declared Stem
  hashes and sizes matched the files. The generated Manifest JSON hash is
  informational and may vary with metadata.
- Existing MP7c.1 Sine, MP7c.2a four-waveform Oscillator, and MP7c.2b
  HarmonicStack example hashes were rerendered and matched their recorded
  hashes.
- `nix flake check` passed after staging the intended source/example set. One
  `x86_64-linux` check action ran; `aarch64-darwin`, `aarch64-linux`, and
  `x86_64-darwin` were omitted as incompatible systems. `nix build
  .#functone --no-link` also passed.

## Scope and next stage

Only Synth Bass 1 (GM Program 39) is enabled for GM Instrument Pitch Curves.
Other GM Programs remain explicitly unsupported for curved Notes. This stage
does not change the synthesis settings, fixed-frequency outputs, Resource
limits, Render Key or Cache contract. Evaluation of additional GM Programs is
left to a later stage using the compatibility, Resource, Cache, and
reproducibility evidence established here.
