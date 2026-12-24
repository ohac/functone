# MP12d — Guitar Effect Presets, Recipes and Integration Review

## Scope and result

MP12d adds nine fixed Effect Presets and six editable guitar Project examples.
It adds no DSP algorithm, Project Format version, Resource Profile change, or
external dependency. MP12a through MP12d and MP12 overall are Complete. AI5d,
M5.1, and H.3 keep their earlier deferred or incomplete status.

## Presets

The nine presets are typed `EffectPresetId` entries and lower through the same
AudioOp specs used by their explicit Operations:

| Preset | Fixed settings |
|---|---|
| `auto_wah_funk` | 350–2000 Hz, Q 4, mix 0.85, attack 0.005 s, release 0.120 s, envelope −45 to −18 dBFS, up |
| `auto_wah_reverse` | Same as `auto_wah_funk`, down |
| `lfo_wah_classic` | 350–2000 Hz, Q 4, mix 0.85, 2 Hz, phase 0 cycles |
| `waveshaper_soft_saturation` | tanh, drive 1.5, mix 0.75 |
| `guitar_amp_clean` | clean, drive 1, neutral EQ/master, oversample factor 1 |
| `guitar_amp_crunch` | tanh, drive 4, bass 0 dB, mid +2 dB, treble −1 dB, master −5 dB, factor 4 |
| `guitar_amp_high_gain` | hard clip, drive 8, bass −1 dB, mid +1 dB, treble −2 dB, master −10 dB, factor 8 |
| `guitar_cabinet_warm` | low cut 70 Hz; resonance 120 Hz/+2 dB; mid 1500 Hz/+1 dB; high cut 4000 Hz |
| `guitar_cabinet_bright` | low cut 80 Hz; resonance 120 Hz/+2 dB; mid 2000 Hz/+2 dB; high cut 5000 Hz |

The clean Amp uses factor 1 and still passes the existing distortion buffer
plan. Presets list/info/preview, capability counts, Operation Catalog and
Schema discovery report the expanded catalog: 30 Effect Presets and 231
presets overall. Manual Wah remains an explicit `wah` Operation because its
position Control is not representable by the fixed Effect Preset schema.

All nine 48 kHz deterministic preview renders were mono, 12,000 frames, and
36,044 bytes (PCM24 WAV). Measured peak/RMS dBFS were:

| Preset | Peak | RMS |
|---|---:|---:|
| `auto_wah_funk` | −11.63 | −23.17 |
| `auto_wah_reverse` | −5.68 | −13.42 |
| `lfo_wah_classic` | −15.42 | −22.47 |
| `waveshaper_soft_saturation` | −3.26 | −5.89 |
| `guitar_amp_clean` | −3.47 | −7.45 |
| `guitar_amp_crunch` | −3.40 | −5.51 |
| `guitar_amp_high_gain` | −8.45 | −9.96 |
| `guitar_cabinet_warm` | −3.06 | −7.18 |
| `guitar_cabinet_bright` | −3.03 | −7.17 |

Each preview was compared with a Project using the equivalent explicit
Operation and matched. A separate deterministic Auto Wah level-response test
confirmed different envelope positions for different input levels. There were
zero PCM full-scale samples in these preview files. The figures describe these
test signals and are not rankings or target levels.

## Editable examples

Six standard-profile JSON projects are in
[`examples/authoring/instrument_effect_recipes/guitar/`](../examples/authoring/instrument_effect_recipes/guitar/):

| Example | Processing chain |
|---|---|
| [`jazz_warm_clean.json`](../examples/authoring/instrument_effect_recipes/guitar/jazz_warm_clean.json) | Program 27 v2 → compressor → clean Amp → warm Cabinet → explicit pad → Stereo FDN small room |
| [`funk_auto_wah.json`](../examples/authoring/instrument_effect_recipes/guitar/funk_auto_wah.json) | Program 29 v2 → Auto Wah → compressor → clean Amp → bright Cabinet; includes a frame-Controlled Manual Wah output |
| [`clean_chorus.json`](../examples/authoring/instrument_effect_recipes/guitar/clean_chorus.json) | Program 28 v2 → compressor → clean Amp → bright Cabinet → Stereo Chorus → pad → Stereo FDN |
| [`blues_crunch.json`](../examples/authoring/instrument_effect_recipes/guitar/blues_crunch.json) | Program 28 v2 → crunch Amp → warm Cabinet → pad → Stereo FDN |
| [`rock_overdrive.json`](../examples/authoring/instrument_effect_recipes/guitar/rock_overdrive.json) | Program 28 v2 → existing `distortion_light_drive` → clean Amp → bright Cabinet → pad → Stereo FDN |
| [`high_gain_lead.json`](../examples/authoring/instrument_effect_recipes/guitar/high_gain_lead.json) | Program 28 v2 → high-gain Amp → bright Cabinet → explicit pad → Delay → pad → Stereo FDN |

Each Project shares the same Sequence Renderer between Dry and processed
outputs. Drive and Master Gain remain separate controls. Auto Wah is before
compression in the Funk example so input dynamics reach its Envelope Follower;
the compressor is intentionally downstream and gentle. Blues Crunch avoids a
strong compressor. Distortion and nonlinear Amp are not stacked in the Rock
example. Nonlinear processing follows the completed mono renderer, and stereo
effects widen only downstream. Tail padding is explicit. See the
[Instrument Effect Recipes guide](INSTRUMENT_EFFECT_RECIPES.md) for reusable
ordering and adjustment notes.

