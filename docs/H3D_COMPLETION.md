# H.3d Musical Foundations Completion Review

H.3d.6 completes the H.3d integration review. H.3d.1–H.3d.6 and H.3d as a
whole are complete. No Tuning/Tempo resolution, Semantic Validation, Runtime
conversion, or time arithmetic API was introduced. H.3e and later milestones
remain incomplete.

## Reviewed implementation

The review covered the five H.3d milestone commits:

| Step | Commit | Result |
| --- | --- | --- |
| H.3d.1 Pitch and Ratio | `d1883502e6076c8395cb875e9e8f2e1f3a39de18` | Project-owned `Pitch` and `Ratio` values |
| H.3d.2 exact numeric comparison | `1949a42565ab5d5ecf3a31e2c5301bba8ef40d67` | Exact mixed Rational/binary64 `Ratio::numeric_cmp()` |
| H.3d.3 Tuning Definition | `1bc21fb3a890089beec8ddc12d05dcb39955b98f` | `TuningDefinition` and exclusive `TuningScale` forms |
| H.3d.4 Tempo Map Definition | `69162a59f78fd0d49a67e9560c4db997f861f18e` | `TempoMapDefinition` and ordered authored `TempoChange` values |
| H.3d.5 Time and Duration Review | `96819efe0f06d176b5f1cb58fa6bb28c65e2b807` | Existing time types and duration policy reviewed |

The Model API remains under `functone_project::model`, with the established
re-export policy. Project Pitch/Tuning/Tempo types are independent of Runtime
types. Tuning and Tempo Map IDs remain external definition-map keys; tempo
definitions do not store sample rate. Runtime and DSP source files were not
changed by H.3d.1–H.3d.6.

## Value and equality contracts

- `Pitch` stores `Degree(i64)` or `Hertz(FiniteF64)`. It preserves all signed
  degrees and finite Hertz bit patterns; positivity and musical meaning are
  semantic checks.
- `Ratio` stores `Rational` or `FiniteF64` without converting the authored
  variant. `numeric_cmp()` compares all combinations exactly, while Model
  Equality and Hash continue to preserve variant and underlying value.
  Numeric equality therefore does not imply Model Equality; signed zero also
  compares numerically equal while its Real bit patterns remain distinct.
- `TuningDefinition` and `TuningScale` retain metadata, selected scale form,
  Ratio variants, and array order. Equal divisions are not expanded. Named
  definitions use `Debug`, `Clone`, `PartialEq`, and `Eq` without `Hash`;
  `TuningScale` has the same value traits without `Copy`/`Hash`.
- `TempoMapDefinition` retains its Rational base BPM and the authored
  `TempoChange` order, duplicates, redundant entries, and non-positive values.
  It does not sort, resolve, or convert changes. It has no `Hash`; the small
  `TempoChange` value is `Copy` and `Hash` through its Rational fields.
- `TimePosition` stores absolute Frame `i64`, Seconds `Rational`, or Beat
  `TempoMapId` plus `Rational`. `TimeRange` stores independent half-open
  endpoints; range order and coordinate compatibility remain semantic
  checks. Neither type has `Hash`/ordering APIs or performs conversion.
- `Rational` and `FiniteF64` preserve their existing structural invariants:
  normalized valid Rational values and finite binary64 values only. Invalid
  musical values and unresolved typed IDs remain representable where the
  Project Model contract allows them.

No unintended `Default`, `Ord`, `PartialOrd`, conversion, or persistent-hash
API was added. Ratio comparison uses sign/zero classification, finite-f64 bit
decomposition, an at-most-117-bit `u128` product, effective bit-length
comparison before shifting, and bounded exact integer comparison. It uses no
floating-point approximation, allocation, or data-representation change.

## Integration test and fixture

`tests/musical_foundations.rs` exercises the public API across Pitch, mixed
Rational/Real Ratios, Tuning definitions, Tempo Map definitions, unresolved
Tempo Map references, Project defaults/settings, and Time Ranges. It confirms
that mathematically equal cross-variant Ratios remain unequal as Model values
and that zero/negative BPM, out-of-order/duplicate changes, non-positive
Tuning values, an invalid ratio list, unresolved references, and reversed
TimeRange endpoints remain stored without resolution or normalization.

The existing Python generator recreated all 10,000 Ratio reference cases.
The regenerated CSV was byte-for-byte identical to the committed fixture:

