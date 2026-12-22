# MP10b GM Guitar Comparison

The standalone harness calls the public GM preset API directly and does not
include Sequence Envelope, mix, or loudness normalization in its measurement
CSV. It compares legacy model version 1 and the explicit MP10b version 2 for
Programs 27 (Jazz) and 28 (Clean).

```sh
CARGO_TARGET_DIR=/tmp/functone-mp10b-target nix develop -c cargo run \
  --release --offline --locked \
  --manifest-path benchmarks/mp10b/gm_guitar_compare/Cargo.toml \
  > benchmarks/mp10b/gm_guitar_comparison.csv
```

The deterministic grid has 288 rows: two Programs × two model versions ×
three sample rates (44.1, 48, 96 kHz) × four MIDI notes (40, 52, 64, 76) ×
three velocities (0.25, 0.55, 0.85). Each render is 0.5 seconds at its own
sample rate. Half of the rows are complete GM Preset renders. The other half
compare the actual legacy Karplus–Strong source and new plucked-string source
directly, using the corresponding Program's parameters but without downstream
filters, body resonances, or Clean's legacy chorus. This source-only block
separates the string change from preset post-processing. One warmup is
discarded; three subsequent independent calls are timed and reported as
minimum, median, and maximum nanoseconds. The first sample array is compared
with every repeated render. The CSV includes peak, RMS, DC, initial/final
100-ms RMS, a bounded integer-lag autocorrelation pitch candidate and
confidence, harmonic energy relative to the requested fundamental for
harmonics 2–8, and samples at or above Q4.28 magnitude 1.0.
The pitch and harmonic metrics are local diagnostics; they do not certify
physical tuning or identify a perceptual timbre preference.

To produce local listening material outside the repository:

```sh
CARGO_TARGET_DIR=/tmp/functone-mp10b-target nix develop -c cargo run \
  --release --offline --locked \
  --manifest-path benchmarks/mp10b/gm_guitar_compare/Cargo.toml -- \
  --audition-dir /tmp/mp10b-guitar-audition
```

The harness writes eight PCM24 WAV files: one unadjusted and one separately
level-adjusted melodic phrase for each Program/version pair. Level adjustment
targets RMS 0.045 and caps peak at 0.90. The unadjusted files retain source
level differences; the adjusted files only help compare timbre. Neither set
is included in the repository.

The checked measurement data is
[`gm_guitar_comparison.csv`](gm_guitar_comparison.csv). Interpretation,
representative rows, and model parameters are in the
[GM Instrument Guide](../../docs/GM_INSTRUMENT_GUIDE.md).
