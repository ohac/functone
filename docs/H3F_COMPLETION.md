# H.3f Completion Review

## Scope and baseline

H.3f.6 completes the Project-owned Asset and Control value-model stages at
baseline `f40057285b597d1946126467f3725e382ace764e`. This milestone adds one
public-API integration test and this completion record. It adds no Production
Model, Runtime, DSP, parser, resolver, validation, or dependency behavior.

## Completed H.3f stages

- **H.3f.1 — Asset Path:** checked logical `AssetPath` and structural errors.
- **H.3f.2 — File Hash:** fixed 32-byte expected SHA-256 value and strict text
  conversion, without hashing file contents.
- **H.3f.3 — Asset Definition:** `AssetDefinition::Audio` and
  `AudioAssetFormat::Wav` over the existing AssetPath and FileHash values.
- **H.3f.4 — Boundary review:** Control/Asset contract review and Runtime
  boundary assessment in [H3F4_BOUNDARY_REVIEW.md](H3F4_BOUNDARY_REVIEW.md).
- **H.3f.5 — Ownership and layout:** native/WASI layout, ownership and
  workload measurements in [H3F5_MODEL_LAYOUT.md](H3F5_MODEL_LAYOUT.md), with
  detailed run records in the linked measurement files.
- **H.3f.6 — Integration and completion:** the public API composition test
  described below and final compatibility review.

H.3f introduced `AssetPath`, `AssetPathError`,
`InvalidAssetPathComponent`, `FileHash`, `FileHashError`,
`AssetDefinition`, and `AudioAssetFormat`. The existing Control, Binding,
Musical Foundations, and Sequence types were reused; they were not introduced
by H.3f.

## Public model contracts

The Asset ID is held by the enclosing map key, while each Asset Definition
retains metadata, logical path, declared WAV format, and optional expected
FileHash. Asset Path and File Hash validation do not establish filesystem
safety, file existence, or digest correctness.

Control values retain Constant, Frame/Seconds/Beat Curve, and Samples forms.
Their authored coordinates, order, interpolation tags, values, and explicit
Beat Tempo Map reference remain Project data. Binding values can contain a
whole Control Definition or an Asset reference without resolving it.

Model Equality compares retained values and representation. Runtime numeric
equality, Runtime content identity, and signal equivalence remain separate
contracts. Clone creates independently editable owned data while preserving
the authored IDs and references.

## Project Format compatibility

The reviewed Model structures match the current Project Format fields and
tagged values. Typed IDs remain distinct; Asset and Tempo Map references may
be unresolved in the Model. Invalid semantic states remain representable for
later validation. No Project Format values, canonical ordering, validation
classification, or Runtime rules changed.

The H.3f.4 review records **56 Pass**, **10 Deferred Implementation**, and
**1 Finding** across its 67 review items. The Finding remains: Runtime
`Envelope::value_at` can overflow its intermediate difference for finite
extreme Linear endpoints. It remains an explicitly deferred Runtime issue and
was not changed by H.3f.6. The detailed item evidence is in
[H3F4_BOUNDARY_REVIEW.md](H3F4_BOUNDARY_REVIEW.md).

## Integration test: Automation Sketch

[`asset_control_model_integration.rs`](../crates/functone-project/tests/asset_control_model_integration.rs)
contains the single test
`asset_and_control_models_compose_without_runtime_resolution`. It constructs
values exclusively through the crate's public API:

- Four Asset definitions (`guitar`, `guitar_alias`, `guitar_take2`, `kick`),
  including shared path/hash values and an absent expected hash.
- Two Tempo Maps, one Tuning, Project Settings and Project Defaults.
- A four-note `phrase` Sequence Definition and an independent Time Range.
- Constant, Frame, Seconds, Beat, and Samples Controls, plus empty,
  unordered, duplicate-point, unresolved-tempo, and overflowing-Samples
  examples.
