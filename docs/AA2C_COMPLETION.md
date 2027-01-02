# AA2c — Packaging, Integration & Legacy Removal Readiness

Status: **Complete** (AA2 and AA2c).

This closes the packaging and retirement-readiness gate. It does not remove
ABI v1, Manifest v1/v2, or Project v1/v2; those remain part of this revision
and must continue to pass their retained regressions until AA3.

## Forward Bundle packaging

The two forward Sine Instruments are separate immutable Bundle identities:

| Plugin | ABI / Manifest | Bundle files | Module SHA-256 | Manifest SHA-256 |
|---|---|---|---|---|
| `org.functone.sine-instrument-v2` `0.1.0` | v2 / v3 | `sine-instrument-v2.wasm`, `plugin.json` | `380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5` | `98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b` |
| `org.functone.parameter-sine-v2` `0.1.0` | v2 / v3 | `parameter-sine-v2.wasm`, `plugin.json` | `9e6fa336866aeefabdaa2ea2146e1bc7d7b594c77525e52f8ec3f34af90e5a62` | `ff872609b90dc08d6bf6240f02a49e9a6915e53ba7fa41a55ce6c2640a8c68c2` |

Both Guest build scripts use the pinned Rust 1.85.1 Nix development toolchain,
build `wasm32-unknown-unknown --release` with exported memory, regenerate the
Module SHA in the Manifest, and leave their output in the tracked Bundle
directory. AA2c reran both complete Production Host smoke scripts. The
regenerated Module and Manifest hashes remained byte-for-byte equal to the
checked-in artifacts and AA2a/AA2b records. This is evidence for the pinned
local Linux build; it is not a cross-toolchain or cross-architecture
reproducibility claim.

The flake's read-only `plugin-registry` output now includes both forward
Bundles and retains the existing `test-sine` and `ride-cymbal` entries through
AA3. `nix/plugin-registry-example.nix` demonstrates the same forward entries
for Home Manager while retaining the existing Ride entry. The registry
builder records each Bundle's ID/version and Manifest/Module hashes; the
Bundle paths are Nix Store references. It does not copy Plugin bytes into
Functone's mutable Plugin Store.

The repeatable Registry integration command is:

```sh
nix develop -c cargo build --locked -p functone-cli --features plugin-wasmtime
nix develop -c bash scripts/test-aa2c-packaging.sh
```

The script builds the Nix Registry, checks declarative `list`, `info`, and
`verify`, confirms `style.allowed_values` discovery, renders with declarative
resolution, compares it with explicit Bundle resolution, installs the same
Bundle into an isolated temporary Store and compares that render, then checks
that a changed Manifest under the same ID/version is rejected as a
Local/Registry conflict. Discovery and Verify do not call Guest DSP. Both
AA2a and AA2b smoke scripts also install into isolated Stores and exercise
Project v3 rendering. Registry and Store data used by the script are
temporary/Nix Store data only.

## Standard, Tiny, targets, and CI

| Surface | Current contract and evidence | Boundary |
|---|---|---|
| Standard Nix package | `flake.nix` builds `functone` / `functone-full` with `plugin-wasmtime`; x86_64-linux `nix flake check` and Standard build pass. | Native Wasmtime execution is included on the tested platform. Other flake systems were not exercised here. |
| Tiny Nix package | `functone-tiny` builds without `plugin-wasmtime`; x86_64-linux build passes. Bundle discovery/management and structural checks remain available according to the CLI boundary. | Guest DSP execution is unavailable and must fail explicitly. Tiny is not an ABI v2 render target. |
| Plugin-disabled Cargo build/tests | The CLI default feature set is empty; `plugin-wasmtime` explicitly enables `functone-plugin-host/wasmtime`. Both disabled and enabled Workspace tests/clippy are run. | Compile-time feature state is not inferred from WASM/WASI target support. |
| CI Rust job | Existing locked tests, Release CLI, canonical artifacts, portable WASM/WASI checks, and WASI smoke execution remain. Added direct AA2a/AA2b scripts, which rebuild each Guest with the pinned CI Rust toolchain and execute through the Native Production Host. | CI's two new Guest integrations execute on `ubuntu-latest`; this does not claim Native Wasmtime inside WASI. |
| Linux musl candidate artifact | `.github/workflows/ci.yml` invokes Cargo for `x86_64-unknown-linux-musl` without `--features plugin-wasmtime`; `functone-cli` defaults to no features. The archive therefore has no Native Wasmtime Plugin execution. | A Plugin-enabled musl build has not been established. Wasmtime's musl compatibility and static link behavior need a dedicated experiment before such an artifact is advertised. A glibc Linux Plugin-enabled artifact is a plausible separate candidate, not yet an approved release. |
| `wasm32-unknown-unknown` | Portable workspace check/build and Core WASM Guest builds are covered. | This is not a browser Plugin Host claim. |
| `wasm32-wasip1` | Workspace and WASI CLI smoke build/check/run coverage remains. | WASI CLI execution is not Native Wasmtime Host execution and does not imply Guest Plugin hosting. |

