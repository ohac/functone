# AA3b — Manifest v3 Consolidation

Status: **Complete**. AA3 remains **In progress**; AA3c–AA3e have not started.

## Current Bundle Contract

Current Plugin operations accept one strict Manifest model: Manifest v3 with
ABI v2. Manifest v1/v2, missing or malformed versions, and unknown versions
fail closed. No version dispatch, conversion to a v2 model, or compatibility
fallback remains. Old installed Bundles are neither converted, overwritten,
nor removed automatically; they appear invalid to current discovery and do
not block unrelated valid identities.

One bounded Manifest byte buffer is hashed and version-probed before strict
`ManifestV3` parsing. The small probe rejects malformed, missing, and duplicate
top-level version fields and reports v1/v2/unknown versions explicitly; it is
not a version dispatch or fallback. The strict v3 model is parsed from those
same bytes used for Manifest SHA-256. Semantic checks, Module hash/structure checks, declared
Bundle-file checks, and Asset-set checks lead to one `ValidatedBundleV3`
object. The ABI remains a separate concept: v3 Manifest selects ABI v2, and
ABI v2 Request, Event, Parameter, Buffer, Asset, Status, alignment, byte-order,
and lifecycle layouts were not changed.

Plugin Manager install/list/info/inspect/verify/path/remove/test and Explicit,
Local Installed, and Declarative Registry resolution use the v3-only model.
Discovery performs no Guest DSP. Info and Inspect expose `allowed_values` and
declared Asset requirements; Inspect distinguishes declaration from Host
executability. Verify checks Manifest, Module, and declared Bundle data
integrity, not DSP behavior. Standalone test remains an ABI v2 Instrument
path and rejects unresolved required Assets instead of substituting empty
data. Explicit identity mismatch and Local/Declarative conflict still fail
without fallback.

Project v3 uses the same validated Bundle model. Project v2 Plugin Nodes are
explicitly rejected, while the Project v1/v2 readers and unrelated legacy
operations remain pending AA3c. Manifest v3 is not added as a compatibility
layer for Project v2.

## Fixture Migration

Retained CY7c Instrument, Effect, Resonator, Audio Input, and Stereo synthetic
fixtures now use `manifest_version: 3`, `abi_version: 2`, and explicit
`data_assets: []` where no static data is declared. CY7c.2b Project fixture
uses a new Project v3 copy; historic Project v2 examples remain historical.
The CY7c pedal probe and standalone integration scripts generate v3 Manifests.
The CY7c.5a Audio Probe keeps its WASM Module bytes but publishes the changed
Manifest as Plugin version 0.2.0, avoiding same-ID/version replacement.
`tools/cy7c1-poc` now generates and validates Manifest v3.

AA2a/AA2b forward sine Bundle Module bytes and representative PCM remain
unchanged. The Audio Probe Manifest hash changes due to Manifest v3 and version
0.2.0; its Module hash remains unchanged. No external Plugin repository or
third-party data was modified.

## Preserved Safety and Static Data

The PD1–PD2 contract remains intact: declarations are authoritative; Required
means present, not non-empty; permitted zero-byte Assets are accepted and
hashed; duplicate/unknown/undeclared inputs and missing Required Assets are
rejected; per-Asset, aggregate, transient, Module, Manifest, and Guest Memory
limits remain enforced. Inline UTF-8/canonical Base64, authorized Local File,
and Manifest-authorized Bundle File resolution retain bounded read, hash
pinning, no-follow path behavior, and reuse of the validated bytes through
Guest Create. Non-Unix file resolution remains fail-closed. Existing
`create_identity_sha256` semantics are unchanged; full Create Invocation and
Render identities remain AA4+ work.

Registry resolution still checks ID/version and Manifest/Module hashes,
Bundle data hashes, read-only Registry policy, safe install staging, and
atomic publication. A Registry entry declaring Manifest v1/v2 is unusable.

## Tests and Validation

The automated coverage retains Host and CLI tests for Manifest v1/v2/unknown
rejection, malformed fields, ABI mismatch, Module/Manifest/Asset hashes,
parameters and `allowed_values`, Create-time Asset transfer, empty Assets,
Resource limits, Plugin Manager discovery, and Project v2 Plugin rejection.
The AA2a/AA2b smoke scripts rebuilt their Guests from source for functional
testing; their tracked Bundle files were restored to the starting Revision
and retain the hashes recorded below.

Recorded commands and results for this revision:

| Check | Result |
|---|---|
| `cargo test -p functone-plugin-host --features wasmtime --locked` | Passed: 36 Host unit tests, AA2a and AA2b integration tests |
| `cargo test -p functone-cli --features plugin-wasmtime --test plugin_manager --locked` | Passed: 5 CLI Manager integration tests |
| `cargo test --workspace --locked` | Passed with Plugin disabled. `cargo test --workspace --features functone-cli/plugin-wasmtime --locked` also passed, including integration and documentation tests; Plugin-enabled CLI had 118 passed and 1 ignored. |
| Strict Clippy (`--workspace --all-targets --locked -- -D warnings`), both with and without `functone-cli/plugin-wasmtime` | Passed in both configurations |
| `cargo fmt --all --check` | Passed after formatting changed Rust sources |
| Native Release build, both with and without `functone-cli/plugin-wasmtime` | Passed |
| `cargo check --workspace --target wasm32-unknown-unknown --locked` | Passed |
| `cargo check --workspace --target wasm32-wasip1 --locked` | Passed |
| `nix flake check` | Passed on x86_64-linux; other flake systems were not evaluated on this host |
| `nix build .#functone .#functone-tiny --no-link` | Standard and Tiny packages passed |
| `scripts/test-aa2a-sine.sh` | Passed; five block partitions matched the recorded PCM24 WAV hash `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430`; failure/output-protection checks passed |
| `scripts/test-aa2b-parameter-sine.sh` | Passed; five block partitions matched PCM24 hash `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544`; parameter/spectrum checks passed |
| `scripts/test-aa2c-packaging.sh` | Passed; Declarative, Explicit, and Installed Bundle renders matched |
| `scripts/test-cy7c2b-smoke.sh` | Passed after aligning the Project v3 fixture to Bundle v0.2.0; Instrument/Effect Full, Repeat, Node, Stem, Exact Range, accounting, and failure checks passed |
| `scripts/test-cy7c4a.py` | Passed with migrated Manifest v3 pedal fixture and 256–4096 Frame partitions |
| `scripts/test-cy7c6b2-standalone.sh` | Passed after updating its structured-error and retired-Manifest expectations; Standalone/Project PCM24 equality, clamping, Event, Fuel, and output protection checks passed |
| `benchmarks/ai6b4a/run_canonical_regression.py --binary target/release/functone` | Passed all four canonical WAVs and five W08 Stem WAVs with expected SHA-256 and byte sizes; Stem manifest metadata remains informational |
| `git diff --check` | Passed |

The result is based on synthetic/public Fixtures only. No external Piano,
Cymbalium, or SF2 Bundle was changed or incorporated.

## Source Inventory and Follow-up

Production code no longer contains `ManifestV1`, `ManifestV2`,
`ValidatedBundleV2`, `ValidatedBundleVersioned`,
`validate_bundle_versioned`, `validate_bundle_v2`, `validate_v2_bundle_parts`,
`abi_v2_bundle`, or `abi_v2_view`. Remaining old version text is limited to
fail-closed diagnostics, negative fixtures, ABI v2 names, and historical
documents. `docs/PLUGIN_MANIFEST_V2.md` is now labeled historical; current
authoring is in `docs/PLUGIN_MANIFEST_V3.md`.

Manifest-only types inherited from the v2 schema were renamed to neutral
`PluginKind`, `AudioPorts`, `AudioPort`, and `ResourceRequirements` because
Manifest v3 is their sole current schema. ABI-specific names such as
`AudioChannelLayoutV2` remain because they describe the actual ABI v2 Host
contract, not a retired Manifest model.

Known temporary limitation: Project execution code continues to reside in
the historically named `project_v2` CLI module and internally shares its
scheduler representation, but Project v2 Plugin Nodes are rejected. AA3c
will consolidate Project readers and dispatch without changing this boundary.
No new public Crate/API or future Manifest abstraction was introduced.

AA3c inherits the Project v2 Plugin rejection, Manifest v3 single model, and
all existing ABI v2/PD2 safety contracts. It must preserve unrelated Project
v1/v2 operations until each has an explicit migration or accepted retirement.

## Hash and Change Accounting

The tracked forward-fixture Bundle files remain identical to the starting
Revision after smoke-script Guest builds were restored:

| Artifact | SHA-256 |
|---|---|
| AA2a sine Module | `380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5` |
| AA2a Manifest | `98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b` |
| AA2b parameter-sine Module | `9e6fa336866aeefabdaa2ea2146e1bc7d7b594c77525e52f8ec3f34af90e5a62` |
| AA2b Manifest | `ff872609b90dc08d6bf6240f02a49e9a6915e53ba7fa41a55ce6c2640a8c68c2` |
| CY7c.5a Audio Probe Module | `9a27894ef6f7a83c43bfc54d92b3b724ea463a2fd5b6f98eda721bc4adc0fc1b` |

The AA2a/AA2b output hashes above match their completion records in the
smoke reruns. The Audio Probe Manifest was intentionally migrated to v3 and
versioned as `0.2.0`; its WASM Module bytes were retained. The code diff is a
net deletion because duplicate v1/v2 runtime, Bundle, Registry, and Project
Plugin branches were removed. Generated Bundle artifacts are not included.
