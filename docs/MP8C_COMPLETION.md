# MP8c Completion: Stereo Early Reflections

Status: **Complete**. MP8a and MP8b remain Complete. MP8d and MP8 overall
remain incomplete.

## DSP and parameter contract

The existing `StereoFdnReverbSpec` and `stereo_fdn_reverb()` API remain
available. The extended public API is
`StereoFdnReverbEarlyReflectionsSpec` with
`stereo_fdn_reverb_with_early_reflections()`. It contains the existing FDN
specification and `early_reflections_mix` (`f64`, finite `[0,1]`). The Early
Mix is zero when omitted from a Project. A zero value calls the existing API;
the CLI lowers an omitted or explicit zero value to the existing
`AudioOp::StereoFdnReverb`, preserving its Render Key and Q4.28 output path.

For nonzero Early Mix, one MP8a FDN computes the late Wet Mid/Side signal. A
separate fixed feedforward tap path reads the original input planes by checked
frame subtraction. It does not use delay buffers, does not feed FDN injection
or feedback, and adds no output frames. Mono input supplies the same sample to
both tap input channels. Before Width and Dry/Wet mix:

```text
wet_mid  = (1 - early_mix) * late_mid  + early_mix * early_mid
wet_side = (1 - early_mix) * late_side + early_mix * early_side
wet_l = wet_mid + width * wet_side
wet_r = wet_mid - width * wet_side
```

The FDN algorithm and late path are shared with MP8a; they are not duplicated.
Early Mix 1 contributes no late FDN value to Wet output (the FDN is still
processed; bypass optimization is not implemented). Width changes only Wet
Side. `mix=0` remains the existing exact dry path. One final
`Sample::from_f64` conversion per output preserves Q4.28 ties-to-even and
saturation. The operation is deterministic and Pure.

## Fixed tap specification

Taps are accumulated in the listed order. Each output/input pair reads the
original source sample at `output_frame - (predelay_frames + tap_frames)`;
negative source positions are digital silence and no out-of-range read is
performed. Tap delay is
`max(1, round_ties_even(base_ms * (0.25 + 1.25*size) * sample_rate / 1000))`.
The existing Predelay conversion is independently performed first; checked
integer addition combines the two frame offsets.

| Tap order | Output | Input | Base delay | Gain |
| ---: | --- | --- | ---: | ---: |
| 1 | L | L | 5 ms | 0.35 |
| 2 | R | R | 7 ms | 0.35 |
| 3 | L | R | 13 ms | 0.20 |
| 4 | R | L | 17 ms | 0.20 |
| 5 | L | L | 23 ms | 0.15 |
| 6 | R | R | 29 ms | 0.15 |
| 7 | L | R | 37 ms | 0.10 |
| 8 | R | L | 41 ms | 0.10 |

The tap accumulator uses `f64`; no intermediate Q4.28 tap buffer is created.
With 48 kHz, `size=0.7`, and 18 ms Predelay, planned total offsets are
`[1134, 1242, 1566, 1782, 2106, 2430, 2862, 3078]` frames. At 48 kHz and
`size=0`, the no-Predelay offsets are `[60, 84, 156, 204, 276, 348, 444,
492]` frames. Tests measure each isolated impulse tap against its specified
gain, verify Predelay and Size shifts, and confirm Early Mix 1's impulse
output contains only the eight feedforward tap samples.

## Graph, CLI, and Resource integration

Project operation remains `stereo_fdn_reverb`. Its six MP8b parameters stay
required; `early_reflections_mix` is optional. Discovery, generated Schema,
Operation Catalog, Operation Info, authoring documentation and examples
describe the new parameter. Nonzero Early Mix uses a distinct Pure AudioOp and
Render Key containing all FDN parameters, sample rate, and Early Mix. Omitted
and zero Early Mix use the original AudioOp and key.

Normal Graph, composed Graph, and supported Voice Graph lowering/preflight
validate the same tap-frame plan. Existing Mono/Stereo to Stereo channel and
start/frame extent contracts remain. Node Render, Stem Render and Exact Range
use normal Graph evaluation.

The taps read existing input audio directly, so they add no large buffer and
do not alter PCM `intermediate_channel_frames`, output channel-frame plans,
Resource Profile values, or Resource Usage JSON. The FDN's existing internal
f64 delay buffers continue to use MP8b's shared allocation plan and
pre-allocation check. Tap-to-Predelay addition, frame conversions and platform
dimension conversions are checked. No Resource Profile or output-report
schema was changed.

## Deterministic measurements

