# H.3e Completion Review

## Scope

This review completes H.3e.6 and the H.3e Sequence Model work. H.3e adds
Project-owned sequence values and verifies their integration with the H.3d
Musical Foundations public API. It does not add a Project root, Reader,
Serializer, Validator, resolver, expansion engine, or Runtime conversion.

## Completed stages

| Stage | Result |
| --- | --- |
| H.3e.1 — Note Event | `NoteEvent` stores typed identity, Rational beat values, Project `Pitch`, and finite amplitude. |
| H.3e.2 — Sequence Instance and Transforms | `SequenceInstance` stores an external Sequence ID and direct transform values with format defaults. |
| H.3e.3 — Sequence Defaults | `SequenceDefaults` independently stores optional Tuning and Performance Tempo Map IDs. |
| H.3e.4 — Sequence Definition | `SequenceDefinition` owns explicit length, defaults, ordered Notes, and ordered Instances; its ID is an outer map key. |
| H.3e.5 — Hierarchy and Model Layout Review | Shared references, cycles, ID scopes, provenance sufficiency, and Native/WASM storage observations were reviewed. |
| H.3e.6 — Integration and Completion | A single external-style integration test composes the public H.3d and H.3e APIs. |

## Public model API

All four types are re-exported from `functone_project::model`:

| Type | Fields | Traits and inherent API |
| --- | --- | --- |
| `NoteEvent` | 6 | `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash`; no inherent methods |
| `SequenceInstance` | 9 | `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash`; `new(id, sequence)` and five `DEFAULT_*` constants |
| `SequenceDefaults` | 2 | `Debug`, `Clone`, `PartialEq`, `Eq`, `Default`; `is_empty()` |
| `SequenceDefinition` | 6 | `Debug`, `Clone`, `PartialEq`, `Eq`; `new(length)` |

The implementation retains typed IDs, direct public fields, ordered Vecs, and
representable semantic errors. It adds no public API in this completion step.
Sequence references are IDs, not owned definitions, so semantic cycles do not
create Rust ownership cycles. Cloning preserves persistent IDs and creates
independent owned strings and vectors.

## Project Format compatibility

The Model follows the existing Project Format field order and value rules.
Sequence length is explicit and does not clip or infer from events. Note and
Instance order is retained. Transform omissions map to the existing fixed
constants; `SequenceDefaults` and `ProjectDefaults` remain distinct. Model
Equality compares authored representation, while future Render Equality may
need to account for resolved transitive dependencies. Rust `Hash` on
`NoteEvent` and `SequenceInstance` is not a persistent content or render key.

Tuning, Tempo Map, TimePosition, and TimeRange remain separate Project values.
The integration test stores them through their public APIs and keeps the beat
TimeRange independent from Sequence length. It does not perform musical
resolution or time conversion. Existing JSON omission/null behavior,
diagnostic classification, defaults precedence, and hierarchy semantics are
unchanged. The test does not establish that JSON reading, canonical writing,
or semantic validation is implemented.

## Integration test

[`sequence_model_integration.rs`](../crates/functone-project/tests/sequence_model_integration.rs)
contains one public-API integration test. Its “Nested Sketch” has four
Sequence Definitions (`phrase`, `verse`, `chorus`, `song`), five authored
Notes, and four Instances. The phrase Definition is shared by Verse and
Chorus; it is stored once in the local ID-keyed map. It combines Degree and
Hertz pitches, Rational fractional values, two Tuning forms, and constant and
changing Tempo Maps. Defaults are retained independently at Project and
Sequence scope.

The test checks `C1`–`C24`: public construction, both Tuning Ratio variants,
Tempo Maps, all sequence value types, independent defaults and timeline
values, shared references, direct top-level Notes, authored order and
fractional coordinates, non-clipping length, independent transforms and
repeat values, typed references, clone/equality, independent edits, retained
semantic errors, unresolved references, unchanged unrelated definitions,
stable IDs, and retained array order.

The stored model remains at five Notes and four Instances. A future valid
expansion is expected to produce 17 Note occurrences (eight through Verse,
eight through Chorus, and the direct Song Note). That is explanatory
expectation only; this test does not expand or synthesize events.

