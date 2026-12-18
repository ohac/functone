# AI6b.5 GM Reference Harness

This small deterministic harness measures selected built-in GM Source
presets, not all 128 presets and not complete song mixes. It calls the public
DSP `GmPresetId::render` functions directly; samples are mono Q4.28.

## Re-run

From the repository root:

```sh
nix develop -c cargo run --release --offline --locked \
  --manifest-path benchmarks/ai6b5/gm_reference/Cargo.toml \
  > benchmarks/ai6b5/representative_measurements.csv
```

For an unchanged source tree and pinned toolchain, the recorded CSV is
`0c1a0ac5506400bc5d6455f305f3692a41ef2fcdde061483eff83daedbd92366`.
The same Release executable was run three times and all CSV bytes matched.
The generated WAVs are not stored because the harness measures in-memory
Source samples and emits only numeric rows.
The recorded toolchain is rustc 1.85.1 / Cargo 1.85.1; the Release harness
binary SHA-256 is
`8e03d83a629f4024eeeb8ec5c65c6527574c38bf3ec14abc4a22471f703d9b89`.

## Conditions

- 48,000 Hz; 1-based GM Program numbering.
- Reference note MIDI 64 (E4), 329.6275569 Hz; velocity 0.3; half beat at
  112 BPM, ties-to-even converted to 12,857 frames.
- Each preset also varies one factor at a time from that reference: velocity
  0.15/0.60, pitch E2/A5, and Gate duration quarter-beat/one-beat.
- No Voice Envelope, Effect, Mix Gain, stereo placement, or normalization.
- CSV includes peak, RMS across generated frames, first 100 ms RMS, and final
  100 ms RMS. The final window is still within the generated source; it is not
  a note-off Release window.
- Peak and RMS use `Sample::raw()/2^28`; dBFS uses `20 log10(amplitude)`.
- No LUFs are computed for these short source events.

The source code is in `gm_reference/src/main.rs`; its standalone manifest and
lockfile pin dependency resolution. The six measured presets are Electric
Piano 1 (5), Muted Electric Guitar (29), Finger Bass (34), Alto Sax (66),
Vibraphone (12), and Warm Pad (90). The 5-vs-29 matched Source RMS gap is
23.435 dB, reproducing the earlier relative observation. The prior private
Node Tap values were each about 6.02 dB lower; that common absolute offset is
not explained by this Source-only probe and is not silently reconciled.
