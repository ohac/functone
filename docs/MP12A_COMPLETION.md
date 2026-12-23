# MP12a — Manual Wah, Auto Wah and LFO Wah

## Status and implementation

MP12a is Complete. MP12b–MP12d and MP12 as a whole remain unfinished.
The implementation adds `wah`, `auto_wah`, and `lfo_wah` to the DSP AudioOp,
Early CLI Project reader/lowering, Graph and Voice paths, descriptors,
Operation Catalog, and runnable examples. Existing Biquad, Compressor,
Modulation, preset, and earlier milestone output contracts remain unchanged.

All three operations are Pure. They preserve input channel count, absolute
start frame, and frame count, do not crossfeed, and do not add an automatic
tail. They use f64 recursive filter state and the existing Q4.28 Sample
conversion. `mix = 0` returns the original positioned input exactly after
validating operation settings (and, for manual Wah, the used Control range).
No full-length LFO or envelope array is allocated. Per-channel filter state
and output channel storage use fallible reservations.

## Filter and control contracts

The shared filter uses the existing RBJ constant-peak Band-pass coefficients
`(alpha, 0, -alpha) / (1 + alpha, -2 cos(w0), 1 - alpha)`, where
`alpha = sin(w0) / (2Q)`. Their response is unity at the center frequency;
increasing Q narrows the response without raising the center peak. The prior
constant-skirt label was inaccurate for these coefficients (the corresponding
constant-skirt numerator is proportional to `sin(w0) / 2`). Position maps
exponentially:

`f = min_frequency_hz * (max_frequency_hz / min_frequency_hz)^position`

The minimum is finite and at least 20 Hz. The maximum must be finite, above
the minimum, and below Nyquist. Q is `[0.5, 12]`; mix is `[0, 1]`. Each
operation applies a one-pole smoother with
`alpha = 1 - exp(-1 / (0.002 * sample_rate))` before deriving filter
coefficients. Manual Wah initializes the smoothed position from the Control
value at the input start. Auto Wah initializes its envelope and Position at
zero. LFO Wah initializes at the center position (0.5), then follows the
selected phase target. These startup rules avoid an implicit prior note or
buffer state.

Manual Wah evaluates its normalized Position at absolute frame coordinates.
The Early CLI accepts constant Control bindings and `control_source`
frame-domain Curves or Samples. The complete source is checked for finite
values in `[0, 1]` during Preflight. Seconds- and beat-domain Control Curves
are represented by the wider Project model but are not lowered by this Early
CLI path yet. There is no real-time pedal or MIDI CC control.

Auto Wah uses linked absolute peak across all input channels, with one shared
envelope and independent filter states. Attack and release use separate
one-pole coefficients. The envelope starts at zero. Finite bounds are
`attack_seconds` `[0.0001, 5]`, `release_seconds` `[0.0001, 10]`, and
`-120 <= envelope_low_dbfs < envelope_high_dbfs <= 0`. The dB range maps the
envelope into `[0, 1]`, clamped at the endpoints; Down reverses that position.
Exact digital silence maps explicitly to the low endpoint and never evaluates
`log(0)`.

LFO Wah uses the existing deterministic sine phase convention:
`position = (1 + sin(2π * phase)) / 2`. Phase is relative to the input
Buffer's first frame and normalized by `rem_euclid(1)`. Rate is finite in
`[0, Nyquist)`; zero rate holds the selected phase's position. Tempo sync and
other LFO shapes are not included.

## Example and measured checks

[`wah_comparison_project.json`](../examples/early_cli/wah_comparison_project.json)
uses one GM Program 29 Version 2 funk performance with varying Note
velocities/amplitudes. It provides Dry, a frame-Control-curve Manual Wah,
Auto Wah Up, Auto Wah Down, and LFO Wah. It validates under `standard` at
48 kHz, 205,714 frames, one voice renderer and 16 expanded notes. The public
integration test renders each output twice and checks byte-identical WAVs,
same mono dimensions, and Exact Range against the matching Full Render slice.
It also mutates the Control curve out of range and verifies Preflight rejects
it.

Reusable local measurement procedure:

```sh
python3 benchmarks/mp12a/run_measurements.py \
  --binary target/release/functone \
  --output /tmp/mp12a-measurements.json
```

Measurement JSON records Validate and Render/Analyze reports, output sizes,
SHA-256, and a repeat-render match for all five outputs. Generated WAVs stay
in a temporary directory. Exact per-run hashes and measurements are recorded
when the harness is run; the checked-in example test asserts repeatability
rather than freezing a host-dependent Pure floating-point hash.

On NixOS x86_64, the 48 kHz mono PCM24 example produced 205,714-frame WAVs
(617,186 bytes each). The observed peak / RMS / SHA-256 values were:

