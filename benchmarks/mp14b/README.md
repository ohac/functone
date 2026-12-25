# MP14b Ride Plugin measurements

This independent harness compares the Ride Source Plugin with existing GM
Ride Bow (Program 51). It is intentionally outside the root Cargo workspace;
the normal workspace test does not cross-compile the Plugin.

Build the actual `wasm32-unknown-unknown` bundle and regenerate the Project
fixture's identity from its manifest:

```sh
nix develop -c sh plugins/ride-cymbal/build.sh
python3 benchmarks/mp14b/generate_project.py
```

The script uses `/tmp/functone-mp14b-plugin-target` by default. Run the
measurement harness with an external target directory:

```sh
nix develop -c bash -lc \
  'CARGO_TARGET_DIR=/tmp/functone-mp14b-benchmark-target cargo run --release --locked --offline --manifest-path benchmarks/mp14b/Cargo.toml -- /tmp/mp14b-results'
```

`measurements.csv` contains nine rate/velocity cases for both sources, each
rendered for 1.25 seconds, with a repeated Plugin render hash check.
`decay_windows.csv` records 20 ms RMS windows. The first `-20 dB` crossing is
reported relative to the first window; `NaN` means the finite observation did
not cross that level. The remaining CSVs contain the 1/64/512/2048/4096-frame
partition check, maximum mode-count Fuel cases, and parameter/seed effect
checks. `process_summary.txt` records this run's Peak RSS; these timings and
RSS are machine-specific observations, not performance guarantees.
`project_smoke.txt` records the checked full Project WAV identity and the
Project/Node/Stem/Exact Range/playback integration results.

The Host accepts ABI requests up to 4096 frames but divides larger requests
into sequential 2048-frame Guest exports. This keeps each Guest call under the
existing 10,000,000 Fuel budget without relaxing the ABI, memory, or Fuel
limits. Source state must be continuous across these boundaries.

Run the Project integration smoke with the Plugin-enabled native package:

```sh
nix shell .#functone -c python3 benchmarks/mp14b/smoke_project.py --binary ft
```

The script checks inspect/validate/render, repeated WAV identity, Exact Range,
Node Output, Stem, a one-frame Release truncation case, invalid Parameter
rejection, and retained playback output using a mock player. It does not need
an audio device.
