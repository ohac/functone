# AI6c.1 — Public Install Path Verification

Status: **Complete** for the public-source install and first-render paths on
the available NixOS x86_64 host. AI6c remains in progress; AI6c.2 and later
stages have not started. This work did not publish a release binary, create a
tag, or change CI.

## Starting state and environment

- Baseline, starting `HEAD`, and local `origin/main`:
  `23fc53c2675af0931258616d1b1c5fa1ca492a35`, branch `main`.
- Tracked worktree was clean. The existing four submission ZIPs and
  `benchmarks/ai5c/__pycache__/` were preserved and excluded.
- Existing `origin` fetch and push URLs were both
  `git@github.com:ohac/functone.git`.
- Host: NixOS 27.05, Linux 6.18.67, x86_64; Nix 2.35.6.
- The host's ordinary PATH had no `rustc`; the repository Nix development
  environment supplied rustc 1.85.1 and Cargo 1.85.1. No non-Nix Linux host
  was available, so Cargo installation was exercised on NixOS.
- No `functone` from the pre-existing PATH or local source checkout was used
  as a substitute. The Nix package and Cargo installation were invoked by
  their absolute temporary output paths.

The public source was pinned to the requested Commit for both paths:

```sh
REV=23fc53c2675af0931258616d1b1c5fa1ca492a35
nix run "github:ohac/functone/$REV" -- --version
nix build "github:ohac/functone/$REV#functone" --out-link "$WORK/nix-functone"

CARGO_HOME="$WORK/cargo-home" cargo install \
  --git https://github.com/ohac/functone --rev "$REV" \
  functone-cli --locked --root "$WORK/cargo-install"
```

For Cargo, the command ran inside `nix develop` to provide the pinned
toolchain; Cargo itself fetched the project from the public HTTPS Git URL.
The Cargo home was newly created and empty. Cargo fetched the source and
locked registry dependencies rather than using an existing Cargo checkout or
registry cache. Nix fetched/unpacked the GitHub Flake source into its Git
cache and built the package; locked Nix inputs/build dependencies available
in the store were reused.

Flake metadata resolves exactly to
`23fc53c2675af0931258616d1b1c5fa1ca492a35`; it pins nixpkgs
`619c39f6eac5d1ed6b8f073a9414baf7034b2356` and rust-overlay
`8771c4aba509d6efb8bf376fd8cb657cce52b013`. Cargo's Git checkout also
reported the exact requested Commit. Both paths reported `functone 0.1.0`.
Detailed machine-readable results and the reproduction sequence are in
[`benchmarks/ai6c1/`](../benchmarks/ai6c1/README.md).

## First-use workflow

Each installed executable was tested from an otherwise empty Song Directory.
Both paths ran:

1. `capabilities --json` and `examples list --json`.
2. `examples show arrangement` to retrieve the same embedded public Example.
3. `limits --profile standard|large|native_authoring --json`.
4. `validate`, Full `render --stats`, `info --stats`, and `analyze`.

The Project was 6,663 bytes and had the same SHA-256 from both paths:
`32016ba267a3029c901252ce9f1e025aa6b4fcf1db090490dd8f435473cd4d2c`.
It is self-contained and was listed as one of the eight public embedded
Examples. Both validations succeeded and returned equal reports. The default
Profile was `standard`; `capabilities` advertised `standard`, `large`, and
`native_authoring`. All 31 limits reported by each of the three explicit
Profile calls matched between the binaries. Their primary work limits were:

| Profile | Expanded Notes | Output Frames | Renderer Frames | Voice Graph Node Frames | Intermediate Channel Frames |
|---|---:|---:|---:|---:|---:|
| standard | 1,024 | 8,000,000 | 16,000,000 | 16,000,000 | 16,000,000 |
| large | 8,192 | 32,000,000 | 128,000,000 | 128,000,000 | 128,000,000 |
| native_authoring | 8,192 | 32,000,000 | 128,000,000 | 128,000,000 | 512,000,000 |