- AssetRef and Control built-in literals through `LiteralValue` and
  `StaticBinding`, along with separate Constant and NoteGate Signal Bindings.

The test checks stored Model values, type compatibility, relevant Model
Equality distinctions, unresolved reference retention, sample-rate-change
independence, clone/edit independence, and that changing or removing a
Definition does not mutate references. No Runtime resolution, semantic
validation, time conversion, lowering, or rendering is performed.

The final assertion review also checks Control incompatibility with both
`AssetRef` and `F64`, compares original Control values and Bindings after
changing a cloned sample rate, asserts each edited Asset/Control field's
resulting value, and verifies both Definition maps against retained reference
IDs after deletion.

| Coverage | Result | Evidence |
|---|---|---|
| AC01–AC08: public construction, Asset map, identity, references and type fit | Pass | Integration test Asset map and AssetRef assertions |
| AC09–AC13: Constant, all Curve coordinates, Samples and invalid-value retention | Pass | Control construction and retained-field assertions |
| AC14–AC18: Builtin/Typed/Static Binding, type mismatch, invalid cases | Pass | Control binding loop and special-case assertions |
| AC19–AC20: Constant Signal and NoteGate separation | Pass | Distinct `SignalBinding` values and tags |
| AC21–AC24: Tempo, defaults, sample rate, Sequence coexistence | Pass | local typed maps, settings copies, Sequence and TimeRange |
| AC25–AC26: Asset and Control Model Equality | Pass | clone, hash casing, optional hash, signed zero, coordinate/order/interpolation cases |
| AC27–AC29: clone editing and reference independence | Pass | edited Asset/Binding clones and retained IDs after map mutation/removal |
| AC30: composition without Runtime resolution | Pass | complete scenario uses only Project-owned public Models |

## Hierarchy, layout, and ownership

H.3f.4's Project/Runtime boundary review and H.3f.5's measurement results
remain the detailed records. The measured Vec/Box/String ownership model is
retained; no production layout or ownership changes were justified. The
reported H.3f.5 values are observations, not ABI guarantees or resource
limits. Rust Model capacity is distinct from JSON input/parser limits and
from Runtime resource use.

## Validation results

The milestone validation commands and actual results are:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p functone-project`: 264 Unit passed, 3 ignored, 5 Integration
  passed, 25 normal Doctests passed, and 25 compile-fail Doctests passed.
- `cargo test --workspace`: passed across all workspace crates.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- Wasmtime `wasm32-wasip1` project tests: 264 Unit passed, 3 ignored, and 5
  Integration passed. Rustdoc tests are not run for this target.
- `cargo check -p functone-project --target wasm32-unknown-unknown`: passed.
- `cargo tree -p functone-project -e normal`: only `functone-math` is a normal
  dependency.
- `git diff --check`: passed.

The H.3f.5 ignored measurement harness remained ignored in normal native and
WASI test runs. No Production Rust code, dependency, Runtime, DSP, or
`functone-math` changes were made.

## Deferred responsibilities

H.3g and later stages retain Graph/Node/Parameter/Port Models, Render Target
and Export Models, Project Root and Definition Maps, Operation Catalog
integration, Project Reader, canonical serialization, semantic validation,
JSON Schema, and fixture-level integration. M5.2+ retains Runtime lowering,
Tempo Map resolution, Asset resolution and safe host path handling, digest
calculation/verification, WAV decoding, Control evaluation, and Runtime
integration. Resource limits and render/cache identity integration also
remain later work. This completion does not mean Assets can be loaded,
Controls evaluated, Projects read or saved, or audio rendered.

## Completion decision

The requested H.3f.6 integration and final review are complete. H.3f.1 through
H.3f.6, and therefore H.3f as a Project-owned Asset/Control model milestone,
are complete. H.3g and subsequent roadmap work, H.3 overall, and M5.1 overall
remain incomplete. The previously documented H.3f.4 Runtime finding remains
open as deferred work and is not represented as fixed.
