# CY7c.1 — Portable ABI v2 and Stateful Instrument PoC

## Scope

CY7c.1 adds the ABI v2 fixed-record contract under
`functone_plugin_api::v2`, portable safe helpers under
`functone_plugin_sdk::v2`, an independent synthetic WASM Guest at
`plugins/cy7c1-resonator`, and a direct Wasmtime test tool at
`tools/cy7c1-poc`. It does not enable ABI v2 in the production Plugin Host or
Project Renderer. ABI v1, Manifest v1, Project Format v1, plugin management,
and existing render paths are unchanged.

## Binary and SDK contract

All wire records are byte arrays with explicit little-endian fields. The code
does not use `repr(C)` for a wire layout. Record widths remain those in the
[ABI v2 binary contract](PLUGIN_ABI_V2_BINARY_CONTRACT.md): Header 16, Create
64, Process 64, Reset/Destroy 24, Event 48, Buffer Descriptor 24, Asset
Descriptor 32, and Query Request/Result 32 bytes. The API exposes exact-size
decode, enum/flag/reserved validation, checked span arithmetic, Event ordering,
buffer byte-count validation, Q4.28 ties-to-even conversion, and status decode.

`docs/PLUGIN_ABI_V2_GOLDEN_VECTORS.txt` is the committed byte baseline. Unit
tests compare encoders against every listed vector, including both lifecycle
records, all descriptors, query records, and a status value. Changing these
vectors is an intentional wire contract change.

The SDK decodes Create, Process, Reset, Destroy, Query, ordered Event batches,
buffer tables, and Asset descriptors from checked slices. It provides typed
Event values, bounded reservations, Q4.28 planar sample helpers, and output
query encoding. It has no Wasmtime, file, network, or OS dependency. The API
and SDK retain `#![forbid(unsafe_code)]`.

## Lifecycle and event behavior

The synthetic Guest declares Strike as its excitation event. Note On registers
a Note ID only; it does not excite modes. Strike adds to four already-running
modal amplitudes and the renderer includes bounded amplitude-dependent modal
coupling. Note Off removes the Note ID but leaves the ringing state intact.
Choke damps active mode state. The Guest uses a fixed 1 MiB linear-memory arena
and 256 exact-match allocation slots. Its FFI adapter is the only code with
`unsafe` allowances; the state update and numeric routines use safe Rust.

The Reset export clears state, returns the deterministic seed to its Create
value, and sets the next block clock to zero. A Reset Event clears the same
mutable DSP/seed state at its sample offset but leaves the Instrument clock
contiguous. Neither operation restores any Host budget. Events are consumed in
`(sample_offset, sequence)` order; the same offset is handled before its
sample. Boundary Events are supplied at offset zero in the next block.

## Wasmtime PoC

The PoC compiles one Module and instantiates it in independent Wasmtime Stores.
Each Store gets separate Guest Memory, allocator state, resonator state, seed,
frame clock, and handle. The harness rejects imports and modules larger than
32 MiB, applies a 64 MiB Memory cap, one Memory/Instance, a 10,000 element
Table cap, a 10,000,000 Fuel cap per call, a non-replenishing 1,000,000,000
Fuel cap per Instrument, and a 10,000,000,000 Fuel cap for the complete PoC
run. It caps each Process request at 4096 Frames and 1024 Events and the test
run at 1,000,000 calls/events. These PoC cumulative values are deliberately
lower than the CY7b.2 proposed production ceilings. Fuel is an instruction
budget, not a wall-clock deadline.

The test command is:

```sh
nix develop -c cargo build --manifest-path plugins/cy7c1-resonator/Cargo.toml \
  --locked --target wasm32-unknown-unknown --release
nix develop -c cargo run -p functone-cy7c1-poc --features native-harness -- \
  target/cy7c1-resonator/wasm32-unknown-unknown/release/functone_cy7c1_resonator.wasm
```

The Harness exercises single and repeated strikes, same-frame ordered strikes,
tail preservation after Note Off, Choke attenuation, Reset Event, Reset export,
Seed repeatability/isolation, two independent Stores from one compiled Module,
and a persistent-state render that differs from the sample-wise sum of two
isolated strike renders. Partition comparisons cover 1, 64, 512, 2048, and
4096 frames, including a Reset Event and a Strike on a block boundary. Separate
WAT probes exhaust Fuel and trap; afterward the regular Module renders the
same PCM as before the probes.

## Verification record

All commands ran in the Nix development environment unless noted otherwise:

- `nix develop -c cargo test --workspace` — passed, including ABI v2 API/SDK
  golden and validation tests and the default (Plugin runtime disabled) CLI
  suite.
- `nix develop -c cargo test -p functone-plugin-host --features wasmtime` —
  passed (13 tests), preserving the existing ABI v1 Host behavior.
- `nix develop -c cargo fmt --all --check` and
  `nix develop -c cargo fmt --manifest-path plugins/cy7c1-resonator/Cargo.toml
  --check` — passed.
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings` —
  passed. Guest-specific `cargo clippy --manifest-path
  plugins/cy7c1-resonator/Cargo.toml --target wasm32-unknown-unknown --release
  -- -D warnings` — passed.
- `nix develop -c cargo build --release --workspace` — passed.
- `nix develop -c cargo build --locked --manifest-path
  plugins/cy7c1-resonator/Cargo.toml --target wasm32-unknown-unknown --release`
  — passed. Portable API/SDK `cargo check` passed for both
  `wasm32-unknown-unknown` and `wasm32-wasip1`.
- `nix flake check` — passed for the configured `x86_64-linux` checks and
  package/Registry derivations. Nix reported `aarch64-darwin`, `aarch64-linux`,
  and `x86_64-darwin` as incompatible/omitted; these systems are unverified.
- Release Wasmtime PoC command above — passed. Final Guest module is 15,336
  bytes; compilation took 19.12 ms. On the 4,096-frame scenario the measured
  maximum call consumed 2,588,565 Fuel and the PoC run consumed 115,085,351
  Fuel in total. The output PCM SHA-256 was
  `3a72b29535b7bdf788c83aabc528c758928f832c46adf806e364ff5444e6ce53` and
  matched all five block partitions.
- `python3 benchmarks/ai6b4a/run_canonical_regression.py --binary
  target/release/functone --output /tmp/cy7c1-ai5f.json` — passed: all four
  canonical WAVs and five Stem WAVs matched SHA-256 and byte size. Stem
  manifest WAV references matched. The manifest JSON itself was informational
  and differed as expected for generated metadata.
- `git diff --check` — passed.

The Guest WASM is a generated test artifact and is not committed. No external
Samples or Cymbalium/SF2 assets are used. CY7c.2 remains responsible for
production Manifest v2 parsing, authorization, Host lifecycle/resource
accounting, Project Format v2 integration, Exact Range, Node/Stem handling,
and render publication guarantees.
