# GM Instrument Guide

This guide describes Functone's built-in GM Program implementations as of
revision `cb1521b1efe4edcf3b969cfa5e61f440f8f5b62f`. Program numbers are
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

**Implementation:** `guitar.rs` uses Karplus–Strong in all five Programs.
Program 25 uses the nylon base; 26 uses steel; 27 adds a low-pass and two
low-frequency body resonators to a darker string; 28 uses a brighter string
and modulated delay; 29 uses strong damping, low-pass filtering, and a short
pick-click layer. The existing `karplus_strong` DSP already applies a
fractional-delay compensation for loop-filter phase delay. MP10b should
measure that behavior before proposing a replacement.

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

### MP10b experiment priorities

1. Keep current Programs unchanged and add a separately selectable improved
   guitar renderer only after a controlled comparison. This avoids silently
   changing existing Projects and Render Keys.
2. First characterize pitch error and decay by frequency, sample rate,
   velocity, generated duration, and the actual filter path. Existing
   fractional-delay compensation is a baseline, not an unimplemented fix.
3. Compare a frequency-dependent loop damping model and pick-position
   excitation spectrum using identical seed, note, velocity, and frames.
   Consider pickup position as a spectral observation/control only if it can
   be implemented without implying hardware fidelity.
4. Evaluate body resonance as a separately measured filter/resonator stage;
   Program 27 already includes two designed resonances. Assess possible
   resonant coloration and level before adding more.
5. Treat string inharmonicity and velocity-dependent excitation as later
   candidates; test whether the current behavior produces an audible or
   measurable benefit before increasing model complexity.
6. Record controlled listening separately from numeric metrics. Compare
   normalized timbre excerpts and unnormalized balance excerpts as distinct
   materials.

The raw conditions and re-run commands are documented in
[`benchmarks/mp10a/README.md`](../benchmarks/mp10a/README.md). MP10a makes no
Production DSP or Project Format changes.
