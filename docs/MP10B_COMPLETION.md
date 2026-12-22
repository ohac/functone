# MP10b Completion — Improved Guitar Synthesis

## Scope and compatibility

MP10b adds `functone_dsp::plucked_string()` and an explicit GM Instrument
implementation version. `gm_instrument.model_version` is an optional typed
`u32` literal with default 1. Version 1 dispatches to the pre-existing
Program renderer; Version 2 is implemented only for Program 27 Electric Guitar
(jazz) and Program 28 Electric Guitar (clean). Unsupported Program/version
pairs fail validation and lowering. There is no fallback. MIDI Import omits
the new field and therefore retains Version 1. GM Source cache keys include
the version, and the Sequence Renderer dependency also includes the field.
Project Format version and Resource limits are unchanged.

## New source and preset parameters

The new Mono source uses deterministic SplitMix64 noise, a fractional
pick-position comb, excitation DC removal and energy normalization. It then
uses a fractional delay, one-pole feedback filter and Q4.28 output
quantization. Its per-period nominal loop gain is
`10^(-3 / (frequency_hz * decay_seconds))`; loop-filter and interpolation
losses are additional. `decay_seconds` is consequently a target parameter,
not a promise of measured T60. The API checks finite/range conditions,
frequency and Nyquist, allocation arithmetic, reservations and finite
intermediate values. It is deterministic and Pure, adds no dependency or
unsafe code, and leaves the legacy `karplus_strong()` implementation
unchanged.

| GM Program | Version 2 source settings | Post-processing |
|---|---|---|
| 27 Jazz | decay 2.0 s; pick 0.18; brightness 0.30; excitation multiplier 0.78 × velocity; fixed seed 1027 | Existing 1.6 kHz low-pass and body-resonance path |
| 28 Clean | decay 2.8 s; pick 0.20; brightness 0.78; excitation multiplier 0.65 × velocity; fixed seed 1028 | No fixed chorus; downstream effects remain independently selectable |

Version 2 is an alternate deterministic synthesis approximation, not a
physical string/pickup model. Version 1, all other GM Programs and their
Source output remain intact. There is no fixed compressor, strong EQ, chorus
or reverb added to Version 2.

## Measurements

[`benchmarks/mp10b/gm_guitar_comparison.csv`](../benchmarks/mp10b/gm_guitar_comparison.csv)
contains 288 rows for Programs 27/28, model versions 1/2, 44.1/48/96 kHz,
MIDI notes 40/52/64/76, and velocities 0.25/0.55/0.85, each at 0.5 seconds.
Half are complete GM Preset renders. Half compare direct legacy
Karplus–Strong and new plucked-string source output using the Program-specific
source settings and no downstream processing; this separates the changed
string source from the existing Jazz filter/body path and Clean legacy chorus.
Each condition has an unmeasured warmup, three timed renders, and exact
determinism comparisons. Recorded fields include peak/RMS/DC, first and last
100 ms RMS, a bounded integer-lag autocorrelation pitch candidate and
confidence, second-through-eighth harmonic energy relative to the requested
fundamental, Q4.28 magnitude-at-least-one count, and minimum/median/maximum
wall time. Exact experiment conditions and the external audition command are
in the [benchmark README](../benchmarks/mp10b/README.md).

At 48 kHz, MIDI 64 (E4), velocity 0.55, 0.5 seconds:

| Program | Version | Peak | RMS | Last 100 ms RMS | DC | Pitch candidate |
|---|---:|---:|---:|---:|---:|---:|
| 27 Jazz | 1 | 0.1862 | 0.04482 | 0.02373 | 0.0000258 | 328.77 Hz, −4.53 cents |
| 27 Jazz | 2 | 0.1788 | 0.04143 | 0.01218 | −0.0000004 | 328.77 Hz, −4.53 cents |
| 28 Clean | 1 | 0.3114 | 0.05220 | 0.02886 | 0.0000735 | 328.77 Hz, −4.53 cents |
| 28 Clean | 2 | 0.4940 | 0.04204 | 0.01316 | 0.0000185 | 328.77 Hz, −4.53 cents |

Pitch values use finite integer lag candidates and are not a high-resolution
tuning certification. Across the tested grid the largest Version 2 peak was
0.8920 (Program 28, 44.1 kHz, MIDI 76, velocity 0.85), with no magnitude-1.0
sample in that grid after reducing Clean's excitation multiplier. This is
limited headroom evidence for these specific tests, not a universal ceiling.
Harmonic energy and decay differ by register/sample rate. The preset rows
measure the complete GM path, while the separate source rows isolate string
generation from downstream filters/effects. Neither set establishes
perceptual quality or listening preference.

## Public comparison Project and audition material

[`examples/authoring/gm_guitar_model_versions.json`](../examples/authoring/gm_guitar_model_versions.json)
uses the same 8-note phrase, tuning, velocity and mix gain in four sequential
intervals: Jazz v1/v2 and Clean v1/v2. It is a dry comparison with no extra
effect recipe. It passes `standard` validation, renders stereo PCM24 at
48 kHz for 384,000 frames, and repeats deterministically. The Release harness
can also create unadjusted and separately level-adjusted local phrases under
`/tmp/mp10b-guitar-audition`; those WAVs were not added to the repository.
No human listening evaluation is claimed.

## Effect recipe candidates

Possible future starting recipes are Jazz: EQ → Compressor → Stereo FDN Room;
Clean: Compressor → EQ → chorus-like processing → Reverb. These are not
presets or a new recipe format. Existing Early CLI operations include EQ via
the available filters, Compressor, and Stereo FDN Reverb/presets; verify the
current operation list before composing. A general chorus-like operation is
not currently exposed through this guitar comparison path. MP10c can evaluate
instrument-specific follow-up without changing the legacy GM implementations.

## Tests and completion

MP10b adds exact legacy-v1 dispatch checks for guitar-family Programs 25–32,
v2 determinism and distinction checks for Programs 27/28, rejection tests
for unsupported pairs, GM Source Cache separation, preset-info version
discovery checks, v2 preview checks, and a rendered public Project test. The
new DSP has deterministic dimension/range and parameter tests. Workspace and
cross-target verification results are recorded in the final task report.
