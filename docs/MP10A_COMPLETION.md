# MP10a — GM Instrument Baseline & Timbre Guide

## Scope and starting point

MP10a started from `cb1521b1efe4edcf3b969cfa5e61f440f8f5b62f` on `main`.
The tracked working tree was clean. Existing untracked user ZIPs and
`benchmarks/ai5c/__pycache__/` were retained. AI8 remained Complete. This
milestone adds a standalone measurement harness and documentation only; GM
Production code, Build inputs, Project Format, and preset PCM were not edited.

The AI6b.5 six-preset reference and harness were reviewed and retained as
their original historical probe. Its T02-derived E4 comparison has different
frame extent and timing context. MP10a extends the survey to all 128 Programs
at three registers and adds a focused guitar grid instead of claiming to
repeat or replace the earlier result.

## Reproducible measurement

The harness is `benchmarks/mp10a/gm_baseline/`, with generated raw results in
[`gm_baseline.csv`](../benchmarks/mp10a/gm_baseline.csv) and
[`guitar_diagnostics.csv`](../benchmarks/mp10a/guitar_diagnostics.csv).
It directly invokes `GmPresetId::render` and uses only the local core/DSP
crates. The pinned Nix development environment provides Rust 1.85.1.

Common all-preset condition: 48 kHz, velocity 0.3, 24,000 frames, notes E2
(MIDI 40), E4 (64), and A5 (81). This produced 128 × 3 = 384 measured rows.
The focused 25–29 sweep has 90 rows across three sample rates, four pitches,
three velocities, and three generated frame lengths (one variable per sweep
block). Metrics include Sample Peak, RMS, DC mean, crest factor, exact i32
endpoints, Q4.28 magnitude ≥1 counts, first-50-ms and last-100-ms RMS, and a
short-window autocorrelation pitch candidate/error/confidence.

The preset table is complete and all measured buffers were non-silent. None
hit the internal `i32` endpoints. Eleven rows have one or more samples with
Q4.28 magnitude ≥1.0; this is a PCM full-scale threshold, not an internal
saturation count. No perceptual clipping claim is made. Median RMS across the
128 Programs was −25.22 dBFS at E2, −24.93 dBFS at E4, and −25.50 dBFS at A5.
At a single E4 condition, Program 5 measured −18.26 dBFS RMS and Program 29
−43.51 dBFS RMS. This difference is a source-level observation under these
conditions, not a recommended gain offset or a prediction for a full mix.

Across the 25–29 focused grid, the local pitch candidate's absolute error was
up to 2.921 cents (Program 28). Existing Karplus–Strong already includes
fractional-delay compensation. These candidate measurements motivate deeper
MP10b testing but do not demonstrate a broad tuning failure. Level/decay
measurements and windows are described in the [instrument guide](GM_INSTRUMENT_GUIDE.md).

Repeatability was verified in the same Release build: both CSV commands were
run again and byte-compared with `cmp`. Baseline SHA-256:
`28c6fbcbc1121b431d18adc87189cbcdd89f30634e046bc664f8c5a64b8a8e7a`;
guitar sweep SHA-256:
`5fb7c82285bac8535c4ac28f17c3a407d730a9a7cb661c6f5d8e2b3e4b4d4bcd`.
The exact reproduction commands and metric definitions are in the harness
[README](../benchmarks/mp10a/README.md).

## Optional audition materials

The harness can generate single-note, common-melody, and selected plucked
arpeggio PCM24 comparisons into a caller-chosen local directory. It emits
unadjusted samples and a separate level-adjusted set, together with a CSV of
the per-clip gain. Raw clips preserve the large source-level differences;
adjusted clips target RMS 0.045 under a 0.90 peak ceiling and are for timbre
comparison only. They must not be used to infer source balance. Example:

```sh
nix develop -c cargo run --release --offline --locked \
  --manifest-path benchmarks/mp10a/gm_baseline/Cargo.toml -- \
  --audition-dir /tmp/mp10a-audition
```

No WAV audition output is committed and no all-preset human listening was a
completion condition.

## Evidence boundaries and disposition

- Numeric results are deterministic finite probes, not ratings of tone,
  realism, musical suitability, or audibility.
- Source comments such as “warm,” “bright,” and “body” record synthesis
  design intentions, not independent evidence of the acoustic result.
- No systematic human assessment has been made for these 128 Programs.
- A prior user observation said a guitar-to-Vibraphone substitution improved
  listening comfort in a particular song. The guitar Program and conditions
  are not known; it is not assigned to a Program or treated as a test result.
- Sound Effects 121–128 are excluded from pitch assessment as non-pitched.
- Short generated buffers, fixed velocity, no Note-off, and absent downstream
  effects/mix limit interpretation.

The guide separates source structure, measured behavior, and listening
evidence. It gives context-sensitive use suggestions without prescribing
universal gains. MP10b should preserve existing Program behavior and first
establish controlled pitch/decay/timbre comparisons for Programs 25–29.

## Verification and status

Executed: the Release harness baseline and focused sweep; repeat runs byte
matched; CSV row counts and all 128 Program IDs were checked; optional WAV
generation was exercised outside the repository. Formatting was checked for
the standalone harness. Workspace, cross-target, Nix package, and broad audio
regressions were not repeated: no Production source, Build input, or existing
fixture changed. The prior broad results from the AI8d base revision remain
the applicable reused regression evidence; see
[`AI8d completion`](AI8D_COMPLETION.md) for the recorded verification set.

MP10a is Complete. MP10b, MP10c, and MP10d are Not started. MP10 is In
progress. AI5d, M5.1, and H.3 remain in their existing deferred/incomplete
states.
