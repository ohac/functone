# H.3f.4 Control Definition and Runtime Boundary Review

## Reviewed baseline

The reviewed HEAD was `de491c89d69af04b243041bfd2ba512f45ac854d`
(H.3f.3, matching the requested baseline). The working tree was clean before
this review. The scope is the existing Control and Asset Models and their
boundaries; this document records review evidence, not a new value
specification.

Reviewed specifications include `PROJECT_FORMAT.md` (Control Signal
Definition, time coordinates, Asset Definition, `asset_ref`, `audio_source`,
`sampler` / `asset_sampler`, and validation), `OPERATION_CATALOG.md`,
`ARCHITECTURE.md`, `DECISIONS.md`, `OPEN_QUESTIONS.md`, `ROADMAP.md`,
`H3C_MODEL_LAYOUT.md`, `H3E_COMPLETION.md`, and the H.3d/H.3e review records.
Reviewed code includes the Project `control.rs`, `builtin.rs`, `literal.rs`,
`binding.rs`, `parameter_type.rs`, `time.rs`, `project.rs`, and Asset value
types; Runtime `ControlSignal` / `Envelope` in `functone-dsp`; and WAV decode,
AudioHash and Positioned Hash in `functone-core`.

No Project Format value rule or Runtime DSP/hash rule was changed. One focused
Project unit test was added for empty curves in all coordinate variants and
Samples range-boundary retention; existing tests cover the rest of the Model
contract.

## Project Model inventory

`ControlDefinition` has `Constant { value: FiniteF64 }`, `Curve(ControlCurve)`,
and `Samples { start: i64, values: Vec<FiniteF64> }`. `ControlCurve` fixes one
coordinate system per value: Frame with `i64`, Seconds with `Rational`, or
Beat with `Rational` and one required `TempoMapId`. `ControlPoint<T>` stores
position, finite value, and Step/Linear interpolation in author order. These
types derive structural Model equality and Clone; they do not evaluate,
convert, sort, resolve, or validate semantic constraints.

`BuiltinType::ControlDefinition` has the stable tag `control_definition`;
`BuiltinValue::ControlDefinition` owns the entire value in the established Box.
`TypedLiteral::Builtin`, `LiteralValue::{Typed, Raw}`, and
`StaticBinding::Literal` preserve the existing typed binding composition.
`SignalBinding::Constant` and `SignalBinding::NoteGate` remain independent
forms.

Assets use `AssetDefinition::Audio { name, description, path, format,
file_hash }`; `AssetId` is external to the value. `AssetPath` is the checked
logical Project path, `FileHash` is an expected raw-file digest, and
`AudioAssetFormat::Wav` is a declared format. None represents loaded or
resolved audio.

## Control Definition coverage

Result meanings: **Pass** means the existing Model contract is present;
**Finding** records a discovered issue outside this milestone's implementation
scope; **Deferred Implementation** means the format has a rule but the
lowering/runtime integration is not implemented. Evidence is abbreviated by
test name or source/document section.

