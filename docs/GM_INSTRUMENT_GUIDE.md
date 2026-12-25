# GM Instrument Guide

This guide records Functone's built-in GM Program implementations, including
the additions in MP10b and MP10c after baseline revision
`cb1521b1efe4edcf3b969cfa5e61f440f8f5b62f`. Program numbers are
one-based in the Functone API. Names are preset labels, not a promise of
compatibility with a standardized commercial sound set.

## How to read this guide

Three kinds of statements are kept separate:

- **Measured:** output of a reproducible direct Source probe under the stated
  finite conditions. The complete 128-Preset result and Programs 25–29 sweep
  are in [`benchmarks/mp10a/gm_baseline.csv`](../benchmarks/mp10a/gm_baseline.csv)
  and [`benchmarks/mp10a/guitar_diagnostics.csv`](../benchmarks/mp10a/guitar_diagnostics.csv).
- **Implementation:** synthesis structure and parameter choices visible in
  the source. These describe design intent, not measured physical behavior.
- **Listening:** human judgments under named listening conditions. No
  systematic human listening evaluation of these 128 presets was performed
  for MP10a. Presets remain unevaluated by listening here.

The baseline is 48 kHz, velocity 0.3, 24,000 Source frames (0.5 s), with E2,
E4, and A5 rendered for every Program. It has no Note Envelope, effect, mix
gain, or normalization. Across the 384 rows, no output was silent and no
sample reached the internal `i32` endpoints. The median Source RMS was
−25.22 dBFS at E2, −24.93 dBFS at E4, and −25.50 dBFS at A5; the spread is
substantial and these medians are not mix targets. Eleven rows contained at
least one Q4.28 sample with magnitude ≥1.0. This is an encoder full-scale
observation, not evidence that the internal sample saturated or that a
listener heard clipping. Inspect peak/headroom for the final rendered mix.

The CSV's first-50-ms and last-100-ms RMS values show change over the
generated interval. The latter is not a release measurement: these Sources
receive a frame count and do not receive a musical Note-off. Pitch estimates
use a local autocorrelation candidate near the requested pitch; they are
not applicable to Sound Effects and are not a universal tuning verdict.

## Explicit guitar model versions (MP10b)

`gm_instrument.model_version` is an optional typed `u32` literal. Omitted and
explicit version 1 both call the legacy Program implementation; version 2 is
supported only by Program 27 Electric Guitar (jazz) and Program 28 Electric
Guitar (clean). Unsupported Program/version pairs are errors, never a silent
fallback. GM MIDI imports that omit this field continue to use version 1.
The GM Source cache includes model version; version 1/2 audio is not shared.
The Persistent Sequence Renderer Cache also sees this authored dependency.

Version 2 uses the new deterministic `plucked_string` DSP. It creates a
zero-mean SplitMix64 noise period from a preset seed, applies a fractional
comb excitation from `pick_position`, removes the resulting finite-period
mean, and normalizes the excitation energy before multiplying by normalized
velocity. The loop uses fractional delay, a one-pole low-pass controlled by
brightness, and nominal per-period feedback
`10^(-3 / (frequency_hz * decay_seconds))`. Filter and interpolation loss are
additional; the requested decay is not a guaranteed measured T60. Jazz v2
uses 2.0 seconds, pick position 0.18, brightness 0.30, followed by the same
fixed low-pass/body-resonance chain as Jazz v1. Clean v2 uses 2.8 seconds,
pick position 0.20, brightness 0.78, and no fixed chorus. The measured
version-2 excitation multipliers are 0.78 (Jazz) and 0.65 (Clean), applied to
velocity. These are starting implementations, not instrument-calibrated
models. No compressor, strong EQ, chorus, or reverb is inserted into either
v2 definition.

