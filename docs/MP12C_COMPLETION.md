# MP12c — Guitar Amp and Cabinet Simulation

## Implementation

MP12c adds Pure DSP APIs `guitar_amp()` and `guitar_cabinet()`, AudioOps,
Project Operations, Preflight, graph lowering, and Discovery. The existing GM
models, Distortion DSP and presets, Project Format version, and MP12a/b output
contracts are unchanged.

`guitar_amp` requires `kind` (`clean`, `tanh`, `cubic`, or `hard_clip`),
`drive` in `[0,12]`, `bass_db`, `mid_db`, and `treble_db` in `[-12,12]`,
`master_db` in `[-24,12]`, and `oversample_factor` in `{1,2,4,8}`. All numeric
values must be finite. Clean requires factor 1, uses linear drive, and does
not invoke nonlinear DSP or oversampling. Other kinds reuse the existing
Distortion DSP at Tone 1 / Mix 1. The order is 75 Hz HPF; clean linear gain or
nonlinear shaping; 120 Hz Low Shelf, 750 Hz Peaking EQ, and 3 kHz High Shelf;
then Master Gain. HPF Q is `1/sqrt(2)`, Peaking Q is 0.9, shelf slope is 1.

`guitar_cabinet` requires finite positive `low_cut_hz`, `resonance_hz`,
`mid_hz`, and `high_cut_hz` below Nyquist; `low_cut_hz` must be less than
`high_cut_hz`. Both gain fields are bounded to `[-12,12]` dB. The order is
HPF (Q `1/sqrt(2)`), resonance Peaking (120 Hz / +2 dB / Q 1.0 by default),
mid Peaking (2 kHz / +2 dB / Q 0.9 by default), and two cascaded second-order
Low-pass filters (Q `1/sqrt(2)` each) at the high-cut frequency. The cascade
is not a fourth-order Butterworth alignment and measures about −6 dB at the
shared cutoff. Both operations process channels independently and preserve
start frame, channel count, and frame count. They add no automatic tail.

These are generic algorithmic tone models, not circuit, manufacturer,
cabinet, or microphone recreations. There is no IR, normalization, limiter,
noise, hum, sag, or fixed post-effect chain. Explicit `audio_pad` can provide
more filter input/tail frames. The amp belongs after the instrument Sequence
Renderer to shape the combined guitar signal.

## Resource plan

The nonlinear amp composes the existing `distortion_buffer_plan()` with one
transient Biquad PCM scratch buffer. DSP and Preflight use the same checked
plan, including oversampled Sample Rate/Frame dimensions, kernel bytes,
integer/platform limits, and the 128 MiB peak auxiliary limit. Clean avoids
the Distortion plan. Cabinet uses a transient Q4.28 scratch buffer for the
current Biquad stage; it does not allocate a new full-length buffer per stage.
PCM channel-frame Resource accounting remains separate from auxiliary bytes.
Resource Profile limits were not increased. At 48 kHz, an approximate nonlinear
amp frame ceiling before small kernel metadata is
`128 MiB / (4 * channels * (2 * oversample_factor + 1))`: about 41 s Mono / 21 s
Stereo at 8x, 78 s / 39 s at 4x. The checked planner can reject slightly
earlier. Cabinet still checks platform allocation dimensions and normal
Resource limits.

## Example and measurements

[`guitar_amp_cabinet_project.json`](../examples/early_cli/guitar_amp_cabinet_project.json)
uses GM Program 28 v2 and has five graph taps: Dry, Clean Amp + Cabinet,
Crunch Amp, Crunch Amp + Cabinet, and High Gain Amp + Cabinet. It validates
with `standard`; each tap is Mono, 48 kHz, 205,714 frames. Two renders of each
tap matched byte-for-byte. Recorded PCM24 WAV summaries from the release CLI:

| Output | SHA-256 | Sample Peak dBFS | RMS dBFS | PCM full-scale samples |
|---|---|---:|---:|---:|
| Dry | `204af7ae0a2819a9b2a9b6e5db59b87755775fd02689074b397aa4bc48e049f2` | −2.152 | −20.722 | 0 |
| Clean Amp + Cabinet | `06ea266e797f3d3a8a5496eb4fa5e44ae5f59ae3b84519e92b9105e31695fd7d` | −8.083 | −22.255 | 0 |
| Crunch Amp | `890f7f05f5498a539081e136d240f362b7064ae6f5972c43ff53066d45a2a166` | −4.265 | −15.635 | 0 |
| Crunch Amp + Cabinet | `5fb6fbcea620870f714ae6ead4e691efa6e70df601f22502e69ee048a636e565` | −5.048 | −16.113 | 0 |
| High Gain Amp + Cabinet | `090fe5bcab0a02c3abefbac78c24fd82fadeb3291740dd8f2ade702173516014` | −6.555 | −16.061 | 0 |