| ID | Result / confirmation | Evidence |
|---|---|---|
| CR01 | Pass — finite Constant retained | `control_definition_variants_preserve_values_and_tags`; `FiniteF64` |
| CR02 | Pass — constant/curve/samples tags | `ControlDefinition::kind_name`; same test |
| CR03 | Pass — frame/seconds/beat tags and types | `ControlCurve::time_kind_name`; `control_curves_keep_coordinate_kind_order_duplicates_and_unresolved_maps` |
| CR04 | Pass — step/linear tags | `ControlInterpolation::as_str`; `control_point_interpolation_is_copied_and_last_point_tag_is_preserved` |
| CR05 | Pass — Model distinguishes signed zero | `FiniteF64` bitwise `Eq`; `control_definition_variants_preserve_values_and_tags` |
| CR06 | Pass — subnormal and finite extrema are retained in Control values | added `control_model_keeps_empty_curves_and_sample_range_boundaries`; `FiniteF64` boundary tests |
| CR07 | Pass — negative and i64 boundary Frame coordinates retained | `control_curves_keep_coordinate_kind_order_duplicates_and_unresolved_maps` |
| CR08 | Pass — negative/fractional Rational Seconds positions retained | same test |
| CR09 | Pass — Beat has one explicit typed TempoMapId | `ControlCurve::Beat`; same test |
| CR10 | Pass — unresolved TempoMapId retained | same test |
| CR11 | Pass — empty Frame, Seconds, Beat curves retained | added `control_model_keeps_empty_curves_and_sample_range_boundaries` |
| CR12 | Pass — unordered positions retained for Frame, Seconds and Beat | existing Frame fixture; added Seconds/Beat cases in `control_model_keeps_empty_curves_and_sample_range_boundaries` |
| CR13 | Pass — duplicate positions retained for Frame, Seconds and Beat | same existing Frame fixture and added Seconds/Beat cases |
| CR14 | Pass — single point, including Linear tag, retained | `control_point_interpolation_is_copied_and_last_point_tag_is_preserved`; Seconds single-point fixture |
| CR15 | Pass — mixed Step/Linear points retained in order | same interpolation test and Frame fixture |
| CR16 | Pass — final interpolation participates in Model Eq | same interpolation test |
| CR17 | Pass — coordinate systems cannot mix point Rust types | enum variant field types; `control.rs` compile-fail doctests |
| CR18 | Pass — vector order and contents participate in equality | `control_curves_keep_coordinate_kind_order_duplicates_and_unresolved_maps` |
| CR19 | Pass — negative Samples start retained | `samples_keep_start_empty_state_order_and_signed_zero` |
| CR20 | Pass — empty Samples retained, distinct by start | same test |
| CR21 | Pass — Samples start boundaries retained | existing MIN/MAX tests and added boundary table |
| CR22 | Pass — Samples range-overflowing values remain Project data | added boundary table; constructor-free public fields |
| CR23 | Pass — Samples element order retained | `samples_keep_start_empty_state_order_and_signed_zero` |
| CR24 | Pass — Constant/Curve/Samples are unequal variants | `control_definition_variants_preserve_values_and_tags` |
| CR25 | Pass — coordinate variants are unequal | `control_curves_keep_coordinate_kind_order_duplicates_and_unresolved_maps` |
| CR26 | Pass — Beat TempoMapId is part of Model equality | same test compares two unresolved IDs |
| CR27 | Pass — cloned point storage edits independently | `cloned_control_curve_and_samples_can_be_edited_independently` |
| CR28 | Pass — cloned Samples storage edits independently | same test |
| CR29 | Pass — Beat reference is an owned editable ID and Clone edit is independent | added `control_model_keeps_empty_curves_and_sample_range_boundaries` |
| CR30 | Pass — no model-specific value/count cap or normalization | `control.rs` declarations; no constructor; `Vec` and `FiniteF64` fields |

Project Format requires nonempty, strictly ordered Curve points for valid
input, while the common Project Model deliberately also holds invalid data for
later validation. This is consistent with `DECISIONS.md` and the established
Structure/Semantic boundary; it is not a format change.

## Binding compatibility

| ID | Result / confirmation | Evidence |
|---|---|---|
| CB01 | Pass — built-in kind and fixed tag | `BuiltinType::ControlDefinition::as_str()`; `builtin_values_match_exactly_one_of_all_six_builtin_types` |
| CB02 | Pass — every Control variant is storable | `BuiltinValue::ControlDefinition(Box<ControlDefinition>)`; `builtin_values_match_exactly_one_of_all_six_builtin_types` |
| CB03 | Pass — Control Builtin matches declared Builtin type | `TypedLiteral::matches_type`; `typed_literal_matches_exactly_one_of_all_twenty_parameter_types` |
| CB04 | Pass — incompatible ParameterType is false | same matching test |
| CB05 | Pass — type matching does not semantically validate | `matches_type` docs/implementation; empty and invalid-order fixture matches Builtin identity |
| CB06 | Pass — typed and raw LiteralValue remain distinct | `LiteralValue::{Typed, Raw}`; literal tests |
| CB07 | Pass — StaticBinding stores whole Control Definition | `StaticBinding::Literal`; `static_binding_clone_keeps_owned_literal_and_reference_data_independent` |
| CB08 | Pass — Constant Definition and Constant Signal Binding differ | `ControlDefinition::Constant` vs `SignalBinding::Constant(StaticBinding)`; Project Format section “Constant and Constant Signal Binding” |
| CB09 | Pass — NoteGate remains a separate SignalBinding | `SignalBinding::NoteGate`; signal-binding tests |
| CB10 | Pass — no Binding exists inside Control points/samples | closed Control structs/enums; `control.rs` |