The deterministic comparison grid and raw measurements are in
[`benchmarks/mp10b/gm_guitar_comparison.csv`](../benchmarks/mp10b/gm_guitar_comparison.csv);
the [harness notes](../benchmarks/mp10b/README.md) give its conditions and
reproduction command. It covers both Programs, versions 1/2, 44.1/48/96 kHz,
MIDI notes 40/52/64/76, and velocities 0.25/0.55/0.85 at half-second Source
extent. Each sample set is rendered repeatedly and checked for exact
determinism. Metrics include peak, RMS, DC, first/last 100-ms RMS, a local
autocorrelation pitch candidate and confidence, relative harmonic energy at
the second through eighth requested harmonics, Q4.28 magnitude-at-least-one
count, and three wall-time trials. These are measurements of the complete GM
preset path: Jazz includes body processing and Clean v1 includes its legacy
modulated delay while Clean v2 does not. They do not isolate the new string
exciter from all downstream processing or establish listening preference.

At E4, velocity 0.55, 48 kHz and 0.5 seconds, Jazz v1/v2 RMS was 0.0448 /
0.0414, peak 0.186 / 0.179, and final-100-ms RMS 0.0237 / 0.0122. Clean
v1/v2 RMS was 0.0522 / 0.0420, peak 0.311 / 0.494, and final-100-ms RMS
0.0289 / 0.0132. Both versions' local pitch candidate was 328.77 Hz against
329.63 Hz requested (−4.53 cents at integer-lag resolution). The estimator's
finite lag grid limits this figure; it is not a separate proof of true tuning
error. Within the full grid, v2 had no sample with magnitude ≥1.0 after the
Clean excitation was reduced to 0.65; measured maximum v2 peak was 0.892 at
Program 28, 44.1 kHz, MIDI 76, velocity 0.85. The small post-excitation DC
measurements are retained in CSV and are not normalized away. This headroom
observation applies only to these tested conditions.

For local comparison WAVs, keep generated files outside the repository:

```sh
CARGO_TARGET_DIR=/tmp/functone-mp10b-target nix develop -c cargo run \
  --release --offline --locked \
  --manifest-path benchmarks/mp10b/gm_guitar_compare/Cargo.toml -- \
  --audition-dir /tmp/mp10b-guitar-audition
```

The harness writes the same short melodic phrase as unadjusted PCM24 clips and
a separately labelled level-adjusted set (target RMS 0.045, peak-capped at
0.90). The adjusted clips are only a timbre-comparison convenience; they do
not describe the preset balance. No human listening evaluation is recorded
for MP10b.

## Family overview

The “implementation” column summarizes source-code structures. Suggested use
is a starting point for arrangement experiments, not a quality ranking.

| GM family / Programs | Implementation characteristics visible in source | Starting use / constraint to check |
|---|---|---|
| Piano 1–8 | Damped tones, additive/inharmonic partials, FM/PM-like combinations, plucked strings, transient/noise layers and shaping | Keys, chordal or melodic roles; compare register and decay in the arrangement |
| Chromatic Percussion 9–16 | Modal strikes, harmonic stacks, plucked/resonant and transient components | Bell-like accents, mallet melody or arpeggios; finite Source extent changes measured tail window |
| Organ 17–24 | Additive/harmonic tone combinations, filtered/noise components, explicit level envelopes in selected definitions | Sustained harmonic beds and chords; check onset/offset shape and overlap |
| Guitar 25–32 | Karplus–Strong string models, filtering, body resonances, chorus/distortion, or transient layers depending on Program | Plucked rhythm or melody; level and decay vary by Program/register |
| Bass 33–40 | Plucked strings, harmonic stacks, sine/noise, resonators, filtering and waveshaping | Bass foundation or synthetic bass; compare low-register tracking and mix headroom |
| Strings 41–48 | Harmonic/additive tones, vibrato, plucked sources, damped tones and transient components | Sustained or plucked orchestral roles; check attack behavior and ensemble density |
| Ensemble 49–56 | Detuned harmonic stacks, formant-style choir source, orchestral transients | Pads or ensemble accents; short probes can under-represent slow evolution |
| Brass 57–64 | Harmonic structures with velocity-dependent brightness and filtering | Brass-like lead or stabs; compare velocity and upper-register peak |
| Reed 65–72 | Harmonic sources with bore/formant-like filtering | Reed-like lead lines; these are synthesis approximations, not instrument models |
| Pipe 73–80 | Sparse harmonic tone plus deterministic filtered breath/noise in selected definitions | Airy sustained lines; inspect noise floor in sparse arrangements |
| Synth Lead 81–88 | Harmonic/oscillator-like structures, formant/vibrato shaping and envelopes | Monophonic-style lead or bright melody; check upper partials and peak |
| Synth Pad 89–96 | Evolving harmonic brightness, slow attacks and filtered components | Background layers; a half-second probe may not capture the full attack |
| Synth Effects 97–104 | Deterministic noise, sine/damped tone, filtering and scheduled events | Designed transitions/textures; pitch metrics may be inapplicable |
| Ethnic 105–112 | Plucked-string, resonator and buzzy/harmonic constructions | Character lines and picked patterns; verify the particular preset's register |
| Percussive 113–120 | Inharmonic metal/wood, pitch-dropping drums and reverse/noise elements | Accents and tuned percussion; not every preset has a meaningful stable F0 |
| Sound Effects 121–128 | Deterministic noise, sine/damped components and time-varying events | Short effects/texture; pitch comparison is marked not applicable |

