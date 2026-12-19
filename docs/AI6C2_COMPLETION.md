# AI6c.2 — Distribution Artifact and CI

Status: **In progress pending the pushed workflow run and exact-archive host
checks.** This stage adds public canonical WAV/Stem regression to CI and
evaluates a CI-only Linux x86_64 artifact. It does not create a tag or GitHub
Release.

## Baseline and scope

- Requested baseline: `5184796232045be29da728795ebef4ee09aefea5`.
- Intended runner/toolchain: Ubuntu 22.04 x86_64, Rust 1.85.1, Cargo lockfile,
  Release, `--locked`.
- Production Rust, numerical behavior, Resource limits, Render Key and Cache
  contracts are unchanged.
- The original Native/WASI/WASM checks remain in `.github/workflows/ci.yml`.

## Public audio regression

The regular CI job builds the Native Release CLI using locked dependencies and
runs [`run_canonical_regression.py`](../benchmarks/ai6b4a/run_canonical_regression.py)
against the public canonical data in
[`canonical_hashes.json`](../benchmarks/ai5f/canonical_hashes.json). It checks
four canonical WAVs and exactly five expected Frequency of Blue Stem WAVs,
including byte size and SHA-256. For every Stem, the Manifest's declared file,
hash, and byte count must match the generated WAV and canonical expected
values. The Manifest file's own hash is logged for traceability; its canonical
hash is informational because Manifest metadata can differ while the audio
and declared artifact integrity remain valid. Any failing audio/Stem entry
prints its expected and observed name, hash, and size.

All generated outputs remain in temporary directories. No private trial
material is used.

## Linux x86_64 CI candidate

The added `linux-x86_64-artifact` job first builds the CLI for
`x86_64-unknown-linux-musl` with Rust 1.85.1 and `cargo build --release
--locked`. It verifies the ELF has no interpreter or dynamic `NEEDED`
libraries, packages the executable with the repository `LICENSE`, a short
installation note, build metadata, and a binary checksum, then extracts and
tests the archive on Ubuntu before uploading it as a 14-day Actions artifact.
The extracted archive runs version, capabilities, Examples discovery,
Profile limits, validation, rendering, WAV info, analysis, and canonical
audio/Stem checks.

The archive is a CI artifact, not a supported public release. The repository
LICENSE currently contains placeholder copyright fields; the artifact copies
it unchanged. AI6c.3 must resolve the release legal metadata before any public
release. The requested NixOS check of the exact uploaded archive and the
workflow result are recorded below after CI completes.

## Workflow run and compatibility evidence

Pending commit/push and CI. Record the workflow URL, run result, musl/static
inspection, archive SHA-256, binary SHA-256, exact source commit, and whether
the extracted artifact passed on NixOS and non-Nix Linux. Compatibility
claims are limited to the OS/architecture/runtime combinations actually
tested. No minimum RAM claim is inferred from one runner.

## AI6c.3 handoff

Before publishing any distribution channel, decide the license holder/year,
versioning and support window, artifact retention versus Releases, checksum
publication, and compatibility matrix. Keep canonical audio/Stem checks in
pull-request CI and repeat them against any release candidate artifact before
publication. Tag creation and Release publication remain outside AI6c.2.
