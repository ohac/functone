# MP10c Completion — Selected Instrument Improvements

MP10c adds explicit `model_version: 2` synthesis for six selected GM
instruments using the existing `plucked_string()` source and existing model
version dispatch. Version 1 and omitted `model_version` continue through the
legacy renderer. Programs 27 and 28 retain their MP10b version 2 settings.
Project Format v1, Program numbering, MIDI import defaults, and preset count
are unchanged.

## Added models

| Program | Version 2 source settings | Existing preset processing retained |
|---:|---|---|
| 25 Acoustic Guitar (nylon) | decay 2.2 s, pick 0.24, brightness 0.28, amplitude 0.60 × velocity, seed 1025 | nylon string preset |
| 26 Acoustic Guitar (steel) | decay 3.8 s, pick 0.16, brightness 0.78, amplitude 0.60 × velocity, seed 1026 | steel string preset |
| 29 Electric Guitar (muted) | decay 0.30 s, pick 0.20, brightness 0.24, amplitude 0.78 × velocity, seed 1029 | 950 Hz low-pass and 120 μs pick transient |
| 33 Acoustic Bass | decay 2.6 s, pick 0.34, brightness 0.24, amplitude 0.76 × velocity, seed 1033 | 1.2 kHz low-pass and 65/125 Hz body-resonator bank |
| 34 Electric Bass (finger) | decay 2.8 s, pick 0.32, brightness 0.30, amplitude 0.74 × velocity, seed 1034 | 900 Hz low-pass |
| 35 Electric Bass (pick) | decay 2.6 s, pick 0.18, brightness 0.76, amplitude 0.66 × velocity, seed 1035 | 4.5 kHz low-pass and existing pick transient |

The version 2 parameter values are project-level synthesis choices, not
physical measurements. In particular, `decay_seconds` is not a guaranteed
measured T60. Program 33's body resonators, Program 34's low-pass, and Program
35's pick transient remain distinct from the new plucked-string excitation.
No fixed compression, chorus, reverb, or universal gain correction was added.

`supports_model_version()` and `render_with_model_version()` now agree on
support for Programs 25–29 and 33–35. Version 1 remains available for all
existing presets. Unsupported Program/version pairs are rejected rather than
falling back. The existing cache identity already includes the selected model
version. Project-render, preset-info and preset-preview paths cover the new
support range. An early delay-buffer ceiling rejects pathological dimensions
before allocation: `plucked_string()` permits at most 1,048,576 ring frames
(including interpolation guard frames). This bounds a single f64 delay line
to about 8 MiB before auxiliary working buffers; ordinary tested guitar and
bass registers remain below the limit. Extremely low fundamentals can be
rejected by this finite allocation boundary.

## Measurement

The deterministic harness and full CSV are in
[`benchmarks/mp10c`](../benchmarks/mp10c/README.md). It rendered all eight
Programs at 44.1/48/96 kHz, four program-appropriate pitches, four velocities
(0.25, 0.55, 0.85, 1.0), and 0.5 s. It measures preset and source-only paths;
all 1,536 rows passed three-repeat byte determinism checks.

For a compact preset summary, each row below gives the median RMS over that
Program's 48 version-2 cases, maximum sample peak over those cases, number of
samples at or beyond full scale, and Q4.28 endpoint count:

| Program | v1 median RMS (dBFS) | v2 median RMS (dBFS) | v2 max peak | v2 full-scale-or-beyond samples | v2 Q4.28 endpoints |
|---:|---:|---:|---:|---:|---:|
| 25 | -24.09 | -27.10 | 0.9867 | 0 | 0 |
| 26 | -21.96 | -24.08 | 0.9325 | 0 | 0 |
| 27 | -27.03 | -28.39 | 0.4298 | 0 | 0 |
| 28 | -24.79 | -24.66 | 1.0495 | 2 | 0 |
| 29 | -37.67 | -36.25 | 0.3924 | 0 | 0 |
| 33 | -22.63 | -23.39 | 0.5738 | 0 | 0 |
| 34 | -28.90 | -30.72 | 0.3506 | 0 | 0 |
| 35 | -22.08 | -24.20 | 0.7818 | 0 | 0 |

Program 28 is unchanged from MP10b and was not retuned to eliminate two
full-scale-or-beyond samples in this finite test grid. None of the six newly
added models produced Q4.28 endpoint samples or full-scale-or-beyond samples
in this grid. Values vary with pitch, velocity, rate, and preset processing;
these aggregate measurements do not establish quality, safe headroom for all
inputs, or a universal balance. The CSV retains per-case RMS, envelope-window,
pitch, harmonic-projection, and render-time results. No human listening rating
was conducted.

