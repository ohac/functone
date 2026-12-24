# MP13c Completion — Plugin SDK, Parameters & Integration Review

## Scope and status

MP13c completes the initial opt-in WASM Source Plugin authoring path. ABI v1
request sizes and the 24-byte little-endian Parameter descriptor are unchanged.
The Plugin Host remains separate from portable Core, DSP, Project, and
AudioGraph crates. MP13a, MP13b, MP13c, and MP13 are Complete; MP14 is Not
started. AI5d, M5.1, and H.3 retain their pre-existing deferred/incomplete
status.

## SDK and ABI Parameters

The new portable `functone-plugin-sdk` crate depends only on
`functone-plugin-api`. It has no Wasmtime or OS I/O dependency and forbids
unsafe. It provides checked Create/Process/Destroy request decoding, Parameter
decoding from a byte slice or a safe `GuestMemory` reader, owned and borrowed
representations for `f64`, `i64`, `bool`, and UTF-8 strings, bounded Q4.28
writes, a ties-to-even saturated Q4.28 helper, and a Source lifecycle trait.
It does not supply the Guest allocator or an ABI export macro. Other languages
can implement the published byte-level ABI directly.

Manifest v1 remains version 1 and accepts backward-compatible optional
`minimum`, `maximum`, `max_length`, and `default` fields. Numeric limits are
inclusive; strings are limited to 4096 UTF-8 bytes and a table to 64 entries.
Required values without defaults must be present. Host validation rejects
unknown/duplicate IDs, wrong types, out-of-range or non-finite values, invalid
defaults, malformed spans, invalid alignment, and unsupported schema fields.
Project values are static literal bindings only. The Host resolves defaults,
then sends the same resolved values at Create and every Process call; table
and referenced data stay Host-owned only for the duration of that call. No
Parameter Automation is available.

Seed and Parameters are Node configuration rather than Bundle identity.
Bundle identity is Plugin ID, Plugin Version, ABI, and module digest. One
explicitly authorized bundle may therefore be used by distinct Voice Graphs
with separate Seed and static Parameter values. One Plugin ID still resolves
to one version and digest per CLI invocation; there is no dynamic registry.

## Independent example and Project integration

`plugins/parameter-sine` is a standalone Rust `wasm32-unknown-unknown` Source
Plugin. It uses the SDK and declares four adjustable values: `partial_count`
(i64), `brightness` (f64), `include_second` (bool), and `style` (string). It
renders deterministic mono Q4.28 harmonic sine output from the ABI Voice
Context. The example currently uses Rust `std` for its Guest allocator and
floating-point operations, but its built module imports no host functions.
Its memory is bounded by the Host sandbox. The build script writes build
outputs under `/tmp` by default and refreshes `bundle/plugin.json` with the
WASM SHA-256. Normal workspace tests do not cross-compile this Plugin.

Example commands:

```sh
nix develop -c sh plugins/parameter-sine/build.sh
functone plugin inspect plugins/parameter-sine/bundle --json
functone project validate examples/early_cli/parameterized_plugin_source_project.json \
  --plugin-bundle org.functone.parameter-sine=plugins/parameter-sine/bundle
functone project render examples/early_cli/parameterized_plugin_source_project.json \
  --plugin-bundle org.functone.parameter-sine=plugins/parameter-sine/bundle \
  -o parameter-sine.wav
```

`plugin inspect --json` reports Bundle identity, digest, declared ports,
Manifest capabilities and Parameter schemas separately from verified Host
capabilities (`source_execution`, `static_parameters`, and unsupported
automation/effects/assets/imports/WASI). Manifest capability and
reproducibility claims are not treated as Host guarantees. Project validation
checks Bundle/schema/configuration and Resource Preflight without executing
Plugin DSP.

The automated integration fixture verifies multi-note Render, repeatable WAV
bytes, changed Parameter output, a second Voice Graph using the same Bundle
with different seed/parameters, Node Output, Stem, Exact Range sample equality,
and validation rejection for an out-of-range Parameter. The Host integration
test executes the actual bundled WASM with all four Parameter types and
compares one 4096-frame Process call with two contiguous calls. Existing
MP13a/b tests continue to cover no-feature rejection, missing authorization,
identity mismatch, persistent Cache exclusion, traps/Fuel and subsequent
independent Host invocation.

The Native CLI classifies every external Source Plugin as Impure and skips
Persistent Sequence Renderer Cache reads/writes. Explicit `--plugin-bundle
ID=PATH` authorization is still required for Validate, Render, Node Output,
Stem and Exact Range. Parameter automation, Plugin Effects, external assets,
MIDI event streams, random-access rendering, real-time scheduling, Preview
Range persistence, and GUI remain unsupported. No Project JSON version change,
WASI service, file permission, native plugin ABI, or external dependency was
added.

## Verification

Verified on NixOS `x86_64-linux`:

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test -p functone-cli --features plugin-wasmtime`
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`
- `nix develop -c cargo clippy -p functone-cli --features plugin-wasmtime --all-targets -- -D warnings`
- Native workspace Release and Plugin-enabled CLI Release builds.
- Workspace check and Release builds for `wasm32-unknown-unknown` and
  `wasm32-wasip1`; existing Wasmtime WASI smoke.
- Wasmtime-enabled plugin Host and CLI integration tests with the actual
  `parameter-sine` Bundle.
- `nix flake check`, `nix build .#functone --no-link`, and
  `nix build .#functone-full --no-link` — passed for x86_64-linux.
- `nix shell .#functone-full -c functone plugin inspect ... --json`,
  Project Validate, and Project Render — passed. The parameterized example
  WAV SHA-256 was
  `71ca953197fa0bce4fe4f5d794cac68e9fba58222d8d1bb5ba973aff9524accf`.
  `nix shell .#functone -c functone plugin inspect ... --json` failed with
  the expected `plugin support is disabled` diagnostic.
- `benchmarks/ai6b4a/run_canonical_regression.py` — all 9 canonical WAVs
  matched SHA-256 and byte size. W08's generated manifest JSON digest differs
  from its historical informational digest, while all five declared WAV
  digests and sizes matched.
- The complete workspace and Feature-enabled CLI suites passed relevant
  MP8–MP12 Project regressions, including Plugin Cache exclusion and the MP12
  tests. Strict Clippy passed in both default and Wasmtime-enabled builds.

The full feature-enabled CLI test command includes the `mp13b_plugin_source`
integration tests. The Plugin build script is separately invoked in the
NixOS environment; it is not a hidden workspace test prerequisite. The
Wasmtime-enabled package is verified only on x86_64-linux; other flake systems
remain unverified.