No Release, Tag, or public artifact was created. `V020_RELEASE_READINESS.md`
remains a separate preflight; versioning, release matrix, archive provenance,
and publication decisions are not AA2 completion conditions.

## Integrated verification evidence

AA2c directly reran, in the pinned Nix environment:

- `scripts/test-aa2a-sine.sh`: rebuilt and installed the v2/v3 Sine Bundle;
  inspect/install/verify, Validate without Guest DSP, Full/Repeat/Node/Stem/
  Exact Range, PCM16/PCM24, seed isolation, Reset, diagnostics equivalence,
  five actual block partitions, and failed-output protection passed. PCM24
  hash remained `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430`.
- `scripts/test-aa2b-parameter-sine.sh`: rebuilt and installed the v2/v3
  parameterized Bundle; static parameter schema/defaults/`allowed_values`,
  Validate, Full/Repeat/Node/Stem/Exact Range, PCM16/PCM24, diagnostics,
  deterministic parameter ordering/default resolution, Reset, five actual
  block partitions, invalid-schema/input rejection, acoustic checks, and
  output protection passed. PCM24 hash remained
  `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544`.
- `scripts/test-aa2c-packaging.sh`: declarative, explicit, and installed
  resolution matched; Registry conflict was rejected; parameter discovery
  returned the declared finite style values.

The two Project examples have distinct Plugin IDs and independent Guest
states. AA2a/AA2b smoke tests establish each Plugin's own Reset and resource
behavior. Existing PD2 test coverage remains in the full enabled Workspace
suite: Manifest v3 static Asset declarations, inline/file resolution,
content hashes, bounded data, Project v3 Full/Repeat/Node/Stem/Exact Range,
and failure atomicity. The AA2c Registry script is supplemental; it does not
replace PD2 coverage or claim every historical PD2 matrix was manually
repeated in this task.

`AA2A_COMPLETION.md` and `AA2B_COMPLETION.md` contain the per-Plugin numeric,
Fuel, Memory, and representative WAV details. The Smoke test outputs above
confirm the recorded Bundle/module and WAV identities have not drifted.

## AA3 source and test audit

This is an inventory and migration gate, not a deletion allowlist. Re-run
repository-wide searches during each AA3 stage; preserve coverage of bounded
resources, typed parameters, hashing, deterministic scheduling, isolation,
and atomic output even when the old wire formats disappear.

