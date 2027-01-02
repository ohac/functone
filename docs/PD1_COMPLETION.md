# PD1 — Plugin Static Data Contract Completion

## Result

**PD1 Complete.** Manifest v3 declares bounded static Create data while
retaining ABI v2 request version 1, the 64-byte Create Request, the 32-byte
Asset Descriptor, and all existing Manifest v1/v2 contracts. Project data
binding/file loading remains PD2 and was not implemented.

## Implementation

- Added strict `ManifestV3` and `StaticDataDeclarationV3` types, versioned
  dispatch, and `validate_bundle_v3`. It reuses ABI v2 common schema and
  bundle/module validation without modifying the v2 Manifest type.
- Added declaration and Create-set checks for unique IDs/names, media/format
  metadata, required/optional values, per-entry and aggregate bytes, numeric
  kinds, optional raw-payload SHA-256, count limits, and pre-Create rejection.
- Added v3 Host API Instrument and Effect/Resonator entry points that reuse
  existing ABI v2 Runtime, Fuel accounting, module cache, and Guest records.
- Plugin Manager install/list/info/verify and PM5 Bundle integrity discovery
  recognize v3. `plugin inspect` reports declarations and Module structure
  without running DSP. Project v2/standalone test data binding stays
  unsupported and is not reported as executable.
- Existing SDK `decode_create_request` already exposes bounded
  Create-lifetime Asset views. No new SDK wire decoder or Guest Export was
  needed; author docs now state the borrow/copy lifetime.

## Contract decisions

- Manifest v3 requires `data_assets`, including `[]` for none. ABI remains 2.
- Data IDs are unique; names are independently unique. Numeric kinds may
  repeat because they classify payloads rather than identify them.
- Empty payloads are legal, subject to declared size and optional expected
  digest. Required means the ID must be supplied, not that bytes are nonempty.
- Host does not decode media type/format. It verifies declared metadata,
  numeric kind, limits, and optional raw-byte digest. Guest owns payload-format
  parsing during Create.
- Old Hosts reject Manifest v3. v1/v2 strict schemas are unchanged.

## Tests

The focused Plugin Host tests include valid v3 dispatch and a real synthetic
Guest Create that reads an uploaded byte through the unchanged ABI v2 Asset
Descriptor; repeated kind values; optional and empty data; required/missing
data; duplicate IDs/names; unknown fields/version; declaration byte/count
limits; wrong kind; per-asset/aggregate overflow; extra data; expected digest
mismatch; and rejection before Guest Create (zero Create Fuel). Existing
v1/v2 dispatch tests remain in place.

Verification on the final source state:

- `cargo test --workspace --locked` — passed (Plugin runtime disabled).
- `cargo test --workspace --locked --features functone-cli/plugin-wasmtime` —
  passed (Plugin runtime enabled).
- Strict Clippy passed in both configurations; `cargo fmt --all --check`
  passed.
- Native Release passed in both configurations.
- `wasm32-unknown-unknown` portable checks and Release, plus
  `wasm32-wasip1` `wasm-smoke` Release, passed.
- `nix flake check` and Standard/Tiny Nix package builds passed on
  `x86_64-linux`.
- The focused v3 Host tests passed (4 tests), versioned dispatch regression
  passed, and Plugin Manager integration passed with runtime disabled (4
  tests) and enabled (5 tests). The CLI fixture covers v3 inspect/install/list/info/verify
  plus the explicit standalone-test unsupported diagnostic.
- A temporary synthetic ABI v2 Effect Bundle declared as Manifest v3 passed
  `inspect`, `install`, `list`, `info`, and `verify`. The CLI reported the
  declarations and explicitly reported that Project v2 and standalone test
  do not bind v3 data.
- CY7c.2b smoke, CY7c.4a Pedal, and CY7c.6b.2 standalone/Project PCM
  regression scripts passed.
- AI5f canonical W02/W03/W04/W06 WAVs and five W08 Stems matched their
  baseline SHA-256 and byte sizes.
- `git diff --check` passed.

The Nix checks covered `x86_64-linux`; other systems were not evaluated.
No external Plugin Repository, Project JSON, external file resolver, audio
asset, or generated Plugin Bundle was changed or committed.

## PD2 handoff

PD2 must add explicit Project/Bundle data binding with strict schema
versioning, authorization, path/symlink safety, content-hash identity,
resource preflight, and Create-time transfer. It must preserve all v3
declarations and keep Plugin-specific formats opaque to Host.
