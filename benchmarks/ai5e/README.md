# AI5e Bounded WAV Range Decode measurements

`profile_range.py` reuses the deterministic 48 kHz stereo PCM16 WAV generator
and Linux `wait4` runner from `benchmarks/ai5c/run_scaling.py`. It creates all
WAVs in a temporary directory, measures baseline and AI5e profiling-enabled
Release binaries sequentially, runs one warm-up plus five trials, and retains
each child result and profiling JSON. Nothing is written into a Project or
source WAV. OS page cache is not flushed; each invocation is a new child
process, not a cold-I/O measurement.

Build baseline from the baseline commit in an isolated source archive and
build each binary outside the measured intervals:

```sh
git archive --format=tar 41c7489f972f8a04740a3438f55971addccf0348 -o /tmp/functone-ai5e-baseline.tar
mkdir -p /tmp/functone-ai5e-baseline
tar -xf /tmp/functone-ai5e-baseline.tar -C /tmp/functone-ai5e-baseline
CARGO_TARGET_DIR=/tmp/functone-ai5e-before nix develop -c cargo build --release --manifest-path /tmp/functone-ai5e-baseline/Cargo.toml -p functone-cli --locked
CARGO_TARGET_DIR=/tmp/functone-ai5e-before-profile nix develop -c cargo build --release --manifest-path /tmp/functone-ai5e-baseline/Cargo.toml -p functone-cli --locked --features render-profiling
CARGO_TARGET_DIR=/tmp/functone-ai5e-after nix develop -c cargo build --release -p functone-cli --locked
CARGO_TARGET_DIR=/tmp/functone-ai5e-after-profile nix develop -c cargo build --release -p functone-cli --locked --features render-profiling
nix develop -c python3 benchmarks/ai5c/run_scaling.py --binary /tmp/functone-ai5e-before/release/functone --profiled-binary /tmp/functone-ai5e-before-profile/release/functone --output /tmp/ai5e-before.json --runs 5 --wav-only
nix develop -c python3 benchmarks/ai5c/run_scaling.py --binary /tmp/functone-ai5e-after/release/functone --profiled-binary /tmp/functone-ai5e-after-profile/release/functone --output /tmp/ai5e-after.json --runs 5 --wav-only
nix develop -c python3 benchmarks/ai5e/profile_range.py --before /tmp/functone-ai5e-before-profile/release/functone --after /tmp/functone-ai5e-after-profile/release/functone --output /tmp/ai5e-profile.json --runs 5
```

The retained `before.json` and `after.json` contain the existing AI5c harness'
unprofiled end-to-end timings for 1/3/5/10 minute WAVs. `profile_results.json`
records input read, RIFF inspection, Q4.28 decode, each analysis pass, full
input SHA-256 and report-generation timings for selected cases. `render_regression.json`
contains the AI5a Release harness results for the four reference WAVs and the
five Stem artifacts. Temporary Projects, WAVs, and binary files are not
checked in.