For individual Program identifiers and measurements, use the CSV rather than
inferring values from the family summary. For a project-specific choice,
compare matched Node Taps with the same notes, velocity, duration, sample rate,
and graph position. Then listen in context where possible. Note amplitude,
GM Velocity, downstream gain, and arrangement density are distinct factors.
Do not apply a universal per-Program gain correction.

## Guitar Programs 25–29: measured baseline and next questions

The focused sweep covers Programs 25 Acoustic Guitar (nylon), 26 Acoustic
Guitar (steel), 27 Electric Guitar (jazz), 28 Electric Guitar (clean), and 29
Electric Guitar (muted). It includes 90 rows. The pitch candidate's observed
absolute error ranged from below 0.13 cents for Programs 25–27 and 29 in this
grid to about 2.92 cents for Program 28. This is a bounded estimator result,
not proof of a general tuning defect: a short local window, chorus, filtering,
and the selected note grid affect the estimate.

At 48 kHz, E4, velocity 0.3, and 24,000 generated frames, Source RMS ranged
from −43.51 dBFS (Program 29) to −29.17 dBFS (Program 26), with Programs 25,
27, and 28 at −32.05, −32.24, and −30.91 dBFS. The first-50-ms to last-100-ms
comparison shows markedly different decay: Program 25 fell by 20.66 dB,
Program 26 by 14.34 dB, Program 27 by 9.59 dB, Program 28 by 10.87 dB, and
Program 29 by 118.58 dB. These values include different window lengths and
the last window is within the generated Source interval; Program 29's final
window is nearly silent. They are not Gate/Release measurements.

**Implementation:** `guitar.rs` uses Karplus–Strong in all five legacy
Programs. Program 25 uses the nylon base; 26 uses steel; 27 adds a low-pass
and two low-frequency body resonators to a darker string; 28 uses a brighter
string and modulated delay; 29 uses strong damping, low-pass filtering, and a
short pick-click layer. The existing `karplus_strong` DSP already applies a
fractional-delay compensation for loop-filter phase delay. MP10b retains this
implementation for version 1 and compares it against the new time-decay and
pick-position string source separately from preset post-processing.

**Measured sweep:** the 44.1/48/96 kHz and MIDI 40/52/64/76 grid does not
establish invariance across rates or the complete MIDI range. The existing
Karplus–Strong source produces a Note buffer with a supplied frame count; it
does not by itself model a full musical note-off. Velocity 0.15/0.30/0.60
measurements are included, but they do not establish one global velocity law.

**Listening:** none of Programs 25–29 received a controlled human listening
rating in MP10a. A previously reported project-level preference after
switching a guitar part to Vibraphone is retained only as an unverified user
observation; the original guitar Program and arrangement conditions are not
known, so the observation is not attributed to Program 27 or any measured
condition.

## Selected instrument model versions (MP10c)

MP10c adds explicit `model_version: 2` renderers for Programs 25 Acoustic
Guitar (nylon), 26 Acoustic Guitar (steel), 29 Electric Guitar (muted), 33
Acoustic Bass, 34 Electric Bass (finger), and 35 Electric Bass (pick).
Programs 27 Jazz Guitar and 28 Clean Guitar retain their MP10b version 2
settings. Omitting `model_version` and selecting version 1 continue to use the
legacy sound. These are alternative synthesis approximations, not claims of
physical instrument simulation. See the [MP10c completion record](MP10C_COMPLETION.md)
and its machine-readable comparison grid for exact conditions and results.