Both Full Renders produced 48 kHz stereo PCM24, 192,000 frames (4 seconds),
1,152,044 bytes, with identical WAV SHA-256:
`705f4865c1858cba9d0d70d250755508cd9e493f781237b6057ad13598f61261`.
Info output was equal. Analysis values were equal after excluding the
temporary input-file path. The Render JSON differed only in temporary paths
and elapsed time (36.387 ms vs 35.511 ms, one run per path); these timings
are not a performance comparison.

The executable hashes did **not** match:

| Install path | Executable SHA-256 | File size |
|---|---|---:|
| GitHub Flake Nix package | `d0408ee029f3a28648df852f637995bfcfb669af8ffb426e8187eb5a89f9df26` | 6,181,312 bytes |
| Cargo Git install | `4f3cbe55308426b24698dfa9a8351bff2f037ca14b337acb5e044ca8bebfc037` | 6,314,928 bytes |

Both are x86_64 ELF builds using rustc 1.85.1 and the same GCC comment
version. The Nix flake uses `buildRustPackage` Release; Cargo uses
`cargo install` Release with `--locked`. Inspection found temporary Cargo
checkout/registry paths embedded in the Cargo artifact's diagnostic/source
strings, while the Nix artifact was produced from a different Nix build path.
That packaging/build-path difference explains at least some binary bytes;
the full binary difference was not normalized or proven reproducible across
machines. Therefore binary identity is not claimed. The same source revision,
Project, options, matching limit reports and byte-identical WAV establish
separate source/workflow and output evidence for this host.

## README issue and correction

The README and Quickstart showed `cargo install ... --package functone-cli`.
That exact form failed with Cargo 1.85.1: `--package` is not accepted by
`cargo install`; its package name is positional. The public-source correction
was tested successfully:

```sh
cargo install --git https://github.com/ohac/functone functone-cli --locked
```

Both [README](../README.md) and [AI Quickstart](AI_QUICKSTART.md) now use the
working syntax. A baseline-pinned command pair is kept in the AI6c.1
reproduction record, so normal user instructions can continue tracking the
current repository revision.

## AI6c.2 recommendations

- **Linux x86_64 artifact:** evaluate a release binary as an optional
  convenience after confirming demand. This trial confirms source-based Nix
  and Cargo paths, not that every user needs a binary. There is no published
  GitHub Release binary in this milestone.
- **Compatibility matrix:** test the actual release artifact on NixOS and a
  non-Nix x86_64 Linux distribution (for example, a supported Ubuntu LTS
  runner). Record libc/runtime requirements, CPU baseline, CLI version and
  checksum. Do not infer compatibility from building on NixOS alone.
- **Public audio regression:** add a small CI check using the existing
  `benchmarks/ai5f/canonical_hashes.json` Projects and expected outputs:
  four WAVs plus five Stem WAVs, including Manifest/file hash checks. Run it
  on pull requests after Native Release build and before merge, then run the
  same check against the exact artifact on release candidates/tags. Store
  generated WAVs in temporary CI storage, not Git. This is a proposal only;
  no workflow was added here. The inspected `.github/workflows/ci.yml` runs
  Rust tests/builds and WASI smoke on `ubuntu-latest`, but does not run these
  canonical WAV/Stem hash checks.
- **Follow-up:** compare the two install build recipes and decide whether
  reproducible executable hashes are a release requirement, independently
  of renderer output determinism.

## Verification and state

Executed: remote Flake `nix run -- --version`, Nix package build from the
public revision, fresh-Cargo-home install from the public Git revision, and
full discovery/Example/limits/Validate/Render/Info/Analyze flows through each
result. The same Example Project and WAV hashes matched.

No CI run was performed. Existing broad Native/Workspace, WASI, WASM, Nix,
and canonical WAV/Stem results are reusable from
[`AI6B4C_COMPLETION.md`](AI6B4C_COMPLETION.md) because this milestone changes
only installation instructions and records, not Production/build inputs or
fixtures. They were not rerun here. Non-Nix Linux was unavailable.

- AI6b: Complete.
- AI6c.1: Complete; AI6c.2 and later: Not started; AI6c: In progress.
- AI6 overall: In progress. AI6e independent acceptance remains separate.
- AI5d Persistent Render Cache remains Deferred.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open; H.3g/H.3/M5.1:
  Incomplete / Deferred.
