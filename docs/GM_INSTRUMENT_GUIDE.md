# GM Instrument Guide

This guide records Functone's built-in GM Program implementations, including
the additions in MP10b after baseline revision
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

### Follow-up questions for MP10c

1. Keep Programs 27/28 version 2 explicit and leave version 1 as the default;
   a default switch would need separate compatibility and listening evidence.
2. Extend frequency, rate, velocity, and note-duration measurements only when
   a concrete use case requires it. The MP10b grid is finite and does not
   prove full-range tuning or decay behavior.
3. Treat pickup position as an excitation control, not a hardware pickup
   model. Any additional pickup/body controls need matched source and preset
   measurements before they are exposed.
4. Program 27 already has two designed body resonances in both versions.
   Measure any proposed resonance change separately from the string source.
5. String inharmonicity and richer velocity-dependent excitation remain
   candidates only if future measurements or listening identify a specific
   limitation worth the added model complexity.
6. Keep controlled listening separate from numeric metrics, with normalized
   timbre excerpts distinct from unnormalized balance excerpts.

The raw conditions and re-run commands are documented in
[`benchmarks/mp10a/README.md`](../benchmarks/mp10a/README.md). MP10a makes no
Production DSP or Project Format changes.