The cloned invalid example retains negative Sequence length and Note duration,
finite negative Hertz, zero Repeat and Time Scale, and unresolved Sequence,
Tuning, and Tempo Map IDs. The source maps remain unchanged. These are Model
retention checks, not proof of semantic validity or validation behavior.

## Hierarchy and provenance

The H.3e.5 review found that a local `BTreeMap<SequenceId,
SequenceDefinition>` can represent simple, shared, multi-level, diamond,
self-referential, cyclic, dangling, and unused-definition cases without
recursive ownership. Note/Instance ID scopes and reference edits remain
independent. Defaults remain stored on each definition; only the selected
top-level Sequence's defaults participate in later context resolution.

Existing structured provenance coordinates—root and source Sequence IDs,
source Note Event ID, nested Instance ID path, and generated per-level Repeat
indices—are sufficient under the specified uniqueness, resolved-reference,
acyclicity, and resource-limit preconditions. Repeat indices are generated
during future expansion, not stored in the Project Model. Renderer/execution
context identity may be needed to distinguish separate render uses of one
root; that belongs to later integration and does not change Sequence values.
See [H3E_HIERARCHY_REVIEW.md](H3E_HIERARCHY_REVIEW.md).

## Memory layout and workload results

The H.3e.5 aggregate inline layout observations (size/alignment, bytes) are:

| Type | Native x86_64 | `wasm32-wasip1` | `wasm32-unknown-unknown` |
| --- | ---: | ---: | ---: |
| `NoteEvent` | 96/8 | 88/8 | 88/8 |
| `SequenceInstance` | 152/8 | 104/8 | 104/8 |
| `SequenceDefaults` | 48/8 | 24/4 | 24/4 |
| `SequenceDefinition` | 160/8 | 88/8 | 88/8 |

These are Rust 1.85.1 Release observations, not ABI guarantees. The existing
layout record distinguishes inline size, owned-storage estimates, and process
RSS. For one million Notes, the recorded median build times were 114.638 ms
Native and 169.657 ms in WASI; owned estimates were 104,000,160 B and
96,000,088 B. Peak process RSS was 126,972 KiB Native and 142,832 KiB for the
Wasmtime host process. WASI RSS includes Wasmtime/JIT and process memory. These
controlled workloads imply no format limit, Runtime limit, or performance
threshold. Details and W0–W4 results are in
[`H3E_MODEL_LAYOUT.md`](H3E_MODEL_LAYOUT.md).

## Validation results

Using the pinned Nix development environment (Rust/Cargo 1.85.1), formatting,
`cargo test -p functone-project`, `cargo test --workspace`, strict workspace
Clippy, the Wasmtime `wasm32-wasip1` project test run, and the
`wasm32-unknown-unknown` project check all succeeded. The project test run
reported 237 unit tests passed and 3 ignored; four integration tests passed;
22 normal Rustdoc examples and 16 compile-fail examples passed. The WASI run
executed 237 unit tests (3 ignored) and all four integration binaries, each
with one passing test, including the new Nested Sketch test. Cargo's WASI
target test command did not run Rustdoc tests; no WASI doctest success is
claimed. `cargo tree -p functone-project -e normal` contains only
`functone-math` as a normal dependency, and `git diff --check` succeeded.
The test run does not invoke the memory workload example.

## Deferred responsibilities

Later milestones remain responsible for the Project root and maps (H.3i),
Graph models (H.3g), Operation Catalog (H.4), structural reading (H.5),
canonical serialization (H.6), semantic validation/dependency checks (H.7),
and Schema generation (H.8), following the current ROADMAP. These include
duplicate-ID diagnostics, reference resolution and cycle checks, defaults
selection, Tuning frequency calculation, Tempo Map time conversion, Sequence
expansion and transform application, and provenance generation. Runtime
limits/lowering and Render Key/cache integration remain in later execution
work. H.3e does not complete H.3 or M5.1.

## Completion decision

H.3e.1–.6 and H.3e as a whole are complete after the required integration test
and verification succeed. H.3f–H.3i and later Project milestones remain
separate work. No H.3e completion result changes Project Format v1.