## Project-to-Runtime correspondence

| ID | Result / confirmation | Evidence |
|---|---|---|
| RB01 | Deferred Implementation — Constant carries value needed by `ControlSignal::constant` | `ControlDefinition::Constant`; Runtime constructor; `control_source` Catalog mapping |
| RB02 | Deferred Implementation — Frame points carry position/value/interpolation needed by `Envelope` | Project and Runtime point structures; frame conversion is identity |
| RB03 | Deferred Implementation — Seconds retain exact Rational positions; lowering needs Project sample rate and nearest-even conversion | Project Format “Curve and Control Point”; `ProjectSettings`; exact time API |
| RB04 | Deferred Implementation — Beat retains exact Rational and explicit map ID; lowering needs resolved map and sample rate | `ControlCurve::Beat`; Project Format prohibits implicit defaults |
| RB05 | Pass — local-frame behavior and no implicit placement/origin are specified | Project Format Beat/Curve coordinate rules; `DECISIONS.md` Sequence Renderer boundary |
| RB06 | Pass — Runtime Envelope interpolates in resolved frame coordinates | `Envelope::value_at`; Project Format’s Beat 0/2/4 example |
| RB07 | Deferred Implementation — format specifies nearest-even absolute conversion and collision/overflow rejection; lowering absent | Project Format time-coordinate and validation sections; no Project lowerer exists |
| RB08 | Pass — Model retains start and values; Runtime checks `start.checked_add(len)` | added Model boundary test; `ControlSignal::samples` in `functone-dsp/src/lib.rs` |
| RB09 | Pass — Runtime hash encodes f64 bit patterns, so signed zero differs | `ControlSignal::canonical_hash` uses `to_bits()`; source review |
| RB10 | Pass — Runtime `ControlSignal` derives ordinary `PartialEq`, where +0 and -0 compare equal | Runtime type derives `PartialEq`; Rust f64 comparison semantics |
| RB11 | Pass — final interpolation is included in canonical hash input | `canonical_hash` hashes every point interpolation; Model final tag test |
| RB12 | Pass — Runtime classification is Exact for Constant/Samples/all-Step; Pure for any Linear | `ControlSignal::reproducibility`; existing `control_hash_and_classification_follow_canonical_values` |
| RB13 | Finding — finite endpoints can overflow the Runtime difference intermediate in `v0 + (v1-v0)*t`; no finite-result/error check exists in `Envelope::value_at` | Runtime source review; details below |
| RB14 | Pass — Project uses `Vec<FiniteF64>`; Runtime Curve uses `Envelope`, Samples uses `Arc<[f64]>` | Project and Runtime type declarations; no shared ownership graph |
| RB15 | Deferred Implementation — Project Format/Catalog defines operation constraints; no Project Semantic Validator/lowerer exists here | `PROJECT_FORMAT.md`, `OPERATION_CATALOG.md`; Runtime constructors retain their own checks |

Seconds and Beat remain exact until a later lowering step. Runtime itself only
receives frame-domain `ControlSignal`s. The illustrative 48 kHz tempo example
in Project Format is specification evidence, not a conversion performed by
this review.

### Runtime numerical finding

