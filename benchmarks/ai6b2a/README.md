# AI6b.2a investigation harnesses

These are investigation tools for the historical AI6b.2a baseline and the
AI6b.2b follow-up. They do not change the Project Format or CLI interface.
`cli_case_results.json` remains the captured pre-AI6b.2b baseline; do not
overwrite it with a post-change run.

## CLI extent cases

```sh
cargo build --release --locked -p functone-cli
python3 benchmarks/ai6b2a/cli_case_matrix.py \
  --binary target/release/functone \
  --output-dir /tmp/functone-ai6b2a-cli
```

The script accepts `--expected-mode observe|pre-b2b|post-b2b`. Use
`post-b2b` to assert that B2/B3 are accepted and their planned Voice Graph
node-frame totals are 74,248 and 110,408. Choose a new empty output directory.
The original `cli_case_results.json` is the pre-change evidence; post-change
hashes and resource measurements are summarized in
[`AI6B2B_COMPLETION.md`](../../docs/AI6B2B_COMPLETION.md).

The output directory must be new or empty. The script copies the public GM
Instrument, GM Percussion, and Sine examples, then runs `validate --profile
large --json` and renders valid cases. It records validation diagnostics,
selected resource-plan fields, WAV headers and hashes. B2/B3 document the
current percussion limitation; X1–X5 probe malformed or out-of-range envelope
settings, overflow and an unrelated literal source extent. These observations
must not be turned into permanent tests that freeze percussion rejection.

## GM Source extent survey

The standalone Rust harness depends only on workspace crates and the standard
library:

```sh
nix develop -c cargo run \
  --manifest-path benchmarks/ai6b2a/gm_source_extent/Cargo.toml \
  --release --locked --offline \
  > /tmp/functone-ai6b2a-prefix-results.csv
```

The checked-in `gm_source_extent/prefix_results.csv` is the captured result
from the baseline Release toolchain. It covers all 47 GM percussion IDs and six
representative GM Instrument presets, Gate extents of 480, 2,400, 9,600 and
48,000 frames, and Release extensions of 280 and 4,800 frames at 48 kHz and
velocity 0.8. It compares the short result with the prefix of the extended
render and repeats each same-argument render to check determinism. It is a
generation-behavior survey, not a musical-quality benchmark.

## Scope and interpretation

The Release changes the requested source `frames` value. Several source
implementations depend on that value, so a changed prefix is not, by itself, a
correctness failure. Do not infer that a longer render preserves its shorter
prefix unless the particular source has been checked under the same conditions.
The CLI results represent a single baseline binary and are not a cross-platform
reproducibility claim.