| Area found in current source | AA3 disposition |
|---|---|
| `crates/functone-plugin-api/src/lib.rs`: v1 Source request/response records, v1 constants/codecs, alongside v2 records and fixed byte encoders/decoders | Remove v1-only records and dispatch in AA3a. Keep all ABI v2 offsets, sizes, endian rules, reserved-byte checks, and exported lifecycle contract unchanged. |
| `crates/functone-plugin-sdk/src/lib.rs`: v1 Source helper module plus v2 Instrument/Audio/event/parameter/data helpers | Remove v1 Source helpers in AA3a. Keep portable v2 helpers and parameter/data validation. |
| `crates/functone-plugin-host/src/lib.rs`: `ManifestV1`, `ManifestV2`, `ManifestV3`, version dispatch, v1 `PluginInstance`, v2 `PluginRuntime`, `validate_bundle` and `validate_bundle_v2/v3` | Retire v1 runtime with AA3a; retire Manifest v1/v2 dispatch in AA3b after v2 Guests are ported to v3 manifests. Retain v3 and Native module/file/hash checks. Do not confuse ABI v2 with Manifest v2: ABI v2 remains. |
| `crates/functone-cli/src/plugin.rs`, `sequence_render.rs`, `operations.rs`, `main.rs`: `plugin_source` and ABI v1 Source render configuration | Remove the Source operation and v1-only command path in AA3a after deciding accepted Early CLI/MIDI/GM feature loss. Preserve ABI v2 `plugin_instrument` and `plugin_audio` handling. |
| `crates/functone-cli/src/project_v2.rs`, v1 `schema.rs` / reader paths, CLI dispatch | Consolidate v3 as the only current Engine Project in AA3c. Reuse the v2 scheduler internally only after moving it behind v3 input and proving no v2 JSON is silently accepted. Retire v1 early-CLI reader and v2 wire schema/dispatch. |
| `crates/functone-cli/src/plugin_manager.rs`, `plugin_registry.rs` | Keep read-only discovery, ID/version resolution, hash checks, conflict handling, staging/atomic install, and safe Bundle/Data resolution. Remove only v1/v2 Manifest branches at the corresponding stage; preserve v3 management and Nix Registry. |
| `crates/functone-cli/tests/`: `mp13a_plugin.rs`, `mp13b_plugin_source.rs`, `plugin_manager.rs`, `project_render.rs`, `stems_render.rs`, `project_inspection.rs`, plus Host/API integration suites | Replace assertions that require retired behavior with v3 fixtures. Keep safety and deterministic behavior assertions; retain historical evidence in old revisions rather than deleting all tests. |
| `plugins/test-sine`, `plugins/parameter-sine`, `plugins/ride-cymbal`, old `examples/early_cli/*plugin_source*`, and v1 build/install scripts | Retire or explicitly mark archival only after current fixtures and Registry entries no longer depend on them. `sine-instrument-v2` and `parameter-sine-v2` are the forward replacements; no same-ID/version overwrite. |
| `scripts/test-cy7c2b-smoke.sh`, `scripts/test-cy7c4a.py`, `scripts/test-cy7c6b2-standalone.sh`, `plugins/cy7c1-resonator`, `plugins/cy7c5a-audio-probe` | These include Manifest v2 ABI v2 fixtures. Migrate their Manifests to v3 where their declared contracts can be represented, then run the same Event/Audio/Effect/Resonator/Pedal/Strike/Choke/Reset/Memory/Fuel/failure matrix. Do not remove a case just because its Manifest is old. |
| `Cargo.toml`, `Cargo.lock`, optional Wasmtime dependency and CLI feature | Wasmtime stays Native-only for Plugin execution. AA3 may simplify the feature graph after v1 removal, but keep compile-time Plugin-disabled validation and supported WASM/WASI builds explicit. |
| `flake.nix`, Home Manager Registry example, `.github/workflows/ci.yml`, Nix plugin build and canonical scripts | Remove legacy Bundle entries and v1-only build checks only after all v3 migration gates pass. Keep forward Bundle builds, Registry hashes, Plugin-enabled CI, canonical WAV/Stem checks, Tiny boundary and native/WASM/WASI distinction. |
| `docs/`, README, CLI help, examples, benchmarks and release notes | Replace active v1/v2 guidance with v3; preserve prior completion records as historical records, and clearly label any retained archive-only material. No parser fallback for removed versions. |

### ABI v2 types with legacy names

`ParameterEntryV1` and `PARAMETER_ENTRY_V1_BYTES` are not ABI v1-only:
ABI v2's Create Parameter Table and v2 Host/Guest decoder use that exact
record. `functone-plugin-sdk::v2::decode_parameters_from` decodes it through
the shared portable API. AA3 must keep the bytes and offsets. A neutral
source-level alias/module name can be considered only as a non-wire migration;
do not delete or resize the record based on its suffix. Shared portable
Parameter decoding and exact type/range/allowed-value rules remain required.

### Manifest v2 fixtures and external Plugins

Current internal CY7c smoke/Host coverage still synthesizes ABI v2 Manifest v2
Bundles; Project v2 tests also encode the predecessor wire version. The
`cy7c1-resonator`/Audio Probe and the three smoke scripts above are migration
inputs, not disposable test noise. AA3b must move those tests to Manifest v3
and, where Project v2 is embedded, AA3c must make them Project v3 fixtures.
Keep tested contracts including Stereo, audio input, Effect/Resonator,
pedal, strike, choke, event ordering, state, resource/fuel, and failure
isolation. If a real external Plugin Bundle cannot be migrated, document that
external availability gap separately from internal Engine capability.

Recorded external evidence is limited to read-only reports already in this
repository: `functone-piano` provided an ABI v2/Manifest v2 development
Bundle, including a real `stereo_lr` Instrument verified in CY7c.7d;
Cymbalium provided ABI v2/Manifest v2 Instrument and Resonator evidence in
CY7c.5/7a. Those reports did not modify or vendor either Plugin. Because they
already target ABI v2, a simple v3 declaration with `data_assets: []` may be
Manifest-only when the same port/event/parameter/resource contract suffices.
Guest WASM must change if the new contract requires behavior/data the module
does not implement. `functone-sf2` was not inspected or changed during AA2c;
the AA1 migration impact remains that older ABI v1 Bundles would need a
separate Plugin migration. External migration is not an AA3 gate, and no
Bundle/asset is copied here.

## AA3 staged removal plan

