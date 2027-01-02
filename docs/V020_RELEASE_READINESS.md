# v0.2.0 Release Readiness

## Status

This is a preflight, not an approval to tag or publish. The workspace package
version is currently `0.1.0`; the README documents the published `v0.1.0`
Linux x86_64 musl CLI release. No v0.2.0 tag or release was created in this
task.

## Current evidence

- The standard Nix package enables the native Wasmtime Plugin Host; the Tiny
  package disables DSP-host execution while retaining applicable bundle
  management/validation. These are different support profiles and must be
  labeled separately.
- CI runs formatting, strict Clippy, workspace tests, native CLI build,
  canonical WAV/Stem checks, `wasm32-unknown-unknown` checks/builds, and
  `wasm32-wasip1` smoke builds/execution. A separate Linux x86_64 musl job
  packages a CI candidate artifact and tests it on Ubuntu. A CI artifact is
  not automatically a published release.
- ABI v2 Stateful Instrument/Effect/Resonator Host support is a Native
  Wasmtime capability. ABI v1 Bundle management may remain during AA3b, but
  ABI v1 execution was retired in AA3a. The WASI CLI/smoke target does not
  imply a Native Wasmtime Plugin Host or equivalent Plugin execution in WASI.
- Project v1 compatibility is separate from the strict Project v2 stateful
  event/audio-graph subset. ABI v2 has finite Fuel/Memory/resource contracts;
  third-party work may still exhaust those limits. Stereo standalone
  `plugin test`, external Stereo Effect/Resonator validation, external audio
  input, and implicit channel conversion are not supported.
- Manifest v1/v2, `allowed_values`, the exact `stereo_lr` spelling, and the
  ABI v2 block-aware Process default are compatibility facts that release
  notes should state. They do not justify relaxing strict validation.

## Required decisions before publication

1. Set the package version consistently across workspace metadata, CLI
   version output, lockfile/workspace policy, Nix metadata, and release
   archive naming. Define whether v0.2.0 is SemVer-minor for the supported
   compatibility promise.
2. Publish a Changelog/release note with migration and compatibility sections
  covering ABI v2 execution, Manifest v1/v2/v3 management, the remaining
  Project v1/v2/v3 surface (including the retired `plugin_source` rejection),
  Standard/Tiny profiles, and Native versus WASI support. State how the
  completed ABI v1 runtime cutover affects the release's compatibility meaning.
3. Audit README installation/build instructions and runnable examples from a
   clean checkout. Include a synthetic stateful Project example without
   external sound assets.
4. Choose the artifact matrix. The currently automated native archive is
   Linux x86_64 musl. Other architectures/operating systems must be explicitly
   listed as untested unless separately built and exercised.
5. Record release artifact hashes and source commit. Rebuild the same target
   twice in controlled environments if reproducibility is claimed. Decide
   whether Tiny and WASI are artifacts, smoke targets, or both.
6. Run the complete locked regression suite on the release candidate, including
   canonical 4 WAV + 5 Stem outputs, Plugin-enabled and disabled configurations,
   native Host integration, WASM/WASI, and Nix Standard/Tiny checks.
7. Check license notices, included files, archive contents, and that no
   external Plugin/SoundFont assets or user-local artifacts enter an archive.
8. Only after those checks, explicitly decide whether to create a tag and
   publish. This document does not authorize either action.

## Release checklist

| Area | Current state | Release action |
|---|---|---|
| Version | Workspace `0.1.0` | Decide and update consistently for candidate |
| Changelog | No top-level changelog found in preflight | Add release notes |
| Native Standard/Tiny | Nix profiles exist; CI builds native CLI candidate | Re-run candidate checks and distinguish capability sets |
| WASM/WASI | Portable and WASI smoke checks exist | Document that WASI does not host Native Wasmtime Plugins |
| Plugin support | ABI v2 executes; Manifest v1/v2 management remains temporarily; ABI v1 execution is retired | Summarize supported shapes, legacy refusal, and finite-resource limits |
| Examples | Existing examples and synthetic fixtures exist | Verify clean-checkout commands and bundle prerequisites |
| Regression | CI covers canonical artifacts and core builds | Run exact release-candidate matrix and preserve hashes/sizes |
| Artifact | Linux x86_64 musl CI candidate path exists | Decide publication, attach checksum/provenance, test extracted archive |
| Cross-platform claims | CI artifact job is Linux x86_64; flake-supported checks are environment-specific | Do not infer untested target support |

## Decision boundary

CY7c closeout does not itself make v0.2.0 releasable. No Release tag, GitHub
Release, artifact publication, or Binary Cache upload is part of the current
task. Release readiness is a separate follow-up after version/scope and
artifact policy decisions.

## AA1 architecture direction

The later [AA1 audit](AA1_ARCHITECTURE_AUDIT.md) selects ABI v2, Manifest v3,
and the current frame-based Plugin Project v3 as the forward architecture,
with ABI v1 execution retired in AA3a and Manifest v1/v2 plus Project v1/v2
scheduled for later AA3 stages. No package version or release promise changed
in AA3a. Before v0.2.0 publication, re-evaluate the release scope against the
post-AA3a runtime and decide whether to retain or defer the candidate; do not
publish while its compatibility meaning is ambiguous.
