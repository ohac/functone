# MP9b — Diphthong Authoring Completion

**Status:** Complete. MP9a remains Complete; MP9c is Not started and MP9 is
In progress.

## Implementation

`functone presets formant-curve` generates a JSON array that can be copied
directly to an existing Sequence Note's `formant_curve` property:

```sh
functone presets formant-curve \
  --from source:ipa_vowel_script_a \
  --to source:ipa_vowel_small_i \
  --transition-start 2/3 --transition-end 1/1 --json
```

The two required IDs must be entries in the shared 13-entry IPA Source Preset
catalog. Fractions use the Project's strict Rational parser and exact
comparison; no floating-point conversion is used for range checks. Defaults
are `2/3` and `1/1`. The contract is
`0 <= transition-start < transition-end <= 1`.

The generated curve contains the start vowel at `0/1`, a repeated start
snapshot at transition start unless that is zero, and the end vowel at
transition end. The second snapshot is therefore held from the requested end
through the remainder of Gate and Release under the existing Formant Curve
contract. A same-vowel pair is accepted. Shared catalog data supplies all F1–F3
centers, bandwidths, and relative amplitudes; the CLI does not maintain a
second vowel table. Successful `--json` output is only the JSON array and does
not create or modify a file or Project. Omitting `--json`, malformed or
out-of-range fractions, duplicate or missing options, unknown IDs, and
non-IPA Source Presets are rejected.

The helper makes no promise that a particular Gate duration is renderable.
Frame conversion, ties-to-even placement, same-frame collision checks,
`formant_frames` planning, and Resource limits remain the responsibility of
the normal Project Validator and Preflight. Existing Formant interpolation is
unchanged: centers logarithmic, bandwidths and amplitudes linear, final
snapshot held through Release. A Note Curve is supported only when its Voice
Graph contains exactly one explicit `formant_synth` Source.

## Example

[`examples/authoring/ipa_diphthong_formant_curves.json`](../examples/authoring/ipa_diphthong_formant_curves.json)
contains five sequential Notes in one FormantSynth Voice Graph:

| Approximation | Start preset | End preset |
|---|---|---|
| `/aɪ/` | `ipa_vowel_script_a` | `ipa_vowel_small_i` |
| `/aʊ/` | `ipa_vowel_script_a` | `ipa_vowel_upsilon` |
| `/ɔɪ/` | `ipa_vowel_open_o` | `ipa_vowel_small_i` |
| `/eɪ/` | `ipa_vowel_e` | `ipa_vowel_small_i` |
| `/oʊ/` | `ipa_vowel_o` | `ipa_vowel_upsilon` |

The Notes use the same three-F1/F2/F3 design data and default two-thirds-to-end
transition. The first Note combines a Pitch Curve; the Renderer has a short
Attack and Release. These are synthesis approximations built from static
catalog endpoints, not complete language, dialect, or speaker-specific
diphthong models. No automatic amplitude correction is applied.

## Verification and measurements

- Unit coverage checks every ordered pair in the 13-entry catalog (169
  combinations, including same-vowel pairs), deterministic output, shared
  catalog values, default fractions, normalized fractions, and zero-start
  behavior.
- CLI tests cover JSON-only output, repeated output equality, malformed and
  invalid fraction ranges, non-IPA and unknown IDs, a missing `--json`, and a
  duplicate option.
- The five-Note Project validates with `standard`: 5 expanded Notes,
  120,000 output frames at 48 kHz, one mono Renderer, and 351,015 planned
  `formant_frames` (below the standard limit of 32,000,000). This is a plan,
  not a measured memory figure.
- Full render is deterministic; PCM24 output is 120,000 frames. The first
  captured debug-build render was 360,044 bytes, SHA-256
  `247cb5fe1507362786c90cdf749535e920eb0fd1fa53384f1bbd244f386821f1`.
  Render statistics for that file: sample peak −8.98 dBFS, RMS −21.19 dBFS,
  0 full-scale samples. This is a digital measurement, not a listening claim.
- Replacing the example's first manually written Note curve with the exact
  generator output produces byte-identical WAV. An Exact Range render of
  frames 12,000–108,000 matches the corresponding Full Render PCM slice.
- `benchmarks/mp9b/analyze_diphthongs.py` and
  [`diphthong_measurements.csv`](../benchmarks/mp9b/diphthong_measurements.csv)
  record before-transition, transition, and Release-held-final 80/50 ms
  measurements for all five Notes (48 kHz, decoded Q4.28, FFT size 2048,
  hop 1024). The measured spectral centroid and strongest FFT bins change
  across windows for the five fixtures. Those bins are output harmonics and
  are not treated as direct Formant-center measurements. Peak/RMS and full
  scale counts are included. No naturalness or recognition claim is made.

The analyzer can be rerun against a newly rendered file:

```sh
functone project validate examples/authoring/ipa_diphthong_formant_curves.json --profile standard --json
functone project render examples/authoring/ipa_diphthong_formant_curves.json --profile standard --stats --json -o /tmp/ipa-diphthongs.wav
python3 benchmarks/mp9b/analyze_diphthongs.py ./result/bin/functone /tmp/ipa-diphthongs.wav
```

The reference CSV was captured from the debug CLI before the final full-suite
verification; its conditions and procedure are explicit. The Release CLI
rendered the same Project to the same 360,044-byte file and SHA-256.

Final verification on NixOS x86_64, locked workspace inputs:

- `cargo fmt --all -- --check`, full `cargo test --workspace --locked`,
  strict all-target Workspace Clippy, and Native CLI Release build — passed.
- Workspace `wasm32-unknown-unknown` check and Release build — passed.
- Workspace `wasm32-wasip1` check and Release build — passed; the Release
  `wasm-smoke.wasm` also ran under Wasmtime (exit 0).
- `nix flake check` — passed with one runnable check action; it omitted
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin`.
- `nix build .#functone --no-link` — passed.
- The current Release CLI (`sha256 9c1b1f98e46b00e551909bf44a71787e8ee1df34d80df34cbeccc5f46369d032`)
  reproduced the Frequency of Blue Full, Exact Range and Preview WAVs with
  the AI5f hashes and byte sizes. The AI5f workflow harness also confirmed
  the Jazz restoration and all five original Stem hashes. The Afterglow
  canonical hash remains covered by the AI5f recorded result; its temporary
  source Project is not present in this public checkout, so it could not be
  rerendered in this pass.
- MP9a, MP8b and MP8c public example hashes matched their recorded values.
- JSON syntax, relative Markdown links, `git diff --check`, and staged diff
  checks passed.

## Compatibility and scope

No Project field, DSP algorithm, Formant interpolation, Source Preset, or
existing Japanese vowel behavior was changed. The helper only generates the
already supported Note JSON. MP9a's 13 IPA Source Presets and five legacy
Japanese vowel Presets remain in the catalog; the total preset count stays
215. MP7 and MP8 contracts remain unchanged.

No consonants, coarticulation, automatic phoneme-to-lyrics conversion,
speaker models, MIDI Formant Curve output, or automatic gain compensation are
implemented. MP9c remains Not started.