`Envelope::value_at` evaluates a Linear segment using the difference
`right.value - left.value`. With finite endpoints `-f64::MAX` and `f64::MAX`,
that difference overflows to infinity even when evaluating the midpoint, whose
mathematical interpolation is finite. `Envelope::new` checks finite stored
values and ordered positions, but `value_at` does not check its computed
result. The Project Model correctly retains both endpoints under the accepted
FiniteF64 policy. This is a Runtime numerical issue, not a Project Model
failure; Runtime/DSP changes are outside H.3f.4. The handling policy should be
reviewed in a separate Runtime task before claiming all interpolated outputs
are finite. No DSP code was changed here.

## Model Equality and Runtime Identity

Project Model equality is derived over authored values and tags. Runtime
`ControlSignal` equality is Rust `PartialEq`; the canonical content hash is a
separate versioned SHA-256 encoding with variant tags, positions, lengths,
interpolation tags and exact `f64::to_bits()` values. For example,
`+0.0` and `-0.0` are unequal Project values, equal under Runtime
`PartialEq`, and different Runtime canonical-hash inputs. The latter is
confirmed by source inspection; the existing fixed-vector/hash tests cover
canonical hashing generally but do not assert this one signed-zero pair.

Signal Equivalence means equal values for every queried frame and is not the
same as either equality or hash. A Constant and a single-point Curve, or
Constant zero and empty Samples, may be signal-equivalent while retaining
different Project forms and Runtime hash encodings. A Frame Curve and a
Seconds Curve can lower to the same Runtime points at a fixed sample rate;
their Project values remain different, while identical lowered Runtime
representations feed the same canonical-hash bytes. No lowering test was
claimed because the Project lowerer is not implemented.

Runtime Reproducibility remains intrinsic to the resolved signal: Constant,
Samples, all-Step curves and single-point Step curves are Exact; a Linear tag
anywhere in a Curve, including its final point or a single point, makes the
Runtime classification Pure. The source implementation and existing
classification test agree with `PROJECT_FORMAT.md` and
`OPERATION_CATALOG.md`. Graph-level classification also includes dependencies
and the consuming operation; it is not a Project Model trait.

## Asset and Resolver boundary

Asset Model fields contain all authored data needed to resolve a WAV Asset:
outer `AssetId`, logical `AssetPath`, declared format, optional expected raw
FileHash and optional metadata. The core decoder takes bytes and returns an
AudioBuffer, SampleRate and PCM format; `content_hash` hashes decoded sample
identity and sample rate; `positioned_hash` additionally includes frame
position. DSP Render Keys consume effective Runtime inputs, not Project
metadata or FileHash unconditionally.

| ID | Result / confirmation | Evidence |
|---|---|---|
| AB01 | Pass — AssetId is the external map key, not in Definition | `AssetDefinition::Audio`; Project Format Asset Definition |
| AB02 | Pass — path and declared WAV tag are independent; no extension check | `AssetDefinition::audio`; AD19 and Asset Model docs |
| AB03 | Pass — optional expected FileHash is retained; no computation | `AssetDefinition` source; H.3f.2 FileHash contract |
| AB04 | Deferred Implementation — root confinement, symlink/TOCTOU and host rules are specified for future Resolver | Project Format “Path and resolver boundary” |
| AB05 | Deferred Implementation — exact bytes checked must be the bytes decoded | Project Format “File Hash and decoded audio identity” |
| AB06 | Pass — raw file FileHash differs in subject from decoded AudioHash | Project Format; `functone_core::content_hash` |
| AB07 | Pass — Positioned Hash adds start frame to AudioHash | `functone_core::positioned_hash` |
| AB08 | Pass — metadata/IDs/paths are not unconditional DSP key inputs | Project Format File Hash section; `op_key` source |
| AB09 | Deferred Implementation — `audio_source` Project-rate match/no-resample rule is specified; Asset Resolver/Project lowering absent | Project Format “asset_ref and audio_source”; Operation Catalog |
| AB10 | Deferred Implementation — sampler bindings and Asset-native/output-rate distinction are specified; `asset_sampler` Project expansion absent | Project Format and Operation Catalog sampler sections |
| AB11 | Pass — core exposes PCM16/24 RIFF byte decoder; caller provides bytes | `functone_core::decode_wav`; WAV tests |
| AB12 | Pass — `TypedLiteral::AssetRef` and `matches_type` check variant only, not existence | `literal.rs`; missing-reference fixture in `typed_literal_fixtures` |