The current version 2 settings use `plucked_string()` with program-specific
decay, pick-position, brightness, and amplitude settings. Program 33 keeps its
legacy low-pass and body-resonator bank; Program 34 keeps its low-pass; Program
35 keeps its low-pass and pick transient. Programs 29 and 35 also preserve
their existing transient/filter stages. The new string layer is not intended
to replace these post-processing stages.

In the tested grid, the six new version 2 models were deterministic and had no
Q4.28 endpoint samples. Programs 25, 26, 29, and 33–35 also had no samples at
or beyond full scale. Program 28's two full-scale-or-beyond samples in the
grid are from the unchanged MP10b version 2 model; its settings were kept
fixed for compatibility. These measurements describe only the tested pitches,
velocities, rates, and 0.5-second buffers. They do not establish a universal
level balance, tuning or timbral quality ranking. No controlled human listening
rating was performed for MP10c.

For editable downstream chains that keep these source models unchanged, see
the [Instrument Effect Recipes](INSTRUMENT_EFFECT_RECIPES.md). They provide
matched dry/processed short Projects for GM guitar and bass, electric piano,
and a FormantSynth vowel reference. The recipes are starting points whose
compressor thresholds and effect levels depend on the signal reaching each
stage; they are not instrument-quality ratings or fixed mix targets.

For a matched musical comparison, use
[`gm_selected_instrument_models.json`](../examples/authoring/gm_selected_instrument_models.json).
The project pairs the six added models in short guitar/bass sections. Render
the same project after changing one model version at a time to compare against
the legacy version; do not infer that RMS should match across instruments.

### Instrument recipes and integration

1. Keep version 1 as the default. A default switch requires separate
   compatibility and listening evidence.
2. Treat pick position as an excitation control, not a hardware pickup model.
   Any extra body or pickup controls need matched source and preset measures.
3. Program 33's body resonators, Program 34's low-pass and Program 35's pick
   transient should be evaluated separately from the new string excitation.
4. Effect recipes are optional downstream graphs, not settings baked into
   these instrument models. Do not add fixed compression, chorus or reverb
   to the GM source implementation.
5. Expand the finite MP10c grid only where a production case suggests a
   specific limitation. Keep measured facts separate from listening reports.

The MP10a and MP10b raw conditions and re-run commands are documented in
[`benchmarks/mp10a/README.md`](../benchmarks/mp10a/README.md) and
[`benchmarks/mp10b/README.md`](../benchmarks/mp10b/README.md). MP10c's focused
grid is documented in [`benchmarks/mp10c/README.md`](../benchmarks/mp10c/README.md).
For an integrated original small-ensemble Jazz arrangement combining the
Warm Jazz Guitar, Electric Piano, and Jazz Bass chains with percussion and a
shared Stereo FDN room, see
[`small_ensemble_jazz_recipe_integration.json`](../examples/authoring/small_ensemble_jazz_recipe_integration.json)
and the [MP10e completion record](MP10E_COMPLETION.md). This example preserves
the four instrument renderers as separate nodes for Node Output and Stem
inspection; its effect chain and mix settings are composition-specific.

## Cymbal source baseline (MP14a)

The current GM drum map provides Closed Hi-Hat (42), Open Hi-Hat (46), Ride
Cymbal 1 / bow (51), Ride Bell (53), and Crash Cymbal 1 (49) as independent
mono one-shot Sources. Hi-Hats combine seeded noise, filters, short modal
partials, and envelopes; ride and crash use clustered `ModalPlate` modes with
separate stick/noise layers. Ride Bell adds explicit cup partials to the ride
foundation. These are deterministic synthesis definitions, not sound-set or
physical-cymbal compatibility claims. Closed/open hats do not share choke
state, and repeated hits use each preset's fixed implementation seed.

The same-note Source metrics, exact finite PCM hashes, RMS windows, spectral
windows, and reproduction commands are in the
[MP14a record](MP14A_COMPLETION.md) and
[benchmark guide](../benchmarks/mp14a/README.md). They are measurements of
specific buffers, not a listening-based quality ranking.
