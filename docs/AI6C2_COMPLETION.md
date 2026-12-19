# AI6c.2 — Distribution Artifact and CI

Status: **Complete** for the tested Linux x86_64 musl CI candidate and
public canonical regression. This stage does not create a tag or GitHub
Release; AI6c remains in progress.

## Baseline and scope

- Requested baseline: `5184796232045be29da728795ebef4ee09aefea5`.
- Final source commit: `196d4c5652117e4789487bc24658295bb00674ca`.
- CI: [run 232](https://github.com/ohac/functone/actions/runs/50421063757),
  conclusion **success**. Both `rust` and `linux-x86_64-artifact` jobs passed.
- Build: Ubuntu 22.04 x86_64, Rust/Cargo 1.85.1, Cargo.lock, Release,
  `--locked`, target `x86_64-unknown-linux-musl`. No host-specific CPU tuning
  flag was set; the build uses Rust's target defaults for x86_64.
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
`standard`/`large`/`native_authoring` Profile limits, validation, rendering,
WAV info, analysis, and canonical audio/Stem checks. Static ELF inspection
reported a `static-pie` executable with no interpreter or dynamic `NEEDED`
libraries.

The final Actions artifact is
[`functone-linux-x86_64-musl`](https://github.com/ohac/functone/actions/runs/50421063757/artifacts/17281656562),
artifact ID `17281656562`, retained until 2027-01-02. The outer Actions ZIP
SHA-256 is
`14c5500e9aca4733902a13d8d6f82e6a4eebbc441a3739c8dc7f6f388ccb125a`.
It contains `functone-0.1.0-x86_64-unknown-linux-musl.tar.gz` and a portable
relative-path `.sha256` sidecar. The tar archive SHA-256 is
`b18eb8f8674cc4d422993d2d92399d3d54b621388efca8650ffe3ded26ff7c7d` and the
executable SHA-256 is
`42e00d2882cb4af708eb67be1a71a9c878f7769d9dfdefd2021b2c2be40b6bc0`.
`BUILD-INFO.txt` records `functone 0.1.0`, target, exact source commit, Rust
and Cargo versions, and executable SHA-256. The archive includes the existing
MIT `LICENSE` unchanged; its copyright fields are placeholders, so it is not
ready for public Release publication until AI6c.3 resolves that metadata.

The exact same outer artifact ZIP was checksum-verified, extracted, and run
on:

| Environment | Result |
|---|---|
| Ubuntu 22.04 x86_64 GitHub Actions runner | extracted artifact Smoke + four WAV and five Stem canonical checks passed |
| NixOS 27.05, Linux 6.18.67, x86_64 | same extracted artifact passed archive/binary checksum, version, Discovery, three Profile limits, Validate, Render, Info, Analyze, and all canonical WAV/Stem checks |

Both environments ran the binary with no dynamic library dependencies. The
tested compatibility scope is those two x86_64 Linux environments; it does
not establish support for every Linux distribution, CPU, or kernel. The
Rust target was not built with `target-cpu=native`; no minimum RAM claim is
made. The Ubuntu runner's physical CPU model was not recorded.

## Workflow run and compatibility evidence

CI run 231 (`d9fbfde`) also passed its same-host artifact smoke and canonical
checks, but its archive checksum sidecar embedded the runner's absolute path.
Downloading it exposed that portability defect. Commit `196d4c5` changed the
sidecar to a relative archive filename; run 232 passed checksum verification
both in CI and after downloading the exact artifact to NixOS. The first
artifact is superseded and is not the compatibility evidence above.

The NixOS extracted-binary smoke and canonical regression were run locally
against the final artifact. The Native/WASI/WASM Release, workspace tests,
Clippy, and Native canonical job were confirmed in run 232. No additional
local full-workspace build was needed. No GitHub Release or tag was created.

## AI6c.3 handoff

AI6c.3 must decide the copyright holder/year, versioning and support window,
artifact retention versus Releases, checksum publication, and a broader
compatibility matrix. Keep canonical audio/Stem checks in pull-request CI and
repeat them against any release candidate artifact before publication. Tag
creation and Release publication remain outside AI6c.2.