| Output | Peak | RMS | SHA-256 |
|---|---:|---:|---|
| Dry | 0.283508 | 0.023556 | `1d145c7d2e77b265c02e5ef4998557c9400aa3c51d6b4c6eaed758b93b70638b` |
| Manual Wah | 0.065509 | 0.007666 | `4529b131c1733c60df7e0f344ee89b8c13c7869d9b20a373695f9c5d7b5bd0ce` |
| Auto Wah Up | 0.073771 | 0.007012 | `e9f4e0cfe411fdc2df2a0a1a023ea541344ce004f83ba5b1be618405226cbacb` |
| Auto Wah Down | 0.105300 | 0.012792 | `0f2c7326951504402fdf30d7fb0ad10c77c239d880f2c5d785b5fea3435a09be` |
| LFO Wah | 0.100741 | 0.009401 | `6857bf72f7560ae2317c1b692bef75b331aac4fab15014f12726467a9708e532` |

All five rendered twice identically and had zero PCM24 full-scale samples. For
static Manual Wah positions on this musical fixture, positions 0, 0.5, and 1
map to 350, 836.66, and 2,000 Hz; observed RMS values were 0.010499,
0.006432, and 0.005588. Those aggregate music measurements are not a swept
frequency-response test. A DSP test separately confirms that a 1 kHz sine has
the strongest output at a 1 kHz center compared with 350 Hz and 2 kHz centers.
These data describe this fixture and do not rank sound quality.

The test suite additionally checks absolute-frame positioning and exact
`mix = 0`, opposite Auto Wah sweep directions, silence handling, LFO
determinism and cache-key separation, invalid filter ranges, and that a
1 kHz sine is strongest when the Wah center is set to 1 kHz rather than 350
Hz or 2 kHz. The filter's time-varying response can exceed the input peak;
headroom must be measured in the rendered context rather than assumed.

## Verification and limits

DSP/CLI unit and integration checks, workspace checks, portable target builds,
Wasmtime smoke, Nix checks, and the requested existing audio regression set
are tracked in the task completion report. No Resource Profile limit was
changed. No external dependency or unsafe code was added.

Verification performed for this milestone:

- `nix develop -c cargo fmt --all`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`
- `nix develop -c cargo build --release --bin functone`
- Workspace checks and release builds for `wasm32-unknown-unknown` and
  `wasm32-wasip1`, plus the Wasmtime WASI smoke binary
- `nix flake check` and `nix build .#functone --no-link`
- AI5f canonical four WAV and five Stem regression; all audio hashes/sizes
  passed. The W08 manifest JSON bytes differ, while its declared WAV hashes
  and all nine audio artifacts match.
- MP8b, MP8c, MP9a, and MP9b example renders matched their recorded hashes.
- MP10d's seven recipes / 65 outputs, MP10e integration/cache harness, and
  MP11a–MP11c existing output checks passed. MP11a dry/chorus/vibrato/flanger
  matched, in order, `79ccf8be9bafd8fcf7463f0cde0f0f70e138f6fe7a9f422c662c34a9166344b2`,
  `be596ca644fe7d22d382176db4e4a5126123d920443ecf6cad40a8c5708a2713`,
  `223bbddf0cf182feebedd8e9fe156875d8bff8edc1562eea2a78d26f9c67f5c9`, and
  `428f587a41937b86543cfc37b60c99e9b2ed060ffe1c03ce6acc806f85959c0d`.
  MP11b's five outputs matched `814cc9a0e458d48d3372fe12c739cde009ffd51ca2f3f89d59fecc4e386b6ec1`,
  `8a117c835430ed8d184adb8f3d4ef4fb673ad1f59d505eb118b46120d407be5f`,
  `8a117c835430ed8d184adb8f3d4ef4fb673ad1f59d505eb118b46120d407be5f`,
  `b675c15f45acade4ae8fce633cc5b10b089b221067ed7f6c727bd24d501c4de6`, and
  `4b489b44c006987be91e0f8268c0cb21e953d1175d3faadba3a39d9551d855e2`; its
  phase-zero equivalence check passed. MP11c dry/tremolo/auto-pan matched
  `1933ebbc1d45a7181c42ae392945bdb796987a180c2ab8fc7f069870bec41402`,
  `9a35d72749da3c7ab8c33b1b3ca520c6ffffaf5f6ee56da97d1090a98e9eebcc`, and
  `f1b810c09ea91a0cc8f4e265263d05c277579bcc6b68bbfc1cbdb2d79de0e159`, with
  all rerenders matching.
- The MP12a five-output measurement harness and integration tests passed,
  including repeated renders, Exact Range slice equality, and matching Node
  Output / Stem for the Manual Wah path.
- The linked-peak follower test checks separate attack/release response and
  confirms that raising input level moves the Auto Wah response toward the
  higher part of the sweep on a 1 kHz test tone.

Manual Wah uses a frame Control Source path in the Early CLI subset; direct
real-time control and seconds/beat Control Curve resolution remain outside
this milestone. Auto Wah is an envelope-driven filter, not a MIDI envelope
extractor. LFO phase starts per input Buffer, which may be per Note in a Voice
Graph. No new effect Presets or subjective quality ranking were added.
