# MP10c selected-instrument comparison

This small standalone harness compares legacy model version 1 with explicit
version 2 for GM Programs 25–29 and 33–35. It measures both the complete GM
preset and the corresponding string-source layer so that preset post-processing
is not conflated with the excitation change.

## Conditions and rerun

The committed CSV was generated with the locked harness using the workspace
DSP crate, in the repository's Nix development environment:

```sh
CARGO_TARGET_DIR=/tmp/functone-mp10c-target \
  nix develop -c cargo run --locked --release --manifest-path \
  benchmarks/mp10c/gm_selected_compare/Cargo.toml \
  > benchmarks/mp10c/gm_selected_instrument_comparison.csv
```

The grid is 44.1, 48, and 96 kHz; guitar MIDI notes 40, 52, 64, and 76;
bass MIDI notes 28, 33, 40, and 52; velocity 0.25, 0.55, 0.85, and 1.0;
and 0.5 seconds per render. Every setting renders both versions. An initial
render is used for output comparison, followed by three timed renders. The
output must match on all repeats or the harness exits with an error. There are
1,536 measurement rows (8 programs × 3 rates × 4 notes × 4 velocities × 2
versions × preset/source stage).

CSV columns include sample peak/RMS/DC, first and last 100 ms RMS, crest
factor, bounded autocorrelation pitch estimate and confidence, Q4.28 endpoint
and full-scale-or-beyond sample counts, harmonic projections 2–8 relative to
the fundamental, and min/median/max render nanoseconds. The pitch and harmonic
projections use a short fixed window and are diagnostics, not a complete
spectrum or a tuning certification. `pcm_full_scale_samples` counts absolute
sample values at least 1.0; `q28_endpoint_samples` counts the representable
integer endpoints. Render timings are local observations, not a performance
guarantee.

## Optional listening clips

To write an unadjusted PCM24 phrase and a separately labelled RMS-adjusted
phrase for each program/version pair outside the repository:

```sh
CARGO_TARGET_DIR=/tmp/functone-mp10c-target \
  nix develop -c cargo run --locked --release --manifest-path \
  benchmarks/mp10c/gm_selected_compare/Cargo.toml -- \
  --audition-dir /tmp/mp10c-selected-instrument-audition
```

The level-adjusted clips target RMS 0.045 with a peak cap of 0.90. They are
for timbre comparison only and must not be read as preset balance. The raw
clips preserve the output levels. No human listening result is implied by
generating either set.

The public matched arrangement example is
[`gm_selected_instrument_models.json`](../../examples/authoring/gm_selected_instrument_models.json).