Reproducible harness:
[`mp8c_early_reflections.rs`](../crates/functone-dsp/examples/mp8c_early_reflections.rs).
It uses the MP8a two-channel 480,000-frame 48 kHz input and FDN parameters so
the zero-Early-Mix Q4.28 SHA-256 matches MP8a exactly. Each process checks
repeat-render equality and takes six render timings per Early Mix. Three
independent Release child processes were measured with system `time`. Host was
NixOS x86_64, Linux 6.18.67, Rust 1.85.1. Benchmark binary SHA-256:
`4726296a3cf6124d54d351cc9149a0a140e721100c51d0941679a06884a821be`.

| Early Mix | Per-child medians (ms), runs 1/2/3 | Across-child median (range) | Output Q4.28 SHA-256 |
| ---: | --- | ---: | --- |
| 0.0 (late only) | 24.651 / 24.809 / 27.801 | 24.809 (24.651–27.801) | `92a4b9ba27e4a38ea06436f98c36e96de2332646029407ed46dc3f1b5906a25e` |
| 0.3 (mixed) | 31.289 / 31.472 / 37.454 | 31.472 (31.289–37.454) | `4d618a19baccaba84cc4a33949bf310226823c260a9d05dfdc1f062b58c46e02` |
| 1.0 (early only) | 31.265 / 31.559 / 37.511 | 31.559 (31.265–37.511) | `68a343b079f2654a4ee1a160b032b999ce1c4f24d629bfcb69f18d6e655a6db7` |

Process Wall times were 0.92, 0.92 and 1.02 s; CPU user 0.87, 0.87 and
0.97 s; CPU system 0.04 s each. Child Peak RSS was 17,424, 17,556 and
17,328 KiB (median 17,424; range 17,328–17,556). This one fixture shows
additional work for nonzero Early Mix; it is not a general performance
guarantee. One run had materially higher timing for all modes, so timings are
reported with the full range. RSS includes the process and all three modes,
not a per-mode allocation estimate.

The MP8c harness reports Peak, RMS, active-window L/R correlation, Side/Mid
ratio, mono fold-down RMS and saturated sample count over each complete
48,000-frame impulse response. `stereo_impulse` has L=1 and R=-0.5 at frame 0.

| Fixture | Early Mix | Peak | RMS | L/R correlation | Side/Mid dB | Fold-down RMS | Saturated |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Mono impulse | 0.0 | 0.111222088 | 0.001418017 | 0.228217430 | -2.012856 | 0.001110986 | 0 |
| Mono impulse | 0.3 | 0.094500002 | 0.001133620 | 0.226086738 | -1.995413 | 0.000887478 | 0 |
| Mono impulse | 1.0 | 0.315000001 | 0.001825171 | 0.219512197 | -1.938200 | 0.001425219 | 0 |
| Asymmetric stereo impulse | 0.0 | 0.111222088 | 0.001129423 | 0.258534906 | -2.184499 | 0.000891575 | 0 |
| Asymmetric stereo impulse | 0.3 | 0.094500002 | 0.000901347 | 0.251687385 | -2.127398 | 0.000709762 | 0 |
| Asymmetric stereo impulse | 1.0 | 0.315000001 | 0.001442925 | 0.229022467 | -1.938200 | 0.001126735 | 0 |

These values describe these deterministic signals only, not perceived
quality. Correlation is not used alone as a quality score; the declared
measurement window includes the entire impulse response.

## Verification

- DSP tests: exact Early Mix zero identity with MP8a; fixed tap Frame/gain
  checks; size/predelay changes; crossfeed, inverse-polarity Side, Width zero,
  dry Width invariance, mono/stereo, empty/silent input, unsupported channel
  counts, invalid Early Mix, and deterministic renders at 44.1/48/96 kHz.
- Graph tests: direct DSP equality, Pure classification, and cache separation
  for two Early Mix values under the same render context.
- CLI tests: existing MP8b Project plus a new active-Early Project; omitted
  versus explicit zero WAV byte equality; deterministic WAV rerender; Exact
  Range/full-crop equality; invalid/missing/unknown parameters; active Early
  Reflections in Voice Graph and composed Graph; Node Tap/Stem artifact byte
  and Manifest dimension agreement; Analyze reports Stereo.
- AI5f canonical 4 WAV and 5 Stem output hashes and sizes passed. Stem
  Manifest WAV hashes/sizes matched. MP8b example output remained byte-equal
  with SHA-256 `ad1989f4414922837751c6a287069570fe8f27aad3350d4ff36b5f63c8349667`.
- MP2b and MP7 regressions remain covered by workspace tests. Existing legacy
  `fdn_reverb` operation remains unchanged; MP8b output is directly compared
  against both omitted and explicitly zero Early Mix.

## Remaining scope

Tap arrays are fixed, not user-configurable. There is no room-geometry/image
source model, early-path EQ or damping, fractional delay, automatic tail
extension, FDN modulation, or new preset. Formal Reverb Presets and broader
integration review remain MP8d. No human listening assessment is required for
MP8c.
