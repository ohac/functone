# MP11c — Tremolo and Auto Pan

## Result

MP11c adds the Pure `tremolo` and `auto_pan` DSP operations and exposes both
through Early CLI Projects. MP11a, MP11b, and MP11c are Complete; MP11d is Not
started and MP11 remains In progress. No external dependency, unsafe code, or
Resource Profile change was added.

## DSP and parameter contract

Both APIs take `rate_hz`, `depth`, `phase_cycles`, and the Project Sample Rate.
The shared deterministic sine LFO measures phase from the input Buffer's first
frame. Rate must be finite and in `[0, Nyquist)`, depth finite in `[0, 1]`,
and phase finite in cycles. A zero rate holds the specified phase as a static
control. No full-length LFO or other auxiliary Buffer is allocated. Samples
are processed in f64 and quantized once through the existing Q4.28 `Sample`
conversion. Both operations are Pure and preserve start Frame and Frame Count.

Tremolo uses `gain = 1 - depth * (1 - sin(phase)) / 2`. Its gain is in
`[1-depth, 1]`: it never boosts or applies makeup gain. One gain is shared by
all input channels, and channel count is preserved. At depth zero it returns
the input samples exactly after validating all parameters.

Auto Pan uses `p = depth * sin(phase)`. Mono input becomes Stereo using
equal-power gains `sqrt((1-p)/2)` and `sqrt((1+p)/2)`. A centered Mono signal
therefore has about −3.01 dB per output channel, including at depth zero. This
differs from Stereo Chorus Mix 0, which duplicates Mono at unity to both
channels. Stereo input uses attenuation-only auto balance: Left gain is
`1-max(p,0)` and Right gain is `1+min(p,0)`. It never crossfeeds, sums to
Mono, or boosts. Stereo depth zero is sample-identical to the input.

Positive `p` moves Mono toward the right and attenuates only the left side for
Stereo. This sign is opposite to `stereo_balance`, where a positive value
means stronger Left RMS. Existing `stereo_balance` behavior is unchanged.
Auto Pan accepts one or two input channels and always emits two; three or more
channels are rejected.

## Graph and Resource integration

`AudioOp::Tremolo` and `AudioOp::AutoPan` include every parameter and Sample
Rate in their Render Keys. Both operations are supported in normal Graphs,
Composed Graphs, and Sequence Voice Graphs, plus Node Output, Stem, and Exact
Range rendering. Tremolo preserves inferred channel count; Auto Pan changes
Mono or Stereo to two channels. Existing Stereo Voice and per-note Pan
contracts remain in force.

Resource preflight accounts for Tremolo using the input channel count and
Auto Pan using two output channels. Both preserve the input extent and add no
tail. They allocate no long-lived LFO buffer. Parameter checks still run at
depth zero and for empty input.

## Example and measurements

[`tremolo_auto_pan_project.json`](../examples/early_cli/tremolo_auto_pan_project.json)
is a 48 kHz GM Electric Piano example with selectable `dry`, `tremolo`, and
`auto_pan` outputs. Each output is 96,000 frames. The optional measurement
script is [`run_measurements.py`](../benchmarks/mp11c/run_measurements.py);
its captured machine-readable result is
[`measurements.json`](../benchmarks/mp11c/measurements.json). It renders
PCM24 WAVs outside the repository and performs a second render of each output
to check its hash.

The recorded run used the Native Release CLI on NixOS x86_64. Binary SHA-256:
`f702e4987b3cbf5c4532f46f557c0010e64e9b1b0fcd674af062889fa24d57c7`.
Times below are single process-inclusive observations, not performance
claims.

| Output | Channels | Peak | RMS | L/R correlation | Mono fold-down RMS | PCM24 rail samples | WAV bytes | Wall ms | SHA-256 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Dry | 1 | 0.44737 | 0.14942 | — | 0.14942 | 0 | 288,044 | 13.015 | `1933ebbc1d45a7181c42ae392945bdb796987a180c2ab8fc7f069870bec41402` |
| Tremolo | 1 | 0.42166 | 0.11810 | — | 0.11810 | 0 | 288,044 | 16.336 | `9a35d72749da3c7ab8c33b1b3ca520c6ffffaf5f6ee56da97d1090a98e9eebcc` |
| Auto Pan | 2 | 0.31946 | 0.10566 | 0.89853 | 0.10110 | 0 | 576,044 | 20.384 | `f1b810c09ea91a0cc8f4e265263d05c277579bcc6b68bbfc1cbdb2d79de0e159` |

The Auto Pan channel RMS is measured per 250 ms window and included in the
JSON result. The overall correlation and levels describe this short piano
fixture only; they are not quality targets. All three repeat hashes matched.

## Verification

On NixOS x86_64 with the locked workspace toolchain:

- `cargo fmt --all --check` — passed.
- `cargo test --workspace --locked` — passed, including DSP, CLI discovery,
  Project, Node, Stem, Exact Range, MP11a, MP11b, and the new MP11c tests.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- `cargo build --workspace --release --locked` — passed.
- Workspace checks and Release builds for `wasm32-unknown-unknown` and
  `wasm32-wasip1` — passed; the Release WASI smoke module ran under Wasmtime.
- Canonical regression — all four canonical WAVs and five Frequency of Blue
  Stem WAVs matched expected hashes and sizes; the generated Stem Manifest
  entries matched their WAVs. Manifest JSON serialization remains informational
  and can differ.
- MP8b, MP8c, MP9a–MP9c, and MP10b/MP10c recorded example WAV hashes — all
  matched. MP10d's 65 recipe outputs and repeat hashes matched. MP10e's
  integration/cache harness passed. MP11a's four WAV hashes/sizes and MP11b's
  five outputs matched their recorded measurements.
- JSON checks, Markdown links, and `git diff --check` — passed.

## Remaining scope

The recorded verification above identifies the NixOS x86_64 host and locked
workspace toolchain, but does not list separate `nix flake check` or Nix
package-build commands. MP11d's Nix checks are recorded in its completion
report as validation of the integrated tree; they are not retroactively
reported as commands executed during the MP11c run.

These are single sine LFO operations, not multi-voice modulation effects.
Auto Pan's Stereo mode attenuates existing channels and does not create
cross-channel motion. Effect Presets and Recipes were subsequently added in
MP11d.
