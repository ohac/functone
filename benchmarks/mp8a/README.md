# MP8a Stereo FDN fixture

`crates/functone-dsp/examples/mp8a_compare.rs` is the deterministic Release
comparison harness. It uses 48 kHz, 480,000 stereo frames, a fixed two-tone
per-channel input, `decay_seconds=2.4`, `damping=0.42`, `size=0.67`, and
`mix=0.35`. The `legacy` mode runs the existing FDN, which independently
processes the two channels. The `stereo` mode runs one shared Mid/Side FDN with
`width=0.75` and zero predelay. Each child warms once, drops the warm-up output,
then measures five complete renders and reports their median and range. The
process output includes peak, per-channel RMS, active-window L/R correlation,
Side/Mid RMS ratio, Q4.28 output hash, and saturated sample count.

Build and run from the repository root:

```sh
nix develop -c cargo build -p functone-dsp --release --example mp8a_compare --locked
for mode in legacy stereo legacy stereo legacy stereo; do
  /run/current-system/sw/bin/time -f "mode=$mode wall=%e user=%U sys=%S peak_rss_kib=%M" \
    target/release/examples/mp8a_compare "$mode" 480000
done
```

The MP8b re-run used NixOS 27.05, Linux 6.18.67, x86_64, AMD Ryzen 9 5900X,
Rust/Cargo 1.85.1. The re-built Release harness SHA-256 was
`040d0afc589c694f8e7fc94abfa6db7bff79c02dbec21b83148424ca1a5b53be`.

## Recorded paired run

Three independent child processes per mode were run in alternating order.
The per-child timings below are the median of five measured renders; process
Wall/CPU/RSS values include input creation, warm-up, output and analysis.

| Mode | Per-child render median ms (range) | Process wall s | User s | Sys s | Peak RSS KiB | Q4.28 output SHA-256 |
|---|---:|---:|---:|---:|---:|---|
| Legacy two independent channel FDNs | child medians 36.389 (35.877–36.573) | 0.26, 0.27, 0.26 | 0.25, 0.25, 0.26 | 0.01, 0.01, 0.00 | 13868–14060 (median 14004) | `176520b95089b1bcbd49bc66220d473938ce3203fe798c79a0804f7d8e691bc2` |
| Shared stereo FDN | child medians 25.580 (25.458–26.004) | 0.21, 0.21, 0.21 | 0.20, 0.20, 0.20 | 0.00, 0.00, 0.00 | 13068–13984 (median 13900) | `92a4b9ba27e4a38ea06436f98c36e96de2332646029407ed46dc3f1b5906a25e` |

The re-run kept the same Q4.28 hashes as the earlier source-level run at
`width=0.75`. The measured render time was lower for this fixture; peak-RSS
ranges overlap and do not establish a memory reduction. The two output hashes are expected to
differ because the stereo network intentionally couples Mid and Side and has
different wet decoding. Existing `fdn_reverb()` already reuses one set of eight
line buffers sequentially between input channels, so this is not evidence of
halved delay-line memory or a general speedup guarantee.

## Signal measurements from deterministic DSP tests

- Mono impulse, 48 kHz, T60 1.2 s, damping 0.3: RMS for frames 2,000–14,000,
  16,000–30,000, and 32,000–48,000 is printed by the test. The measured
  sequence decreases monotonically.
- Mono-fold impulse tail (frames 18,000–48,000): T60 0.45 s RMS
  `0.000002219`; T60 2.2 s RMS `0.000447284`.
- 16,384-point Hann spectrum of the mono-fold tail, frames 12,000–28,384,
  high/low energy ratio (4 kHz+ / 1 kHz and below): damping 0.0
  `20.340530390`; damping 0.85 `0.000000023`.
- Left-only impulse active tail, frames 4,000–48,000: L/R correlation
  `0.315789009`, Side/Mid RMS `-2.835 dB`, fold-down RMS `0.000539962`.
  Inverse-polarity input retained Side RMS `0.000549728`; it was not removed by
  a Mono Sum.
- Full benchmark fixture peak was `0.138500299` in both modes; saturated
  samples were zero. Stereo benchmark fixture correlation and Side/Mid ratio
  are emitted per child.
- A 10 ms predelay at 48 kHz moved the first wet sample by exactly 480 frames.
  Predelay frame conversion tests also cover ties-to-even at 0.5 and 1.5
  frames. The output frame count remains the input frame count.

These are deterministic fixture observations, not perceptual quality targets.
