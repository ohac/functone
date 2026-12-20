# MP7c.2b — Per-note Pitch Curve: HarmonicStack Integration

**Status:** Complete

**Baseline:** `04bcee7d3fa5ea81fbaad39e29c53e21f8e854c0`

MP7c.2b extends the MP7c.1/MP7c.2a NoteField-frequency Pitch Curve plan to
the existing HarmonicStack operation. For a varying fundamental, the DSP
integrates one fundamental phase trajectory and derives partial phase `k`
from `k` times that trajectory plus the common initial phase. Partial order,
rolloff, order-scaled decay, sum order, and final Q4.28 quantization follow the
existing HarmonicStack contract. The set of partials is selected once from the
maximum effective fundamental over the full Voice extent. A partial at or
above Nyquist at that maximum is omitted, including one exactly at Nyquist;
the selected set remains fixed through Release.

Constant-frequency controls call the existing fixed-frequency implementation
directly and preserve its byte output. Pitch-Curve Notes without a
NoteField-following HarmonicStack source, with unsupported Voice sources, or
with invalid/Nyquist fundamental values continue to be rejected. Sine,
Oscillator, and HarmonicStack may coexist in a supported Voice graph.
Validation-only lowering does not render audio. The existing conservative
`harmonic_stack_partial_frames` plan continues to count configured partials
across Voice frames, even when the variable-frequency renderer omits some
partials. Render identity, Source Cache, Timeline, and MIDI loss behavior
remain on their existing contracts.

## Example

[`examples/authoring/harmonic_stack_pitch_curve.json`](../examples/authoring/harmonic_stack_pitch_curve.json)
is discoverable as `harmonic-stack-pitch-curve`. It contains rising and falling
independent curves, a paired Attack/Release Envelope, and a fixed configured
partial budget.

On NixOS x86_64 with Functone 0.1.0, the Release CLI validated and rendered it
as mono PCM24 at 48 kHz, 96,000 frames (2 seconds). The render was non-silent;
sample peak was `0.3444002867`, RMS `0.1077695174`, integrated loudness
`-18.6711945563 LUFS`, and true peak `-8.9672603175 dBTP`. Two renders from the
same Project and conditions had SHA-256
`991dc8ac938d4cefd248f4234afdcc9f5227a39fdd9c64e40cd03514cd4bb061`.
Its conservative planned HarmonicStack work was 3,379,328 partial-frames.

## Verification

Environment: NixOS x86_64, Rust/Cargo 1.85.1, native Release profile. The
Release CLI SHA-256 was
`885d0e9979955a048afbc23f72e3e716ef3b266b0ab6b9abbe98019c1eaef2a6`.

- Workspace unit, integration, and doc tests passed with
  `nix develop -c cargo test --workspace --locked`.
- Strict Clippy passed with
  `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`.
- `cargo fmt --all -- --check` and Native Release build passed.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace checks and Release
  builds passed. Debug and Release `wasm-smoke.wasm` passed under Wasmtime for
  both targets.
- DSP tests cover byte-identical constant-control output, variable-frequency
  phase integration, initial phase, rolloff and decay, a partial set fixed
  across a Nyquist crossing, Nyquist-equal partial exclusion, and invalid
  frequencies.
- CLI tests cover validation without audio rendering, conservative resource
  planning and exact-boundary rejection, deterministic rendering, Full versus
  Exact Range PCM equality, Nyquist rejection, and a mixed Sine/Oscillator/
  HarmonicStack graph.
- The AI5f Release canonical regression passed all four WAV outputs and five
  Frequency of Blue Stems, including Manifest-declared WAV hashes and sizes.
  The Manifest JSON's own hash is informational because generated metadata
  varies.
- The MP7c.2a four-waveform Oscillator example was rendered with the Release
  CLI. Its `audio`, `square`, `sawtooth`, and `pulse` hashes remained
  respectively `0bceb9b355591f4d4809d1e9b86045b0ee5fd840f0447c2261c9bc40ccc0c9fc`,
  `e40ac931420d3da6437be5a973e060c613b706022e3786a4368f6e08022fe681`,
  `d5aaf83b1818f3d789e68eba77ff1931703be658c7fdf5f74a16529172f7e56e`, and
  `afbf9085dccfc3f4fffea51ac0f1e75c2c712fab342a37038544dcf25db7fbcf`.
- `nix flake check` passed after staging the intended files. One
  `x86_64-linux` check action ran; `aarch64-darwin`, `aarch64-linux`, and
  `x86_64-darwin` were omitted as incompatible systems. `nix build
  .#functone --no-link` also passed.

## Follow-up

GM Instrument frequency control remains separate MP7c.3 work. No band-limiting
was added. Source generation can depend on the full requested duration; this
feature does not add a cross-duration Prefix-equality guarantee.
