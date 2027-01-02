# AA3a — ABI v1 Runtime Retirement

Status: **Complete**. AA3 overall remains **In progress**; AA3b–AA3e have not
started.

## Cutover

This revision retires ABI v1 Plugin execution. The preserved compatibility
environment is AA2c revision
`eeef7e39dfb8a1c876282e4d43bde3eeba9b532d`. Recreate old behavior from that
Git revision; this task does not create a Release or Tag.

The Host executes ABI v2 only. `plugin_source` is rejected by strict Project
reading with an explicit retired-runtime diagnostic. It is not rewritten to a
v2 Node, omitted, replaced by silence, or rendered through a legacy fallback.
Failure occurs before Guest DSP and output publication, so an existing output
is retained.

## Removed and retained implementation

| Area | AA3a result |
|---|---|
| Portable Plugin API | Removed ABI v1 Source request/response records, codecs, Voice Context helpers, and v1 status/request constants. |
| Guest SDK | Removed v1 Source helper API and `SourcePlugin` trait. Kept shared checked Parameter Table decoding used by v2 Create. |
| Wasmtime Host | Removed v1 `PluginInstance`, Source lifecycle, v1 export validation/instantiation, and executable ABI dispatch. Module execution and structure validation use the v2 contract. |
| Fuel | Removed v1-only `PluginFuelPolicy` and its lifecycle path. Stateful v2 uses `InstrumentFuelPolicyV2` and the existing v2 ledger. |
| Sequence renderer | Removed `plugin_source` voice rendering, parameter special cases, and its cache classification. |
| Operation discovery | Removed the `plugin_source` operation descriptor and capability. The descriptor count is now 32. |
| Project reader | Removed the source-specific Parameter typing and literal decoder. Retained only an explicit rejection at the operation boundary so old Projects fail clearly. |
| Plugin Manager | Retains bounded Manifest v1/v2 discovery, inspection, and management for migration. This does not authorize execution. |
| ABI v2 shared records | Preserved ABI v2 Request/Event/Buffer/Asset layouts, status values, exports, byte encoding, alignment checks, limits, and Create/Process/Reset/Destroy semantics. Shared `ParameterEntryV1`, `ParameterValueTypeV1`, and `PARAMETER_ENTRY_V1_BYTES` remain because ABI v2 uses their established wire layout. |
| Project v1/v2 | Kept unrelated readers and operations. No Project format consolidation was included. |
| DSP/MIDI/Sequence libraries | Kept; retirement of one Plugin runtime was not used to remove reusable libraries. |

The legacy Project v1/v2 render JSON still emits its historical `plugin_fuel`
field with zero usage because those renderers no longer execute or authorize a
Plugin. Project v3 keeps its live ABI v2 Fuel Ledger. Plugin Bundle/Fuel CLI
options on legacy render/validate targets now fail explicitly instead of being
silently ignored.

Across the directly retired Plugin API, SDK, Host, Source dispatch, operation,
and Project reader implementation files, the diff removes 2,682 lines and adds
357 lines (net −2,325). The additions are retained ABI v2 paths, negative
tests, and shared validation; the number is a file-diff count, not a claim that
every changed line corresponds one-to-one with a deleted feature.

The standard Nix Plugin Registry no longer publishes `test-sine` or
`ride-cymbal`; it registers `sine-instrument-v2` and `parameter-sine-v2`.
The three ABI v1 Guest source projects and build entry points (`test-sine`,
`parameter-sine`, `ride-cymbal`) were removed. Small built Bundle fixtures and
legacy Project JSON remain only where needed for inspection, management, and
negative tests. Reproduce old Guest source from the AA2c Git revision.
External Plugin repositories were not changed.

## Negative behavior

- Manifest v1 can be recognized and managed, but `plugin test` reports that
  ABI v1 execution has been retired.
- A Project containing `plugin_source` is rejected at validation/render input
  parsing. Explicit or installed bundle resolution does not enable it.
- The v2 runtime checks the Guest ABI export and rejects a Guest reporting
  ABI version 1, even when presented under a v2 Manifest.
- Plugin-disabled builds keep management commands and return an explicit
  execution-disabled diagnostic for runtime-dependent commands.
- Failed operations do not replace an existing WAV.

## Artifact identity

The AA2a/AA2b tracked Bundle identities and representative Project PCM24 hashes
remain the expected reference values:

