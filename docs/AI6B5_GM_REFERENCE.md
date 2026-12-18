# AI6b.5 — GM preset reference measurements

These are repeatable measurements for a small set of GM presets, not target
levels, loudness normalization values, or universal instrument corrections.
They describe the built-in GM Source output under the exact conditions below.
Arrangement density, note register, velocity, Gate, Envelope, effects, and
mix gain can all change a part's measured level.

## Matched T02-derived comparison

| 1-based GM Program | Preset | Note | Velocity | Gate | Peak dBFS | RMS dBFS, full Gate |
|---:|---|---|---:|---:|---:|---:|
| 5 | Electric Piano 1 | E4 | 0.3 | 12,857 frames | -12.990 | -17.360 |
| 29 | Electric Guitar (muted) | E4 | 0.3 | 12,857 frames | -21.940 | -40.795 |

Their matched-window RMS difference is **23.435 dB**. This reproduces the
reported relative difference. The earlier private report records -23.380 and
-46.816 dBFS (23.435 dB apart), but does not retain the precise Node Tap,
window boundaries, or analysis domain for that single-note pair. Its absolute
values are about 6.02 dB lower than this direct mono Source probe. The
available evidence cannot align or explain that common offset, so the
absolute measurements are kept distinct. The separate approximately 38 dB
full-song Keys/Guitar stem gap includes arrangement, note density, duration,
register, and velocity; it is not a single-preset level comparison. The T02
mix matrix intentionally reduces that gap.

## Representative Source levels

Matched reference condition: 48 kHz, E4 (MIDI 64, 329.6275569 Hz), velocity
0.3, 112 BPM, half-beat duration rounded to 12,857 frames using the project's
ties-to-even frame conversion. Direct mono GM Source output, no Voice
Envelope, Effect, mix matrix, master gain, or normalization. Samples are
interpreted as Q4.28 and dBFS is calculated from `raw / 2^28`.

| GM Program | Preset | Peak dBFS | Full 12,857-frame RMS dBFS | First 100 ms RMS dBFS | Final 100 ms RMS dBFS |
|---:|---|---:|---:|---:|---:|
| 5 | Electric Piano 1 | -12.990 | -17.360 | -16.779 | -18.064 |
| 29 | Electric Guitar (muted) | -21.940 | -40.795 | -36.522 | -85.193 |
| 34 | Electric Bass (finger) | -24.667 | -39.345 | -35.929 | -47.905 |
| 66 | Alto Sax | -17.078 | -24.257 | -24.924 | -24.371 |
| 12 | Vibraphone | -13.060 | -19.435 | -19.022 | -19.131 |
| 90 | Pad 2 (warm) | -47.858 | -58.510 | -67.331 | -56.363 |

The first/final 100 ms windows are slices of the generated Source interval.
The final window is not a note-off Release measurement: the preset receives a
fixed `frames` count and has no separate note-off event in this probe.

## Interpretation and limits

- Velocity 0.15 and 0.60 comparisons scale the same E4 condition; the harness
  records the actual response per preset. Do not infer a global velocity curve
  from these six examples.
- E2 (MIDI 40) and A5 (MIDI 81) are one-variable pitch comparisons. E4 is a
  matched cross-preset reference, not a recommended register for every part;
  the E2 bass row is useful context for the Finger Bass.
- Quarter-beat, half-beat, and one-beat frame counts show how the chosen RMS
  window changes as a source decays. They do not model a later Voice Release.
- These mono source metrics are not PCM WAV analysis, mix levels, or perceived
  loudness. Short-note LUFS was not used.
- No automatic gain correction follows from this sample. Choose levels in the
  context of the complete arrangement and compare matched Node Taps where
  useful. A Stem is a Node Tap, not a Solo Render or Mix Contribution.

## Reproduction

From the repository root, using the pinned Nix toolchain:

```sh
nix develop -c cargo run --release --offline --locked \
  --manifest-path benchmarks/ai6b5/gm_reference/Cargo.toml \
  > benchmarks/ai6b5/representative_measurements.csv
sha256sum benchmarks/ai6b5/representative_measurements.csv
```

The harness directly invokes the same public `GmPresetId::render` source
functions used by GM source lowering. It performs no File I/O and uses no
randomness. The checked CSV SHA-256 is
`0c1a0ac5506400bc5d6455f305f3692a41ef2fcdde061483eff83daedbd92366` for the
recorded source/build inputs. Three invocations in the same Release build
produced byte-identical CSVs. See
[`benchmarks/ai6b5/README.md`](../benchmarks/ai6b5/README.md) and the raw
[`CSV`](../benchmarks/ai6b5/representative_measurements.csv).
