# MP9c — Multilingual Vowel Integration Review

**Status:** Complete. MP9a, MP9b, MP9c, and MP9 are Complete.

## Integration review

The shared IPA catalog remains 13 entries. The existing five Japanese vowel
Source Preset IDs and PCM behavior are unchanged; `presets list --json`
reports 215 total Presets. `presets info source:<ipa-id> --json` exposes the IPA
symbol, F1–F3 centers, shared bandwidths and relative amplitudes, and reference
basis. MP9b's generator still resolves both endpoints from that same catalog,
uses exact Project Rationals for its bounds, emits only the existing Note
`formant_curve` JSON array, and does not edit a Project.

The MP9b ordered-pair test now checks every one of the 169 combinations against
the complete expected structure: three points at `0/1`, `2/3`, and `1/1`, each
with all F1–F3 centers, bandwidths, and relative amplitudes from the common
catalog. Deterministic output is also compared. CLI integration and Project
validation exercise the generated form in the existing reader. Existing
log-frequency center interpolation, linear bandwidth/amplitude interpolation,
the final snapshot through Release, Note envelope behavior, and the
`formant_frames` Preflight contract are unchanged.

## Musical example

[`ipa_vocalise_formant_arrangement.json`](../examples/authoring/ipa_vocalise_formant_arrangement.json)
is an original 100 BPM, 12-beat phrase repeated twice. One Configurable
FormantSynth Voice Graph plays static IPA targets `/ɪ ə e u ɑ i ɔ/` and five
within-Note transition approximations `/aɪ aʊ ɔɪ eɪ oʊ/`. Selected Notes add
Pitch Curves and crescendo/diminuendo Amplitude Curves. A separate quiet GM
Electric Piano chord layer accompanies it. The combined stereo signal is
explicitly padded by 144,000 frames before the `stereo_fdn_reverb_chamber`
Effect Preset. This is a vowel-synthesis arrangement without consonants or
lyrics, not natural English singing.

Release CLI, `standard` Profile results:

| Measurement | Result |
|---|---:|
| Expanded Notes | 48 |
| Planned `formant_frames` | 2,678,472 |
| Output / channels / duration | 843,601 frames / stereo / 17.57502083 s |
| WAV | PCM24, 5,061,650 bytes |
| SHA-256 (and repeat render) | `5776766cc6e9054b918b48fc71c127eeb4eea3b25aa47f4bde59b917cc47d72a` |
| Sample peak / RMS | −12.3713 / −27.2199 dBFS |
| Full-scale samples | 0 |
| L/R correlation | 0.96641335 |
| Mono fold-down RMS | −27.3022 dBFS |
| Last 1 s RMS / last 0.5 s | −151.70 dBFS / PCM silent |

Voice Node Output was mono, 699,601 frames; piano Node Output was mono,
691,200 frames. The final Graph Output was stereo. The 6–10 s Exact Range was
192,000 frames and its PCM exactly matched the same Full Render slice. The
example is embedded as `ipa-vocalise-formant-arrangement`; Discovery output
matches the checked-in Project. A Project integration test checks standard
Resource usage, non-silence, PCM shape, repeat-render equality, and Exact Range
PCM equality. There was no human listening evaluation.

## Release CLI and regression

Native Release CLI SHA-256:
`8aef37fe2750486e7add8900a0dc5b5813f8c1f7283fb84e6bd79d3cc48aee1c`.
Both requested Skill commands were run with that CLI. `presets info` returned
`ɪ` with centers 445/1974/2654 Hz, bandwidths 80/120/180 Hz, and gains
1/0.55/0.25. `formant-curve` produced JSON-only points at `0/1`, `2/3`, and
`1/1`.

`benchmarks/ai6b4a/run_canonical_regression.py` was run against that Release
binary. It invokes `functone examples show afterglow` and writes the returned
Project into its temporary directory before rendering. MP9b's earlier
Afterglow omission came from looking for the input JSON as a tracked file;
this harness is the correct way to obtain the public fixture. All canonical
audio hashes and byte sizes matched:

| Artifact | SHA-256 | Bytes |
|---|---|---:|
| Jazz 32-bar WAV | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | 18,432,044 |
| Afterglow WAV | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | 9,372,248 |
| Frequency of Blue WAV | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | 9,216,044 |
| Frequency of Blue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | 1,152,044 |
| Frequency of Blue piano Stem | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | 9,216,044 |
| bass Stem | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | 9,216,044 |
| drums Stem | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | 9,216,044 |
| balance Stem | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | 9,216,044 |
| room Stem | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | 9,216,044 |

For the five Stem WAVs, Manifest-declared names, hashes, and sizes matched the
actual files and canonical values. The manifest's own serialized JSON hash
changed from `310f89b31be3efa6da603d80975d78c5efdc1457ddadb96ef4582e97cba09ce8`
(7,359 bytes) to `b30c8f91c65117177e376d413995af389ebb4e817882a5d6901649d75f29826b`
(7,554 bytes). The harness reports that JSON-file hash as informational; the
audio and each manifest-to-file check passed. MP8b, MP8c, MP9a, and MP9b
public example hashes also matched their previously recorded values.

## Verification

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed, including strengthened 169-pair
  catalog checks, all embedded Example discovery tests, and the new vocalise
  render/range test.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- Native CLI Release build — passed.
- `wasm32-unknown-unknown` Workspace check and Release build — passed.
- `wasm32-wasip1` Workspace check and Release build — passed; Release
  `wasm-smoke.wasm` ran with Wasmtime (exit 0).
- `nix flake check` — passed with one runnable action; it omitted
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin`.
- `nix build .#functone --no-link` — passed.
- JSON, Markdown relative links, Skill Frontmatter and example command
  smoke checks, canonical regression, and `git diff --check` — passed.

No DSP, Project Format, interpolation, Resource ceiling, Render Key, or Cache
contract changed. No new dependency or unsafe code was introduced. The IPA
catalog remains a compact reference set: it does not cover all languages,
dialects, speakers, or contexts. Consonants, coarticulation, lyrics-to-phoneme
conversion, automatic gain compensation, and speaker models remain unsupported.