## Example and verification

[`gm_selected_instrument_models.json`](../examples/authoring/gm_selected_instrument_models.json)
is a small 48 kHz stereo guitar/bass arrangement containing the six new model
versions in paired sections. It is suitable for standard-profile validation
and rendering. Optional single-note phrases for all eight supported v2 models
are generated outside the repository with the benchmark harness; raw and
level-adjusted clips are separate outputs. Standard validation reported 72
expanded Notes, 576,000 output frames, six Renderers, and 4,608,000 planned
intermediate channel-frames. Two Release renders produced the same 12-second,
48 kHz stereo PCM24 WAV (SHA-256
`f9e4347589308357444a48262be220018cf2a0aa36c006dd794575bee6a2c884`,
3,456,044 bytes). This is a rendering measurement, not a memory or listening
result.

For this run, the harness wrote 32 local audition WAVs (one raw and one RMS-
adjusted eight-note phrase for each Program/version pair) to
`/tmp/mp10c-selected-instrument-audition/`. They are not repository inputs or
committed artifacts.

Tests assert deterministic dispatch, v1/default equality, rejection of
unsupported pairs, preview coverage, the public project's render dimensions,
and Voice Graph integration. The general GM source cache key differentiates
model versions; persistent sequence cache tests continue to exercise resolved
renderer identity. The ordinary DSP algorithms, Project schema, and existing
Programs 27/28 v2 configuration are unchanged.

## Compatibility and verification

The MP10b Program 27/28 comparison Project remains byte-identical at SHA-256
`026a46750ad88fcee53dae8eb6c98d99558dd0dd8521932b75792343b4ee3ffc` (384,000
frames, stereo PCM24). Existing canonical outputs also matched: the AI5f
canonical 4 WAV and five Stem WAV hashes/sizes passed the
`benchmarks/ai6b4a/run_canonical_regression.py` harness, including Manifest
entry hashes and byte sizes. The MP8b, MP8c, MP9a, MP9b and MP9c example hashes
matched their recorded values:

| Example | SHA-256 |
|---|---|
| MP8b | `ad1989f4414922837751c6a287069570fe8f27aad3350d4ff36b5f63c8349667` |
| MP8c | `7d0809761cc0cf4bcee68ebc6b685ea2a9395c897a7cd8d86769679671ff8f9c` |
| MP9a | `35204537ee9e43609a59f4775689eda4976f8cded6285e27c58aca196fd88efd` |
| MP9b | `247cb5fe1507362786c90cdf749535e920eb0fd1fa53384f1bbd244f386821f1` |
| MP9c | `5776766cc6e9054b918b48fc71c127eeb4eea3b25aa47f4bde59b917cc47d72a` |

Checks run in the NixOS development environment:

- `cargo fmt --all -- --check` and standalone MP10c harness formatting.
- `cargo test --workspace --locked` — passed, including 394 DSP tests,
  66 CLI unit tests, CLI integration tests, and the new public Project test.
- Strict workspace Clippy and strict MP10c harness Clippy — passed.
- Native Release CLI build — passed.
- `wasm32-unknown-unknown` and `wasm32-wasip1` checks and Release builds —
  passed; the Release Wasmtime smoke binary ran successfully.
- `nix flake check` and `nix build .#functone --no-link` — passed. The flake
  executed its `x86_64-linux` check; it omitted `aarch64-darwin`,
  `aarch64-linux`, and `x86_64-darwin` as incompatible systems.
- The MP10c public project was explicitly validated and rendered twice with
  the Release CLI. `presets info gm:025 --json` and a Program 33 v2 preview
  also succeeded. JSON and CSV structure, documentation links, and
  `git diff --check` were checked.

The first `nix flake check` attempt occurred before the new public example was
staged, so Nix's Git-based source snapshot omitted it and the compile-time
`include_str!` test failed. Staging that new example made it part of the
source input; the subsequent flake check passed. No source workaround or
example relocation was needed.

## Remaining limitations

This milestone does not establish that each new version is perceptually
preferable to the legacy version. The bass pick-position comb can alter
fundamental-to-harmonic balance, and low frequencies require longer delay
buffers; pathological delay allocation is explicitly bounded. Future effect
recipes belong to MP10d and must remain optional downstream processing.

MP10a, MP10b, and MP10c are Complete. MP10d (Instrument Effect Recipes) and
MP10e (Integration Review) are Not started; MP10 remains In progress. AI5d,
M5.1, and H.3 retain their prior Deferred/Incomplete status.