Resolver obligations remain root confinement, host-specific path safety,
symlink and check/use race handling, no tilde/environment expansion or URL
decoding, expected FileHash verification, and decoding the same bytes that
were verified. Cache presence cannot bypass required verification. This
review did not perform file I/O or claim Resolver behavior is implemented.

## Validation responsibility matrix

| Condition | Responsibility confirmed by existing design |
|---|---|
| Unknown Control kind, malformed/non-finite typed value, invalid Rational representation, omitted Beat TempoMapId | Structure / future Reader |
| Empty, unordered, duplicate Curve points; dangling TempoMapId; invalid Project sample rate | Semantic validation; preserve authored Model values |
| Seconds/Beat conversion collision or frame overflow; Samples terminal overflow | Lowering/runtime boundary checks; do not rewrite Model values |
| Runtime resource cap exceeded | Runtime |
| Consumer-specific value range; computed non-finite interpolation | Consumer/Runtime; the interpolation case is the finding above |
| Malformed AssetPath/FileHash syntax | Structure / value constructors |
| Unresolved AssetId | Semantic validation |
| Missing file, unsafe path, FileHash mismatch, decode error, `audio_source` rate mismatch | Resolver / lowering / Runtime |

This is a responsibility summary, not a change to Diagnostic Registry stages.

## Test coverage matrix

All requested IDs CR01–CR30, CB01–CB10, RB01–RB15 and AB01–AB12 are listed
above. Project Model behavior is covered by existing tests and one new
boundary-preservation test, including all coordinate variants and finite
numeric extremes. Lowering, Resolver and Runtime behavior is marked
Deferred Implementation where no implementation exists; source-only Runtime
findings are labeled as such, not reported as executed feature tests.

## Findings and deferred work

1. **Runtime finding, not a Project Model blocker:** Linear interpolation may
   produce a non-finite intermediate from finite endpoints because the
   subtraction is not overflow-safe and its result is not checked. This review
   leaves Runtime unchanged; see the numerical finding above and the matching
   item in `OPEN_QUESTIONS.md`.
2. **Deferred:** Project Control lowering, Tempo Map resolution, Rational to
   frame conversion, collision/overflow diagnostics, Project operation
   catalog implementation, Asset Resolver and `asset_sampler` expansion.
3. No missing Project Model field or binding value was found for the specified
   later lowering boundaries. No Project Production code change was needed.

## Verification results

All checks ran in the pinned Nix environment (Rust/Cargo 1.85.1).

- `cargo fmt --all -- --check` — passed.
- `cargo test -p functone-project` — passed: 264 unit tests, 3 ignored;
  4 integration tests; 25 normal doctests; 25 compile-fail doctests.
- `cargo test --workspace` — passed across all workspace crates; Project
  counts match the package run above.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo --config 'target.wasm32-wasip1.runner=["wasmtime","run"]' test
  -p functone-project --target wasm32-wasip1` — passed under Wasmtime:
  264 unit tests, 3 ignored; 4 integration tests. Rustdoc tests were not run
  for this WASI command.
- `cargo check -p functone-project --target wasm32-unknown-unknown` — passed.
- `cargo tree -p functone-project -e normal` — only
  `functone-math` is a normal dependency.
- `git diff --check` — passed. Cargo manifests and lockfile are unchanged.

No Runtime, DSP, `functone-math`, manifest, lockfile, or Project production
code was changed. Only one Project Model test was added.

## Completion status

H.3f.4 is complete as a Project Model and boundary review when the required
validation succeeds. The Runtime interpolation finding is explicitly outside
the milestone's permitted code scope and does not indicate missing Project
data; it remains recorded for a separate Runtime review. H.3f.5 and H.3f.6
remain not started.