```text
SHA-256 before: 39e08d5774a1f94ecbba3675dab32fad8b1ce7eeb2c02e66021cf2b22dddc8ec
SHA-256 after:  39e08d5774a1f94ecbba3675dab32fad8b1ce7eeb2c02e66021cf2b22dddc8ec
```

Native Debug/Release and WASI Debug/Release each ran the fixture integration
test, which checks all 10,000 rows against `Ratio::numeric_cmp()`.

## Consolidated layout

[`H3D_MODEL_LAYOUT.md`](H3D_MODEL_LAYOUT.md) consolidates H.3d.1, .3 and .4
measurements and adds H.3d.6 measurements for `TimePosition` and `TimeRange`
on Native, `wasm32-wasip1`, and `wasm32-unknown-unknown`. It distinguishes
historical measurements from the new values, Native/WASI execution from
LLVM-IR constant inspection, and inline layout from heap-owned payloads. No
`repr`, fixed-layout assertion, or boxing change was introduced.

## Verification record

Toolchain: Rust/Cargo 1.85.1; Wasmtime 51.0.0. Commands and results:

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test -p functone-project` — 218 unit tests passed,
  3 ignored; all three one-test Integration Test binaries passed; 18 Rustdoc
  examples and 16 `compile_fail` examples passed.
- `nix develop -c cargo test -p functone-project --release` — same results.
- `nix develop -c cargo test --workspace` — passed.
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings` —
  passed.
- Native Ratio fixture checks in Debug and Release — one Integration Test,
  10,000 comparisons passed per run.
- WASI Debug/Release: the `functone_project` unit-test binary passed 218
  tests with 3 ignored; `musical_foundations`, `public_limits`, and
  `ratio_numeric_cmp_reference` each passed one test. All four binaries ran
  under Wasmtime 51.0.0 in each profile.
- `nix develop -c cargo check --target wasm32-unknown-unknown -p
  functone-project` — passed.
- `nix develop -c cargo tree -p functone-project -e normal` — only
  `functone-math` is a normal dependency.
- `git diff -- Cargo.toml Cargo.lock` — empty; dependency manifests and lock
  file are unchanged.
- `git diff --check` — passed.

The WASI test artifacts were built and run with the following commands
(replace `<test-binary>` with each of the four names reported above and its
Cargo-emitted hash):

```text
nix develop -c cargo test --target wasm32-wasip1 -p functone-project --no-run
wasmtime run target/wasm32-wasip1/debug/deps/<test-binary>-<hash>.wasm
nix develop -c cargo test --target wasm32-wasip1 -p functone-project --release --no-run
wasmtime run target/wasm32-wasip1/release/deps/<test-binary>-<hash>.wasm
```

The Ratio fixture was regenerated with
`python3 crates/functone-project/tests/generate_ratio_numeric_cmp_reference.py`;
the existing Rust Integration Test reads the checked-in CSV and does not
require Python during Cargo test runs. The three ignored unit tests remain
the existing H.2f performance/RSS measurements.

The H.3d.4 completion report's two Integration Test successes match the two
then-existing test binaries (`public_limits` and the Ratio fixture). The
H.3d.5 report recorded one Integration Test success without breaking out the
two separate binaries. Its count was therefore ambiguous/incomplete as a
total, even though it reported the Ratio fixture run. This review names each
binary and count explicitly; H.3d.6 adds the third integration binary.

## Boundaries and handoff

The agreed distinction remains: construction and Model Equality preserve
authored values; structural reading checks format shape; semantic validation
checks positivity, ordering, reference and context rules; resolution and
Runtime conversion are explicit later operations. H.3d does not implement
Tuning resolution, BPM lookup, beat-to-time conversion, semantic validation,
Reader, Serializer, JSON Schema, or Runtime lowering.

Remaining time orchestration questions include an unrounded Rational frame
coordinate API for composing fractional Placement with Performance Tempo Map
time before final rounding, and checked arithmetic/resource limits. These
remain open; H.3d completion does not resolve them.

The task brief's examples of later responsibilities differ from the current
`ROADMAP.md`. This completion follows the repository Roadmap: H.4 is Operation
Catalog; H.5 is Structural Validation and Project Reader; H.6 is Canonical
Serialization; H.7 is Semantic Validation and dependency analysis. M5.2 owns
Runtime lowering/orchestration. No milestone ownership was changed here.

The next H.3 step is **H.3e — Sequence Definitions, Events and Instances**.
Its Roadmap scope is the Sequence domain model; it remains unstarted. H.3d
completion does not mark H.3, H.3e–H.3i, or M5.1 complete.
