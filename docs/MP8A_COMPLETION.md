# MP8a Stereo FDN Reverb DSP

Status: **Complete**. MP8 overall remains in progress; this stage adds only a
standalone `functone-dsp` operation. It does not add an Early CLI Operation,
AudioOp, Graph/Preflight registration, Resource Profile accounting, early
reflections, or presets.

## API and signal structure

The public API is `StereoFdnReverbSpec`, `StereoFdnReverbError`, and
`stereo_fdn_reverb(&AudioBuffer, StereoFdnReverbSpec)`. It accepts one or two
input channels, always returns stereo, and preserves the input frame count.
Three-or-more channels are rejected. No tail extension or random state is
used; the operation is Pure.

The new path owns one set of eight mutually-prime delay lines and performs one
normalized `H8/sqrt(8)` Walsh-Hadamard feedback transform per frame. It reuses
the existing 48 kHz reference lengths `[1187, 1381, 1607, 1871, 2179, 2539,
2957, 3449]`, size scaling `0.25 + 1.25*size`, per-line T60 gain
`10^(-3 * delay_seconds / decay_seconds)`, and one-pole damping state. The
existing `fdn_reverb()` body, API, error enum, and PCM output were not changed.

For stereo input, `Mid=(L+R)/2` and `Side=(L-R)/2`; mono uses its input as Mid
and zero as Side. Both are injected with orthonormal Hadamard rows 0 and 1,
respectively. Wet Mid and Side are read with rows 2 and 3. Each vector has
coefficients of magnitude `1/sqrt(8)`, and all four rows are pairwise
orthogonal. The normalized Hadamard butterfly is applied to delayed taps
before feedback; the two injection values are then added to the corresponding
line writes. Wet output is `Wet L=Wet Mid+width*Wet Side` and
`Wet R=Wet Mid-width*Wet Side`. Width is absent from injection, damping, and
feedback. Dry is mixed per original channel after the Wet decode, so changing
width cannot change dry localization. Width 0 makes Wet L and Wet R equal.

Parameters:

- `decay_seconds`: finite and positive.
- `damping`: finite in `[0,1)`.
- `size`, `mix`, `width`: finite in `[0,1]`.
- `predelay_seconds`: finite in `[0,0.25]`.
- `sample_rate`: existing validated `SampleRate`.

Predelay converts seconds to frames with nearest ties-to-even rounding of
`predelay_seconds * sample_rate`. Zero frames bypass the delay buffers. A
positive delay uses two f64 rings of exactly that many frames: each frame reads
the old Mid/Side values before writing the current values and advancing the
ring. The conversion is checked against the rounded frame value for 0.25
seconds at the selected rate. It is applied before FDN injection only; dry is
not delayed. Delay-line scaling retains the legacy FDN's `f64::round()`
conversion and is not changed to the predelay rule.

Each derived feedback gain must be finite and satisfy `0 <= gain < 1`. If a
very large decay causes floating-point rounding to 1.0, the function returns
`UnstableFeedback`. Underflow to zero remains stable. Output values pass
through `Sample::from_f64`, preserving Q4.28 nearest ties-to-even rounding and
saturation; any non-finite intermediate/result is rejected. Mix zero returns
an exact copy of stereo input or exact dual-mono copies for mono input. Empty
non-dry renders return empty stereo. Silent input remains silent.

## DSP tests and measurements

Executed `nix develop -c cargo test -p functone-dsp stereo_fdn --locked
-- --nocapture` on NixOS 27.05, Linux 6.18.67 x86_64, AMD Ryzen 9 5900X,
Rust/Cargo 1.85.1. Tests cover invalid values and unstable feedback, mono and
dual-mono byte equality, 3-channel rejection, exact dry behavior, Width 0,
crossfeed from left-only and right-only input, preservation of inverse-polarity
Side, exact predelay offsets and ties-to-even cases, deterministic repeated
renders, and 44.1/48/96 kHz operation over ten seconds of input per rate.

Deterministic measurements from the test fixture:

