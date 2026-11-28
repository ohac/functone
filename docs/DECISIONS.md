# Decisions and design direction

## Confirmed
- Rust implementation; MIT license intended.
- Offline-only rendering, no realtime processing requirements. Recording uses a separate tool.
- Project-wide fixed sample rate (e.g. 48 kHz); core positions use integer sample frames. Seconds and musical time are outside core. Explicit resampling modules.
- Internal samples: i32; planar (channel-separated) layout.
- Reproducibility levels named Exact, Pure, Impure. External VST3 processing is Impure.
- Git for project state; Git LFS for large source audio and frozen assets.
- The project name is **functone**. The user confirmed the name after checking
  GitHub and crates.io for existing projects with the same name.

## M0 bootstrap decisions
- Workspace and package version start at `0.1.0`; Rust 1.85.1 is pinned because
  it is the first stable release supporting edition 2024. Workspace crates use
  edition 2024 and declare Rust 1.85 as their minimum. No third-party Cargo
  dependencies are needed for the skeleton.
- `rust-toolchain.toml`, Nix dev shell, and CI all target Rust 1.85.1; the
  Nix shell obtains that toolchain through rust-overlay and includes rustfmt,
  Clippy, `wasm32-unknown-unknown`, Git and Git LFS.
- Portable crate smoke tests verify that each crate is built with its expected
  Cargo package name and workspace version. They add no public API or audio
  behavior. The CLI prints its Cargo package version.
- The MIT license uses conspicuous `[YEAR]` and `[COPYRIGHT HOLDER]`
  placeholders; replace them before release.
- Nixpkgs tracks `nixpkgs-unstable` to match the NixOS host; its revision and
  the rust-overlay revision are recorded in the generated `flake.lock`.
- M0 WASM checks compile and link the portable crates for
  `wasm32-unknown-unknown`; they do not execute the artifact in a browser or
  another WASM runtime.

## Design direction
- Arbitrary channel counts in core; initially stereo-focused UI.
- Native runtime and portable WASM subset; CLI/CUI, WebUI, API, MCP share a model.
- Render automatically after changes; playback consumes rendered audio. Cache unchanged results. Recording stays separate.
- Core does not understand notes, tuning, microtones, MIDI, beats, tempo, meter or grid. Sequencers convert musical descriptions into module inputs; independent or shared tempo maps are possible.
- Support noncausal operations, lookahead, reverse sound and whole-input processing; no fixed realtime block size required.
- Built-in sine/additive synthesis, FM, sampler, EQ, compressor, mix, gain, reverse. Larger instruments and VST3 through external harnesses.
- Treat bus/send/return as ordinary routing, branching and mixing rather than special core entities.

## Proposed, not yet final
- Tagline “Beyond real time.” and descriptor “An offline audio rendering
  engine.” remain proposed; the project name functone is confirmed.
- DAG-only graph initially; feedback internal to a module.
- Signed frame positions and unsigned frame counts; exact ranges and negative-frame handling pending.
- Mix matrix for arbitrary channel mapping; explicit channel conversion.
- Freeze Impure results into immutable audio assets; no automatic rerun of frozen nodes.
- Initial crate layout and milestone criteria in accompanying documents.
