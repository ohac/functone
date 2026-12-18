# AI6b.3a small Resource probe

This harness is an audit aid, not a performance or allocation benchmark. It
uses existing small Early CLI Projects and derives three small graph-only
variants in a temporary directory. The derived projects and WAVs are not
retained. No checked-in Example is edited.

```sh
python3 benchmarks/ai6b3a/resource_probe.py \
  --binary target/release/functone --profile standard \
  --output /tmp/ai6b3a-probe.json
```

The script runs `validate --json` and full `render --json` for each case,
records each Project/WAV SHA-256 and `render_plan`, and derives a cumulative
logical payload proxy (`intermediate_channel_frames * 4`). This proxy assumes
the documented 4-byte i32 Sample and is not an allocation, peak-live, RSS, or
copy count. The captured run is in `small_probe_results.json`, using Release
binary SHA-256
`088142edc8f673cd1698b13a3b59f691f6bf52fbdb05b7b959c58feef53af522`.

| Case | Source | Planned output frames | Intermediate channel-frames | Derived logical payload | WAV bytes |
|---|---|---:|---:|---:|---:|
| D1 Source→Gain | `sine_gain_project.json` | 48,000 | 96,000 | 384,000 B | 144,044 |
| D2 Source→Gain×3 | generated from `sine_gain_project.json` | 48,000 | 192,000 | 768,000 B | 144,044 |
| D3 Biquad→Compressor→Limiter | `mp2a_effects_project.json` | 96,000 | 384,000 | 1,536,000 B | 288,044 |
| D4 shared Source→2 Gain branches→Mix | generated from `sine_gain_project.json` | 48,000 | 240,000 | 960,000 B | 288,044 |
| D5 shared Source→4 Gain branches→Mix | generated from `sine_gain_project.json` | 48,000 | 336,000 | 1,344,000 B | 288,044 |
| D7 multi-renderer graph / Mix | `multi_part_project.json` | 192,000 | 1,057,201 | 4,228,804 B | 1,152,044 |
| D9 padded Delay/Reverb chain | `mp2b_delay_reverb_project.json` | 288,000 | 1,248,000 | 4,992,000 B | 864,044 |
| D10 Sample Source / placement | `one_shot/functone.json` | 192,000 | 624,000 | 2,496,000 B | 576,044 |

All cases validated and rendered at `standard`. The D4/D5 variants share one
Source Node but each branch and the Mix are distinct output Nodes; the
composition used for D7 includes multi-part voice activity. This confirms
that the CLI's cumulative plan increases with produced nodes even when source
work is shared. It does not measure the live-set reduction opportunity. D6
dry/wet, D8 many-voice, and effect-tail cases are represented by existing
fixtures or implementation analysis in
[`../../docs/AI6B3A_RESOURCE_MEMORY_AUDIT.md`](../../docs/AI6B3A_RESOURCE_MEMORY_AUDIT.md),
not all as isolated synthetic tests.

Historical scaling context is in `docs/AI5C_COMPLETION.md`; this probe is a
new small structural check, not a replacement or extension of those large
measurements. Do not interpret the JSON's four-byte proxy as measured RSS.
