# Linux x86_64 CLI installation (release candidate)

This document describes the first-party Linux x86_64 musl archive prepared
for Functone 0.1.0. It becomes a user download procedure only if the project
publishes the corresponding GitHub Release. Until then, use the source-based
Nix or Cargo routes below.

## Verify and unpack a published archive

Download `functone-0.1.0-x86_64-unknown-linux-musl.tar.gz` and its matching
`.sha256` file from the same GitHub Release. From the download directory:

```sh
sha256sum -c functone-0.1.0-x86_64-unknown-linux-musl.tar.gz.sha256
tar -xzf functone-0.1.0-x86_64-unknown-linux-musl.tar.gz
cd functone-0.1.0-x86_64-unknown-linux-musl
sha256sum -c SHA256SUMS
./functone --version
```

The archive includes the CLI, `LICENSE`, this build's `BUILD-INFO.txt`, and
an `INSTALL.md`. `BUILD-INFO.txt` identifies the source commit, target,
toolchain, CLI version, and executable SHA-256. The tested archive is a
static PIE for `x86_64-unknown-linux-musl`; it has no glibc runtime dependency.

## First render

Run the executable directly from an empty Song Directory:

```sh
mkdir my-song
cd my-song
/path/to/functone capabilities --json
/path/to/functone examples list --json
/path/to/functone examples show arrangement > arrangement.json
/path/to/functone limits --profile standard --json
/path/to/functone validate arrangement.json --json
/path/to/functone render arrangement.json --stats --json -o arrangement.wav
/path/to/functone info arrangement.wav --stats --json
```

The tested environments are Ubuntu 22.04 x86_64 and NixOS 27.05 x86_64.
This is not a claim for every Linux distribution, CPU, or kernel. The build
uses Rust's default x86_64 target settings and is not tuned to a particular
host CPU.

## Source-based alternatives

Nix users can run the current repository package:

```sh
nix run github:ohac/functone -- --version
nix run github:ohac/functone -- capabilities --json
```

Linux users with the Rust toolchain can install from the source repository:

```sh
cargo install --git https://github.com/ohac/functone functone-cli --locked
functone --version
```

The Nix and Cargo paths build from source; they are separate from the musl
archive. See [AI Quickstart](AI_QUICKSTART.md) for the full authoring workflow.
