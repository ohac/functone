# MP7c.4a — Formant Vowel Pitch Curve Integration

Status: **Complete**. This milestone adds per-note pitch curves to the five
existing formant vowel source presets while retaining their preset formant
settings. Additional GM Program support remains deferred; optional Formant
parameter authoring and transitions between vowel presets are candidates for
MP7c.4b and MP7c.4c.

## Behavior

- `formant_vowel_a`, `formant_vowel_i`, `formant_vowel_u`,
  `formant_vowel_e`, and `formant_vowel_o` advertise Pitch Curve support.
- A curve changes the Rosenberg glottal fundamental frequency only. Formant
  center frequencies, bandwidths, and gains remain those of the selected
  preset. Phase advances continuously across curve points, and the final
  ratio is held through Release.
- A constant frequency Control uses the existing fixed-frequency synthesis
  path, preserving its PCM output. A variable curve with an active Vibrato LFO
  is rejected because a composition rule is not defined yet.
- Pitch Curve rendering remains Pure. The existing Envelope and Resource
  planning paths apply; no new Resource limit or render-key contract was added.
- Other Source Presets retain the unsupported-Pitch-Curve diagnostic.

## Example

[`examples/authoring/formant_vowel_pitch_curves.json`](../examples/authoring/formant_vowel_pitch_curves.json)
contains all five vowels, rising and falling bends, a multi-point vibrato-like
curve, paired Attack/Release Envelopes, and an Instance with Repeat, Swing, and
Transpose. Its five-voice Mix Matrix uses a small per-input coefficient to
leave headroom for the existing vowel preset output level.

Validated with the Release CLI (`functone 0.1.0`) using the `standard`
Profile: 48 kHz mono PCM24, 168,000 frames (3.5 s), 6 expanded Notes,
840,000 renderer output frames, 94,406 cumulative Voice Graph node frames,
and 1,008,000 intermediate channel frames. Validate did not render audio.
Two Full Renders produced the same WAV SHA-256:

```text
6aa6103daa2cf74b4e35edfcec57ad1d7184dda95ec7d76f1b11ab96ed841446
```

Measured PCM statistics: sample peak -21.9382 dBFS, RMS -32.1960 dBFS;
separate WAV analysis measured -30.4172 LUFS and -21.9131 dBTP. These are
example measurements, not quality targets. Exact Range `[12000, 156000)`
matched the corresponding Full Render crop byte-for-byte. The same example
rendered deterministically on repeated runs.

## Verification

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- Native workspace Release build — passed.
- `wasm32-unknown-unknown` workspace check and `functone-wasm` Release build —
  passed; Wasmtime smoke passed.
- `wasm32-wasip1` workspace check and `functone-wasm` Release build — passed;
  Wasmtime smoke passed.
- AI5f canonical regression using `benchmarks/ai6b4a/run_canonical_regression.py`
  and the Release CLI — all four canonical WAVs and five Stem WAVs matched.
  Stem Manifest-declared WAV hashes and byte sizes matched the corresponding
  artifacts. The Manifest JSON hash is informational and differed from the
  canonical stored file hash, as reported by the harness.
- Five fixed-Control vs legacy Formant output tests and Sequence integration
  tests passed, including deterministic render, Full/Exact Range crop identity,
  and unsupported-preset/Nyquist rejection.
- Existing Sine, Oscillator (four outputs), HarmonicStack, and GM Program 39
  Pitch Curve examples were rerendered with their prior documented hashes:
  `4f1ca95cd22ffaf0c158e23fe07a6513ae0594896caed298b01c96d6536b553f`,
  `0bceb9b355591f4d4809d1e9b86045b0ee5fd840f0447c2261c9bc40ccc0c9fc`,
  `e40ac931420d3da6437be5a973e060c613b706022e3786a4368f6e08022fe681`,
  `d5aaf83b1818f3d789e68eba77ff1931703be658c7fdf5f74a16529172f7e56e`,
  `afbf9085dccfc3f4fffea51ac0f1e75c2c712fab342a37038544dcf25db7fbcf`,
  `991dc8ac938d4cefd248f4234afdcc9f5227a39fdd9c64e40cd03514cd4bb061`,
  and `94c53de8c3dd011bd225202a8b8e02bfbeb68689b70387669714cee7a02f958f`.

Nix `flake check` and `nix build .#functone --no-link` are recorded after the
final source and documentation state is checked.
