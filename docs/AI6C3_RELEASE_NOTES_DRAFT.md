# Functone 0.1.0 — Release Notes (draft; not published)

**Proposed tag:** `v0.1.0`
**Proposed source commit:** `b815412ecf74ab50c6510b73938451e4b3eefc7f`
**Proposed Linux asset:** `functone-0.1.0-x86_64-unknown-linux-musl.tar.gz`
**SHA-256 sidecar:** `functone-0.1.0-x86_64-unknown-linux-musl.tar.gz.sha256`

This would be the first published x86_64 Linux CLI archive. The archive is a
statically linked musl Release build and contains the `functone` executable,
the MIT License, installation instructions, and build identity/checksum.
Candidate archive SHA-256: `3a06f04e72e282672868367d2edf853a21804292bc014b1d10aa4e2639f49bb6`.
Its CI artifact ZIP SHA-256 is
`d67b913bbe5e046276be5abd57b7cc1bf6b8cdcdf8ef320a5ad46ec3c09a936e`.

## Tested workflow

The exact candidate artifact from CI Run 234 has been exercised on Ubuntu
22.04 x86_64 and NixOS 27.05
x86_64. The public `arrangement` Example was discovered, validated, rendered,
and inspected from an empty Song Directory. CI also checked four canonical
WAVs and five Frequency of Blue Stem WAVs against their published expected
hashes and sizes, and checked each Manifest Stem hash/size against its WAV.

These tests do not establish compatibility with every Linux distribution,
kernel, CPU, or a cross-platform bit-identity guarantee. The build uses the
Rust x86_64 target defaults and no host-specific CPU tuning.

## Verify the download

Download the archive and adjacent `.sha256` file from the Release assets, then
run:

```sh
sha256sum -c functone-0.1.0-x86_64-unknown-linux-musl.tar.gz.sha256
tar -xzf functone-0.1.0-x86_64-unknown-linux-musl.tar.gz
cd functone-0.1.0-x86_64-unknown-linux-musl
sha256sum -c SHA256SUMS
./functone --version
```

For source installation, see the Nix and Cargo instructions in the repository
[README](../README.md). For the first project and rendering workflow, see
[AI Quickstart](AI_QUICKSTART.md).

## Before publication

Replace the proposed source commit with the approved release commit. Attach
the exact tar archive and checksum generated and tested by that commit's CI.
Confirm that the `LICENSE` in the archive has the approved copyright notice.
This draft is not a publication or a claim that a GitHub Release exists.