1. **AA3a — ABI v1 Runtime Retirement.** First freeze a complete list of v1
   records, Host calls, `plugin_source`, CLI options, and v1-only tests.
   Remove the v1 Host/runtime/SDK/dispatch and explicitly accept or replace
   users of the old Source route. Run Plugin-enabled and disabled Workspace
   suites, ABI v2/v3 Guest integration, Project v3 paths, Nix Standard/Tiny,
   and canonical WAV/Stem checks. Unknown ABI values must continue to fail
   closed. Keep Manifest v1 only if transitional Manager code still requires
   it; do not reinterpret its ABI.
2. **AA3b — Manifest v3 Consolidation.** Port every retained ABI v2 Guest
   fixture currently generated with Manifest v2 to v3, validate and execute
   it, and retain all supported capability cases. Only then remove Manifest
   v1/v2 structs, dispatch and installation/inspection branches. Verify v3
   `allowed_values`, Static Data declaration, hashes, discovery and Registry
   integrity. Unknown versions fail closed.
3. **AA3c — Project v3 Consolidation.** Migrate tests/examples for v2
   Instruments, Effects, Resonators, Events, audio graph, Stereo and render
   targets to strict Project v3. Keep one implementation of scheduling and
   resource preflight behind v3 input. Delete v1/v2 readers and dispatch only
   after Full/Repeat/Node/Stem/Exact Range, Data binding, Mono/Stereo,
   block-invariance and failure atomicity all have v3 evidence. Retain the
   Engine's intentional feature-loss list.
4. **AA3d — CLI, Packaging, CI & Test Realignment.** Remove obsolete Source
   commands/options and old-only fixtures/scripts, simplify Cargo/Nix/CI
   while preserving Tiny and Native-vs-WASI boundaries, forward Bundle build,
   Registry conflict tests and full canonical coverage. Build the selected
   Plugin-enabled release candidate separately from any static/minimal CLI.
5. **AA3e — Legacy Removal Integration & Closeout.** Run the final matrix
   from a clean checkout: enabled/disabled tests and Clippy, Release, v3
   Guest and Project integration, PD2 resolver/data cases, CY7c capability
   cases, Registry install/discovery/conflicts, package profiles, portable
   WASM/WASI checks, canonical 4 WAV + 5 Stem, and fail-closed retired/unknown
   versions. Record accepted Early CLI/GM/MIDI losses and the exact old
   preservation revision. Only after closeout should a separate release
   decision choose SemVer/tag/publication.

Historical support can be reproduced from this AA2c completion revision or
earlier pinned revisions. The v0.2.0 / v0.3.0 convention remains a proposal,
not a package-version change or AA3 requirement.

## Checks performed for AA2c

All commands below completed successfully in the pinned Nix environment on
the local `x86_64-linux` system:

- `nix develop -c bash scripts/test-aa2a-sine.sh`
- `nix develop -c bash scripts/test-aa2b-parameter-sine.sh`
- `nix develop -c bash scripts/test-aa2c-packaging.sh` (including Nix
  `plugin-registry` build and explicit/installed/declarative resolution)
- `nix develop -c cargo test --locked --workspace`
- `nix develop -c cargo test --locked --workspace --features functone-cli/plugin-wasmtime`
- `nix develop -c python3 benchmarks/ai6b4a/run_canonical_regression.py --binary target/release/functone --output /tmp/aa2c-canonical.json` — all four canonical WAVs and five W08 Stems matched expected SHA-256 and bytes; W08 manifest metadata remained informationally different (8,027 bytes observed versus 7,359 baseline) while every declared Stem hash/size matched.
- Strict Clippy, with Plugin disabled and enabled:
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and the
  same command with `--features functone-cli/plugin-wasmtime`.
- `nix develop -c cargo fmt --all --check`
- Native Release workspace builds with Plugin disabled and enabled.
- Workspace checks for `wasm32-unknown-unknown` and `wasm32-wasip1`.
- `nix flake check`
- `nix build .#functone .#functone-tiny --no-link`
- `git diff --check` after final edits.

The Workspace suites exercised the existing PD2 Host/Project tests, including
Manifest v3 Static Data, bounded resolution, hashes, render paths and failure
protection. AA2a and AA2b smoke commands separately confirmed their
representative PCM24 hashes. `nix flake check` reported all checks passed but
omitted `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin`; no result is
claimed for those systems. The WASI target was compile-checked, not used as a
Native Plugin Host. CI's new Ubuntu Guest integration commands are recorded
in the workflow, but a GitHub-hosted workflow run was not triggered by this
local task.

AA2c is complete. AA2 is complete. AA3 and all its substages remain not
started; no Legacy code was deleted.
