# MP14a Existing Cymbal Baseline

This standalone benchmark directly calls the public GM percussion source API;
it does not alter Production DSP, GM presets, Project Format, or Plugin ABI.
The fixed dataset covers GM note 42 (Closed Hi-Hat), 46 (Open Hi-Hat), 51
(Ride Cymbal 1 / bow), 53 (Ride Bell), and 49 (Crash Cymbal 1).

## Reproduction

On the pinned Nix development toolchain:

```sh
nix develop -c cargo fmt --manifest-path benchmarks/mp14a/Cargo.toml -- --check
nix develop -c cargo clippy --manifest-path benchmarks/mp14a/Cargo.toml --all-targets -- -D warnings
nix develop -c bash -c 'CARGO_TARGET_DIR=/tmp/functone-mp14a-target cargo run --release --offline --locked --manifest-path benchmarks/mp14a/Cargo.toml -- /tmp/mp14a-run-a'
nix develop -c bash -c 'CARGO_TARGET_DIR=/tmp/functone-mp14a-target cargo run --release --offline --locked --manifest-path benchmarks/mp14a/Cargo.toml -- /tmp/mp14a-run-b'
python3 benchmarks/mp14a/verify_results.py /tmp/mp14a-run-a /tmp/mp14a-run-b
```

For process CPU and wall time, wrap the already-built executable in Bash's
`time` builtin. `process_summary.txt` records the harness wall time and Linux
`VmHWM` peak resident set size when `/proc` is available. `render_times.csv`
records each first render's wall time; repeated renders are used to verify
sample identity. These timings are environment-sensitive and are not hashed
into the deterministic result set.

## Conditions and interpretation

The core grid uses 44.1, 48, and 96 kHz; velocities 0.20, 0.55, and 0.90; and
1.25 seconds of output per case. A second set uses 48 kHz, velocity 0.55, and
4 seconds to expose the slower ride/crash decay. Every case is rendered twice
with the existing preset's fixed internal seed; output is mono planar Q4.28.
The API accepts velocity, frame count, and Sample Rate, but not a caller seed,
so seeds differ by preset and are held fixed by the implementation.

`measurements.csv` includes peak, RMS, DC offset, crest factor, internal
Q4.28 endpoint count, samples at or above nominal PCM full scale, first-100-ms
peak location, first 90%-of-attack-peak crossing, and the first 20-ms RMS
window at or below -20 dB relative to the first window. A blank-equivalent
`NaN` for the last field means that crossing did not occur in that finite
buffer; it is not an infinite physical decay time. `decay_windows.csv` has
20-ms RMS windows. `spectral_windows.csv` reports Hann-windowed 4096-frame
centroid and normalized band energy (0–1, 1–4, 4–8, and 8 kHz–Nyquist) at
available positions from the strike through the tail. Spectral centroid and
window RMS depend on the selected finite window and are diagnostic summaries,
not perceptual quality scores.

The baseline is controlled but not acoustically matched across notes: each
preset uses its own fixed modal/noise seeds, frequencies, amplitudes, and
excitation construction. There is no Note envelope, effects, choke logic, or
normalization. Velocity is the only shared level control. This separates
repeatability and current DSP behavior from any listening judgment.

The CSVs checked into `results/` were generated on NixOS x86_64 with Rust
1.85.1. Raw process timing and RSS are documented in
[`../../docs/MP14A_COMPLETION.md`](../../docs/MP14A_COMPLETION.md); generated
comparison WAVs are optional and are not checked in.