## Integration measurements

`benchmarks/mp12d/measure.py` regenerates the deterministic reports in
[`benchmarks/mp12d/results.json`](../benchmarks/mp12d/results.json). It checks
Validate, Render, Analyze, repeat hashes, Node Output, Stem hashes, Exact Range
PCM against the corresponding full-render slice, and persistent-cache reuse.
For cabinet stages it also records CLI spectral band measurements before and
after the cabinet. The harness stores generated audio only in temporary
directories.

All six recipe Projects validated and rendered at 48 kHz. Dry output was mono;
stereo effect chains produced stereo output. PCM24 WAV sizes ranged from
617,186 bytes for the 205,714-frame mono projects to 2,098,328 bytes for the
349,714-frame stereo High Gain Lead. The processed-output peak/RMS dBFS were:

| Recipe | Peak | RMS | PCM full-scale samples |
|---|---:|---:|---:|
| Jazz Warm Clean | −13.13 | −29.87 | 0 |
| Funk Auto Wah | −20.57 | −42.00 | 0 |
| Clean Chorus | −14.49 | −30.60 | 0 |
| Blues Crunch | −8.62 | −20.28 | 0 |
| Rock Overdrive | −5.34 | −19.09 | 0 |
| High Gain Lead | −8.92 | −22.07 | 0 |

The reports retain the dry and processed taps, channel correlation/side-to-mid
analysis where stereo applies, compressor level changes, Auto Wah response,
and cabinet spectral bands. For example, the Clean Chorus compressor changed
RMS by −2.61 dB, while the Blues Crunch nonlinear Amp raised its measured RMS
by 5.09 dB. The warm Cabinet lowered the measured brilliance band by about
20.5–22.6 dB across these selected recipes; the bright Cabinet lowered it by
about 13.4–17.0 dB. This is fixture-specific spectral evidence, not a claim
of real-cabinet response or subjective quality.

Persistent sequence cache checks: cold render had one miss and wrote 822,956
bytes; warm render had one hit and read 822,956 bytes. The cold and warm WAV
SHA-256 values matched (`52c18e21c418d0e06b8ffee5bdceef83fab3e3f527c85127331d80e94a766a79`).
Changing only the downstream Amp preset retained one renderer cache hit, and
cached versus uncached edited render matched
(`1f52af0dae9286cf3ef9ef0f48690eb118c7179ed84ad4fdbefab4d8427100d3`).

MP12c test coverage was strengthened: Clean Amp small-signal response is
checked against a 2× linear scaling within a Q4.28-aware tolerance; a
bin-coherent settled-window measurement checks third-harmonic energy for the
tanh path; and Stereo Amp/Cabinet channels are compared against independent
Mono processing, including a silent-channel leakage check.

## Verification and limits

Verification on NixOS x86_64-linux:

- `nix develop -c cargo fmt --all` — passed.
- `nix develop -c cargo test --workspace` — passed after the catalog counts
  were updated to 231 total and 30 Effects. This includes the strengthened
  MP12c DSP tests and the MP12d explicit-operation/preview tests.
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings` —
  passed.
- `nix develop -c cargo build --release --workspace` — passed.
- WASM checks and Release builds for `wasm32-unknown-unknown` and
  `wasm32-wasip1` — passed.
- WASI Release and debug `wasm-smoke` builds and both Wasmtime runs — passed.
- `nix flake check` — passed on x86_64-linux. Nix reported the other flake
  systems as incompatible with this host; they were not claimed as tested.
- `nix build .#functone --no-link` — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` — all four canonical WAVs
  and five Stem WAVs matched recorded SHA-256 and sizes.
- `benchmarks/mp10d/run_recipes.py` — seven Projects and 65 measured outputs;
  all repeat hashes matched.
- `benchmarks/mp10e/verify_integration.py` — completed; cold/warm cache and
  output checks passed.
- `benchmarks/mp11d/run_measurements.py` — seven presets and three recipes;
  explicit-operation equivalence, repeated output hashes, and changed-output
  cache checks passed.
- `benchmarks/mp12a/run_measurements.py`,
  `benchmarks/mp12b/run_measurements.py`, and
  `benchmarks/mp12c/measure_response.py` — completed successfully.
- `benchmarks/mp12d/verify_prior_projects.py` — MP8b, MP8c, MP9a, MP9b, MP9c,
  MP10b, and MP10c reference WAV hashes matched.
- `benchmarks/mp12d/measure.py` — all nine preset previews and all six recipe
  Projects validated and rendered; repeat, Node Output, Stem, Exact Range,
  and cache checks passed.
- JSON parsing for the six new Project examples, relative Markdown link checks,
  and `git diff --check` — passed.

No human listening assessment was required. Presets and recipes are editable
starting points; output levels depend on source level, notes, and downstream routing.
The 128 MiB oversampled-Distortion safety limit is unchanged. At 48 kHz the
MP12c estimate is about 78 seconds mono / 39 seconds stereo at 4×, or 41
seconds mono / 21 seconds stereo at 8×; actual admission is determined by
Preflight. No automatic normalization or limiter was added. The recipes do not
model particular commercial amplifiers or cabinets.
