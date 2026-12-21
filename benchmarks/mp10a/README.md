# MP10a GM Instrument Baseline

This standalone, deterministic harness directly calls the 128 public
`GmPresetId::render` implementations. It does not change the CLI, DSP, or
Project Format. Build and run with the repository-pinned Nix toolchain:

```sh
nix develop -c cargo run --release --offline --locked \
  --manifest-path benchmarks/mp10a/gm_baseline/Cargo.toml \
  > benchmarks/mp10a/gm_baseline.csv
nix develop -c cargo run --release --offline --locked \
  --manifest-path benchmarks/mp10a/gm_baseline/Cargo.toml -- --guitar-details \
  > benchmarks/mp10a/guitar_diagnostics.csv
```

The baseline uses 48 kHz, 0.3 velocity, 24,000 generated frames (0.5 s), and
MIDI notes 40, 64, and 81 (E2, E4, A5). Each row is one direct mono Source
render without a Sequence Envelope, effects, mix, or normalization. The CSV
stores the exact requested frequency, Source-level sample metrics, beginning
and ending window RMS, and a short-window normalized-autocorrelation pitch
candidate. Programs 121–128 are marked as non-pitched for the pitch field.
The estimator is a diagnostic, not a tuning certification; aperiodic,
inharmonic, transient, or strongly evolving sounds can make it ambiguous.

`i32_endpoint_samples` counts samples exactly at the internal integer type's
minimum or maximum. `pcm_full_scale_or_more_samples` counts Q4.28 values whose
magnitude is at least 1.0. The latter are not internal saturation counts, and
would be subject to the selected PCM encoder's full-scale behavior. Neither
metric alone is an audible clipping judgment. The last-100-ms window is still
inside a generated Source buffer; it is not a Note-off or Release test.

The extra Programs 25–29 sweep varies sample rate (44.1/48/96 kHz), register
(MIDI 40/52/64/76), velocity (0.15/0.30/0.60), and generated extent
(12,000/24,000/48,000 frames at 48 kHz). It records pitch candidates and
window metrics. It does not separate listening quality from numerical
behavior, and generated frame extent is not an authored Gate experiment.

For optional listening comparisons, produce local PCM24 WAVs:

```sh
nix develop -c cargo run --release --offline --locked \
  --manifest-path benchmarks/mp10a/gm_baseline/Cargo.toml -- \
  --audition-dir /tmp/mp10a-audition
```

The `*_unadjusted_pcm24.wav` files retain each preset's source level. The
`*_level_adjusted_pcm24.wav` files are a separate comparison set: each clip is
scaled toward RMS 0.045, capped so its sample peak does not exceed 0.90. The
CSV records each applied linear gain. The files contain a single E4 sequence,
a short common melody, and an arpeggio for selected plucked/tuned programs.
These are generated artifacts and should remain outside the repository. The
adjusted files are only for timbre comparison; they must not be used to infer
the original preset balance.

For repeatability, run each CSV command twice in the same build and compare
the outputs with `cmp`. The checked baseline and guitar sweep hashes are
recorded in [`../../docs/MP10A_COMPLETION.md`](../../docs/MP10A_COMPLETION.md).
Check coverage, stable IDs, numeric finiteness, and the sweep grid with:

```sh
python3 benchmarks/mp10a/verify_results.py
```
