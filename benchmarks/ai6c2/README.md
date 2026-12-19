# AI6c.2 Distribution Artifact and CI

This directory contains the public canonical-output and extracted release
artifact checks used by `.github/workflows/ci.yml`. All render inputs are
checked-in public Examples. Generated WAVs and reports stay in temporary CI
directories.

## Reproduce the native CI canonical regression

From the repository root, using Rust 1.85.1 and the locked workspace:

```sh
cargo build --release --locked -p functone-cli --bin functone
python3 benchmarks/ai6b4a/run_canonical_regression.py \
  --binary target/release/functone \
  --output /tmp/functone-canonical.json
```

The check covers four canonical WAV outputs and the five Frequency of Blue
Stem WAVs. It checks the exact expected artifact set, each artifact's expected
SHA-256 and byte size, and each Stem Manifest declaration against its WAV.
Failures print the artifact name plus expected and observed values.

## Reproduce the extracted binary smoke

```sh
python3 benchmarks/ai6c2/verify_release_binary.py \
  --binary /path/to/extracted/functone \
  --output /tmp/functone-release-smoke
```

The workflow builds `x86_64-unknown-linux-musl` with Rust 1.85.1,
`--release --locked`, verifies it is statically linked, packages the CLI,
the repository MIT `LICENSE`, `INSTALL.md`, and build identity, then extracts
and tests that archive before upload. The artifact is a CI candidate only;
this milestone does not create a Git tag or GitHub Release.

The archive's `BUILD-INFO.txt` records source commit, CLI version, target,
toolchain, and executable SHA-256. The workflow uploads a separate SHA-256
sidecar for the archive. The repository's current `LICENSE` retains
placeholder copyright fields; the archive includes that file unchanged, and
AI6c.3 must resolve licensing metadata before public release.