| Measurement | Result |
|---|---:|
| Mono-fold impulse, T60 0.45 s, damping 0.2; RMS frames 18,000–48,000 | 0.000002219 |
| Mono-fold impulse, T60 2.2 s, damping 0.2; same RMS window | 0.000447284 |
| 16,384 Hann spectrum, 4 kHz+ / <=1 kHz energy, damping 0.0 | 20.340530390 |
| Same spectrum ratio, damping 0.85 | 0.000000023 |
| Left-only input active-window L/R correlation, frames 4,000–48,000 | 0.315789009 |
| Left-only active-window Side/Mid RMS | -2.835 dB |
| Left-only active-window mono fold-down RMS | 0.000539962 |
| Inverse-polarity input active-window Side RMS | 0.000549728 |
| 10 ms predelay first-wet-frame displacement at 48 kHz | exactly 480 frames |

The tests also verify Width 0's wet dual mono, Width 0.5's half Side level
(within one Q4.28 LSB), and that Width 1 produces distinct wet channels for an
in-phase stereo impulse. The dry Mid is invariant as Width changes at a mixed
setting. No full-scale saturation occurred
in the 10-second comparison fixture (peak `0.138500299`, zero rail samples).
These measurements describe this fixture and are not subjective quality
criteria. Correlation is computed only over active windows; near-silent windows
are not used as a reverb-quality claim.

## Performance comparison

The reproducible harness is
[`benchmarks/mp8a/README.md`](../benchmarks/mp8a/README.md), with source at
[`mp8a_compare.rs`](../crates/functone-dsp/examples/mp8a_compare.rs). It uses
the same 48 kHz, 480,000-frame stereo signal and T60/Damping/Size/Mix values
for legacy `fdn_reverb()` and the new stereo path (Width 0.75, zero predelay).
One warm-up is followed by five timed renders in each child. Three independent
children per mode were run in alternating order.

The legacy per-child median was 35.692 ms (three-run range 35.627–35.812 ms);
the stereo median was 28.099 ms (28.036–28.247 ms). Process Wall times were
0.26/0.26/0.26 s versus 0.23/0.22/0.22 s, and CPU user times were
0.25/0.25/0.25 s versus 0.21/0.21/0.21 s. Child Peak RSS was
13,836/13,300/14,168 KiB versus 13,500/13,488/14,084 KiB. RSS ranges overlap;
this does not establish a memory reduction. Legacy FDN already allocates one
set of eight delay lines and resets/reuses them for each channel, so “one FDN
instead of two” refers to one coupled network transform, not half the delay
line allocation. Timings are host/fixture observations, not guarantees.
Output hashes differ intentionally because the stereo signal path differs;
within each mode hashes were identical across all three children:

- legacy: `176520b95089b1bcbd49bc66220d473938ce3203fe798c79a0804f7d8e691bc2`
- stereo: `92a4b9ba27e4a38ea06436f98c36e96de2332646029407ed46dc3f1b5906a25e`

MP8b re-ran the paired harness after reconciling the documented width with the
fixture's actual `width=0.75`. The rebuilt harness SHA-256 was
`040d0afc589c694f8e7fc94abfa6db7bff79c02dbec21b83148424ca1a5b53be`; all
three child outputs per mode retained the same Q4.28 hashes above. The new
per-child render medians were 36.389 ms (35.877–36.573) for legacy and 25.580
ms (25.458–26.004) for shared stereo. Peak RSS ranges were 13,868–14,060 KiB
and 13,068–13,984 KiB respectively and overlap. See the benchmark README for
per-process wall, CPU, RSS values and conditions.

## Verification

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — all tests and doctests
  passed, including the new Stereo FDN tests and existing MP6/MP7 tests.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --workspace --release --locked` — passed.
- Workspace checks for `wasm32-unknown-unknown` and `wasm32-wasip1`, plus
  Release builds of `functone-wasm` for both targets — passed.
- `wasmtime target/wasm32-wasip1/release/wasm-smoke.wasm` — passed.
- `nix flake check` — passed with one executed `x86_64-linux` check action;
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` were excluded as
  incompatible systems.
- `nix build .#functone --no-link` — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` against the Release CLI —
  all four AI5f canonical WAVs and five Frequency of Blue Stem WAVs matched
  their hashes and sizes; Stem Manifest hash/size entries matched the WAVs.
  Manifest JSON metadata differed informationally as expected.
- The existing MP2b test
  `mp2b_delay_reverb_and_fdn_preserve_extent_and_render_explicit_tail` passed;
  this checks Project-rendered legacy FDN behavior and explicit tail padding.

No early reflections, modulation, CLI wiring, tail extension, Resource
integration, or stereo presets are part of MP8a. They remain for MP8b–MP8d.