| Artifact | SHA-256 |
|---|---|
| AA2a WASM | `380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5` |
| AA2a Manifest | `98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b` |
| AA2a representative WAV | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` |
| AA2b WASM | `9e6fa336866aeefabdaa2ea2146e1bc7d7b594c77525e52f8ec3f34af90e5a62` |
| AA2b Manifest | `ff872609b90dc08d6bf6240f02a49e9a6915e53ba7fa41a55ce6c2640a8c68c2` |
| AA2b representative WAV | `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544` |

AA3a changes Host/runtime code, not either Guest source contract. The AA2a and
AA2b smoke scripts rebuilt their Guest WASM from the checked-in sources and
produced the same representative WAV hashes listed above. Those scripts
temporarily rewrote the tracked Guest module and Manifest; both tracked files
were restored afterward, and their original hashes above were rechecked. The
Host integration tests also exercised the checked-in Guest Bundle artifacts.

## Verification evidence

Executed for this closeout:

| Check | Result |
|---|---|
| `cargo fmt --all --check` in `nix develop` | Passed. |
| `cargo test --workspace --locked` | Passed, Plugin-disabled configuration. |
| `cargo test --workspace --locked --features plugin-wasmtime` | Passed, Plugin-enabled configuration, including ABI v2 Host and AA2a/AA2b integration tests. |
| Strict Clippy, both configurations (`--all-targets -- -D warnings`) | Passed after removing remaining legacy no-op authorization plumbing. |
| Native Release build, both configurations | Passed. |
| Workspace Check for `wasm32-unknown-unknown` and `wasm32-wasip1` | Passed. |
| `nix flake check` | Passed on x86_64-linux; Nix reported aarch64 and Darwin systems as incompatible and omitted them. |
| Standard and Tiny Nix package builds | Passed. |
| AA2a Sine smoke | Passed; representative PCM24 SHA-256 remained `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430`. |
| AA2b Parameter Sine smoke | Passed; representative PCM24 SHA-256 remained `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544`; 256/512/1024/2048/4096 frame renders matched. |
| AA2c packaging/registry smoke | Passed for registered, explicit, and installed ABI v2 bundles. |
| CY7c.2b and CY7c.6b.2 smoke scripts | Passed, including standalone v2/Project PCM match and expected retired ABI v1 test refusal. |
| CY7c.4a pedal test | Passed across 256/512/1024/2048/4096 block sizes. |
| AI5f canonical harness | Passed all 4 WAVs and 5 Stem WAVs with the recorded SHA-256 and byte sizes. W08 `manifest.json` retains its known metadata hash/size difference; all five declared WAV hashes and sizes match. |
| `git diff --check` | Passed. |

The final Native Release and both WASM target checks were rerun after the
legacy CLI-option rejection changes. The final Plugin-enabled strict Clippy,
Plugin-disabled targeted retirement tests, Plugin-enabled `plugin_source`
and Plugin Manager tests, and formatting/diff checks were also rerun.

The Plugin-disabled workspace suite was run again after the final runtime-path
cleanup. The Plugin-enabled suite passed 118 CLI unit tests (1 ignored), the
Host v2 test suite, and integration tests including the ABI v1 rejection cases.
The broader workspace and doc tests also passed in both configurations.

The smoke scripts for AA2a/AA2b compile the Guest source and therefore do not
prove that the on-disk historical Guest bytes were used during those particular
script runs; preservation was checked separately by hashing the restored
tracked Bundles, and existing-Artifact Host integration tests passed. No
external Piano, Cymbalium, or SF2 bundle was imported or modified.

## Canonical regressions

ABI v1-dependent canonical cases are retired cases, not passing or skipped
successes. Preserve their old expected hashes in history. AA3c–AA3e establish
an independent Project v3 Canonical Suite for retained behavior, continue
testing numeric contracts of retained DSP, and use AA2c's Git revision to
reproduce the old environment. The new suite is not required to emulate
intentionally retired features.

## AA3b handoff

Manifest v1/v2 parsing and management still exist. Before deleting those
branches, migrate retained CY7c ABI v2 Instrument, Effect, Resonator, Stereo,
and Audio Input fixtures to Manifest v3 and provide equivalent discovery and
install coverage. Keep their ABI v2 safety, event, Resource, and failure
contracts covered. Then AA3b can consolidate Manifest handling without
reintroducing ABI v1 execution.

Project v1/v2 removal remains AA3c. Package artifact strategy remains AA3d.