The measurements are fixture-specific and do not rank tone quality. The
[`measure_response.py`](../benchmarks/mp12c/measure_response.py) harness
generates deterministic one-second sine Projects, renders them with the
public CLI and estimates the final-half-second fundamental by direct
sin/cos projection. [`response.csv`](../benchmarks/mp12c/response.csv) records
100 Hz, 750 Hz, 3 kHz and 6 kHz at 44.1, 48 and 96 kHz for a clean amp, a
nonlinear Tanh amp, and the default cabinet. At 48 kHz, for example, Clean is
−1.194 dB at 100 Hz and approximately 0 dB at the higher probe frequencies;
the Cabinet is +0.277 dB at 100 Hz, +0.427 dB at 750 Hz, +0.297 dB at 3 kHz,
and −9.880 dB at 6 kHz. Tanh fundamental gain depends on input level and the
probe's generated harmonics; these observations describe this fixture, not a
linear frequency response. Public WAV statistics do not expose internal
Q4.28 endpoint counts; the DSP unit suite separately confirms that a
deliberately extreme high-gain fixture reaches the signed Q4.28 rails. The
CSV explicitly labels this statistic unavailable for its PCM24 measurements.

The integration test confirms Validate/Render, repeated WAV equality, Exact
Range PCM agreement with the corresponding full-render slice, and matching
Node Output and Stem WAVs. DSP tests exercise position/channel/frame
preservation, Clean and nonlinear paths, high-frequency cabinet attenuation,
determinism, invalid parameter rejection, and oversized-plan rejection.
Graph Cache tests confirm Pure classification and cache misses after changing
amp Master Gain or cabinet high-cut frequency.

## Verification record

Run on NixOS using the repository Nix development environment and Rust/Cargo
1.85.1. `cargo test --workspace` passed (including 429 DSP unit tests, CLI
integration tests, examples, and doc tests); `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo build --release --workspace` passed. Workspace check and Release build
passed for `wasm32-unknown-unknown` and `wasm32-wasip1`; the Release
`wasm-smoke.wasm` ran under Wasmtime. `nix flake check` and `nix build
.#functone --no-link` passed. The dedicated MP12c integration test validated
and rendered all five outputs, repeated each render, and checked Exact Range,
Node Output, Stem, and Voice Graph paths. The response harness ran all 36
sample-rate/frequency/operation conditions; its CSV is checked in. JSON
parsing, relative Markdown links, and `git diff --check` passed. No human
listening was required.

WAV statistics and response measurements are not treated as proof of acoustic
quality.

## Existing audio regressions

The Native Release CLI reran the AI5f canonical harness: all four canonical
WAVs and five Frequency of Blue Stem WAVs matched their recorded SHA-256 and
byte sizes. Manifest-declared Stem hashes and sizes also matched the WAVs;
the serialized Manifest JSON hash remains informational and differs because
its metadata is not an audio artifact. MP8b, MP8c, MP9a, MP9b, MP9c, MP10b,
and MP10c public Projects were rendered and each matched its recorded WAV
hash and size.

`benchmarks/mp12a/run_measurements.py` reproduced all five recorded Wah
hashes and repeat renders. `benchmarks/mp12b/run_measurements.py` reproduced
the six documented Drive hashes; the explicit settings and Distortion Preset
outputs still matched exactly. MP10d's harness checked seven Recipes / 65
stage outputs and all repeat hashes. MP10e integration reported four Cold
misses, four Warm hits, and a changed-downstream-effect WAV matching its
uncached counterpart. MP11d reported all seven Preset equivalences and all
three Recipe repeat renders successful, including its cache output check.
These regressions used temporary WAV/Cache output and did not add generated
audio to the repository.

## Remaining limits

No manufacturer circuit, speaker/microphone geometry, convolution IR,
modulation, or dynamic power-supply model is included. The fixed amp EQ
centers and cabinet Q values are not user-configurable. Clean rejects a
non-unity oversampling factor rather than silently ignoring it. MP12d remains
responsible for formal guitar presets and recipes; MP12 overall is not yet
complete.
