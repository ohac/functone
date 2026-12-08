# H.3g Graph Model Layout and Measurement Plan

## 1. Scope and Baseline

This document records the measurement architecture foundation H.3g.8b.1.
Its baseline is commit `b067f6f2cfad71e79f1dc74833f4c6c9cd42d010` on `main`.
The implementation is limited to the measurement-only package, smoke checks,
and design documentation. It does not implement a Counting Allocator,
candidate model types, a workload generator, measurement runner, or layout
optimization.

H.3g.8a completed the boundary and ownership review in
[`H3G_BOUNDARY_REVIEW.md`](H3G_BOUNDARY_REVIEW.md). The stages are:

| Stage | Name | Status |
|---|---|---|
| H.3g.8a | Boundary and Ownership Review | Complete |
| H.3g.8b | Measurement Design and Harness | In progress |
| H.3g.8c | Comparative Measurements | Not started |
| H.3g.8d | Layout Evaluation and Decision | Not started |
| H.3g.8e | Implementation and Completion | Not started |

H.3g.8b is split into six substages:

| Stage | Name | Responsibility | Status after this change |
|---|---|---|---|
| 8b.1 | Measurement Architecture | Package, lint boundary and execution structure | Complete |
| 8b.2 | Counting Allocator | Counting rules, allocator implementation and checks | Steps 1–2 complete; Step 3 pending |
| 8b.3 | Candidate Models | Candidate A–C and layouts | Not started |
| 8b.4 | Workload Generator | Shared deterministic workloads and equivalence | Not started |
| 8b.5 | Measurement Runner | Intervals, statistics and output | Not started |
| 8b.6 | Harness Verification | Native/WASI integrated verification | Not started |

## 2. H.3g.8 Measurement Plan — MH-D01–MH-D32

| ID | Decision | Status and application |
|---|---|---|
| MH-D01 | Split H.3g.8 into 8a–8e | Adopted; stages are listed above. |
| MH-D02 | Review Model boundary before measurement | Complete in 8a. |
| MH-D03 | Use current all-inline Model as baseline | Adopted. |
| MH-D04 | Compare Renderer-only Box and all-Variant Box | Candidate B and C remain for later comparison. |
| MH-D05 | Add large-field Box only with evidence | No extra candidate selected. |
| MH-D06 | Prefer measurement-only candidate types | Adopted as first comparison approach; candidate types not yet implemented. |
| MH-D07 | Change Production only after 8d agreement | Adopted. |
| MH-D08 | Record `size_of` and `align_of` | Planned for later measurement. |
| MH-D09 | Distinguish Live, Peak, cumulative requested bytes | Required design axis; exact accounting is for 8b.2/8b.5. |
| MH-D10 | Count alloc/realloc/dealloc | Planned; not implemented. |
| MH-D11 | Primary timing: Construct/Clone/Drop | Planned for 8b.5/8c. |
| MH-D12 | Supplementary timing: Equality/Traversal | Planned, selection remains open. |
| MH-D13 | Measure Native and WASI | Adopted target plan. |
| MH-D14 | Compile-check unknown-unknown | Adopted; package library check is performed in 8b.1. |
| MH-D15 | Use Release for performance timing | Adopted plan; current smoke runs only verify executable startup. |
| MH-D16 | Repeated runs, median and spread | Planned; counts/statistics not selected here. |
| MH-D17 | Counting Allocator as first candidate | Candidate only; implementation pending F-H3G8A-01. |
| MH-D18 | Separate instrumentation from timing | Adopted design constraint. |
| MH-D19 | Vary Node-kind ratio, binding density and scale | Workload axes, combinations not selected. |
| MH-D20 | Preserve a reproducible harness | Adopted. |
| MH-D21 | Keep large measurements out of normal tests | Adopted; current tests remain smoke-sized. |
| MH-D22 | Store report and raw CSV or JSON | Planned; exact schema is for 8b.5. |
| MH-D23 | Decide using memory, performance and API together | Adopted for 8d. |
| MH-D24 | Preserve Model contracts | BC01–BC20 remain invariants. |
| MH-D25 | State public API effects | Required; candidate effects are in H3G_BOUNDARY_REVIEW.md. |
| MH-D26 | Remeasure final Production types | Planned for 8e. |
| MH-D27 | Keep detailed report in this document | Adopted. |
| MH-D28 | Verify and commit each substage | Adopted. |
| MH-D29 | Complete H.3g.8 only after 8e review | Adopted. |
| MH-D30 | Do not start H.3g.9 early | Adopted. |
| MH-D31 | Detailed measurement document | `H3G_MODEL_LAYOUT.md`. |
| MH-D32 | Comparative measurement boundary | Do not perform the main measurements before H.3g.8c. |

Correction: the preceding 8b.1 record incorrectly said D31 and D32 were
unspecified. They are supplied decisions and are recorded above; no other
decision content changed.

## 3. H.3g.8b.1 Measurement Architecture

The measurement package is `functone-model-layout-measure` at
`tools/model-layout-measure`. It is a private, non-publishable Workspace
member. It depends on `functone-project` in one direction. The common library
contains only Safe Rust and uses the public GraphDefinition API for an
architecture smoke check. Separate `measure-time` and `measure-memory`
binaries share that library.

The time binary forbids unsafe code. The memory binary denies unsafe code and
forbids unsafe operations inside unsafe functions; its root contains no
unsafe implementation. A future 8b.2 allocator module may be considered as a
narrow `#[allow(unsafe_code)]` submodule, subject to code review and explicit
safety reasoning. No Allocator is registered in 8b.1.

The smoke output confirms mode selection and empty public Graph construction;
`measurement=not_implemented` is the expected status. Running these programs
is not a measurement or evidence about a Target's allocator behavior.

## 4. Workspace and Package Configuration — MA-D01–MA-D28

| ID | Decision | Status and application |
|---|---|---|
| MA-D01 | Package name | `functone-model-layout-measure`. |
| MA-D02 | Location | `tools/model-layout-measure`. |
| MA-D03 | Workspace registration | Added as a member. |
| MA-D04 | Default members | Explicitly lists the existing seven members only. |
| MA-D05 | Publish | `publish = false`. |
| MA-D06 | Package metadata | Version, edition, license and rust-version inherit from Workspace. |
| MA-D07 | Dependency | Path dependency on `functone-project`. |
| MA-D08 | Dependency direction | Measurement package depends on Production; no reverse edge. |
| MA-D09 | External dependencies | None added. |
| MA-D10 | Cargo.lock | Only the new local package entry and its `functone-project` dependency were added. |
| MA-D11 | Workspace lint | Existing Workspace lint unchanged. |
| MA-D12 | Package unsafe lint | `unsafe_code = "deny"`. |
| MA-D13 | Common library | Crate-level forbid for unsafe code and unsafe operations in unsafe functions. |
| MA-D14 | Time binary | Crate-level forbid for both unsafe lints. |
| MA-D15 | Memory binary | Crate-level deny unsafe code, forbid unsafe operations in unsafe functions. |
| MA-D16 | Unsafe exception | Only a possible 8b.2 allocator submodule; not added now. |
| MA-D17 | Unsafe operations | Future implementation requires explicit unsafe blocks and safety comments/rationale. |
| MA-D18 | Executables | Two independent binaries. |
| MA-D19 | Global Allocator | Not registered. |
| MA-D20 | Common API | Minimal MeasurementMode and architecture smoke function. |
| MA-D21 | CLI output | Fixed three-line smoke output. |
| MA-D22 | Native/WASI | Both binaries run in Debug and Release. |
| MA-D23 | unknown-unknown | Common library compile check. |
| MA-D24 | Lint behavior | Temporary Cargo compile probes performed; details in Section 7. |
| MA-D25 | F-H3G8A-01 | Package/lint architecture decided; allocator implementation remains open. |
| MA-D26 | Test baseline | Resolved: 44 registered Integration tests, 43 pass and 1 ignored. |
| MA-D27 | Measurement report | `H3G_MODEL_LAYOUT.md` created. |
| MA-D28 | Completion scope | Architecture only; no allocator or measurement implementation. |

## 5. Workspace and Package Configuration

The Workspace now has eight members. `default-members` names the original
seven Production members, so root default commands continue to omit the
measurement package; `--workspace` and explicit `-p` commands include it as
requested. Cargo metadata confirms the eight member IDs, seven default member
IDs, package targets, inherited metadata and dependency edge.

The new package Cargo manifest does not inherit Workspace lint settings. It
defines the required unsafe lints locally so the Workspace-wide
`unsafe_code = "forbid"` is unchanged and Production crates keep their current
lint configuration. The package normal dependency tree is:

```text
functone-model-layout-measure
└── functone-project
    └── functone-math
```

No external crate was added. Cargo.lock contains one new local package stanza
with `functone-project`; existing registry versions/checksums and
`flake.lock` are unchanged. CI already runs `cargo test --workspace` and
`cargo clippy --workspace --all-targets`, so the package smoke tests and lint
are included there. Existing CLI checks select `functone-cli` explicitly and
remain targeted. The Nix flake has no Cargo package source filter and was not
changed. No full Nix package build is defined or was run.

## 6. Executables and Architecture Smoke Check

`MeasurementMode` is a package-local enum with exactly `Time` and `Memory`;
`as_str()` returns `time` and `memory`. It has no parser, Default, or
serialization support.

`architecture_smoke_check()` constructs `functone_project::model::GraphDefinition::new()`
and checks absent name/description and empty parameter, input, node and output
maps. It uses only the public API. It does not validate a Project or measure
size, time, or memory.

Both binaries invoke this function and the matching mode. Success prints:

```text
mode=time|memory
architecture_smoke=ok
measurement=not_implemented
```

Failure prints the mode and `architecture_smoke=failed` to stderr and returns
a non-zero exit status. There is no argument parser, measurement loop,
allocator registration, timing, allocation count, or result file output.

The two library tests assert exact distinct mode tags and that the Graph
smoke check returns true. The binary targets have no measurement tests.

## 7. unsafe Lint Boundary and Compile Probes

Production unsafe settings remain unchanged: workspace
`unsafe_code = "forbid"` in root `Cargo.toml`, and
`#![forbid(unsafe_code)]` in the `functone-project` crate root. The measurement
package's manifest sets `unsafe_code = "deny"` and
`unsafe_op_in_unsafe_fn = "deny"`. Its common library and time binary use
crate-level `forbid` for both. The memory binary uses crate-level `deny` for
unsafe code and `forbid` for unsafe operations in unsafe functions.

A temporary Cargo probe outside the repository used Rust/Cargo 1.85.1 and
`cargo check --offline`; it added no repository files or dependencies:

| Probe | Result |
|---|---|
| `forbid(unsafe_code)` with unsafe declaration | Failed as expected. |
| Lower-level `allow(unsafe_code)` below `forbid` | Failed with E0453 (`allow(unsafe_code) incompatible with previous forbid`) and unsafe usage diagnostic. |
| Cargo manifest `deny(unsafe_code)` with an explicitly allowed submodule containing an unsafe block | Passed. |
| `unsafe_op_in_unsafe_fn = deny` with raw pointer dereference not in an unsafe block | Failed with E0133. |
| Same operation in explicit unsafe block within the allowed submodule | Passed. |

The probe confirms lint-level composition for the proposed boundary. It does
not verify an allocator's soundness, count accuracy, or Native/WASI support.
No `allow(unsafe_code)` attribute is present in the repository. The future
8b.2 pattern to assess is:

```rust,ignore
#[allow(unsafe_code)]
#[path = "support/counting_allocator.rs"]
mod counting_allocator;
```

This is a design example, not current source. Keep unsafe operations explicit
and justify each operation in the allocator implementation. The memory
binary's crate-level `deny` is overridable in a child module by design; review
must ensure an exception is attached only to the allocator module. No custom
lint or source scanner was added.

## 8. Verification Baseline and Integration Count Reconciliation

The current baseline is the source at H.3g.8a's completion commit; the
`55b93d1..b067f6f` diff contains Markdown changes only. It includes no Rust
source, test, manifest, or dependency change. Native and WASI
`cargo test -p functone-project --tests -- --list` enumerate the same
Integration targets and tests:

| Integration target | Registered | Passed | Ignored |
|---|---:|---:|---:|
| `asset_control_model_integration` | 1 | 1 | 0 |
| `graph_definition` | 8 | 8 | 0 |
| `graph_port_definitions` | 3 | 3 | 0 |
| `model_layout_measurements` | 1 | 0 | 1 |
| `musical_foundations` | 1 | 1 | 0 |
| `node_definition_enum` | 4 | 4 | 0 |
| `node_definitions` | 6 | 6 | 0 |
| `parameter_definition_contract` | 1 | 1 | 0 |
| `primitive_input_binding` | 4 | 4 | 0 |
| `public_limits` | 1 | 1 | 0 |
| `ratio_numeric_cmp_reference` | 1 | 1 | 0 |
| `sequence_model_integration` | 1 | 1 | 0 |
| `sequence_renderer_definition` | 7 | 7 | 0 |
| `voice_definition` | 5 | 5 | 0 |
| **Total Integration** | **44** | **43** | **1** |

The H.3g.7 report's 43 passed value is correct. H.3g.8a's final report
mistakenly described the 44 registered total as passed while also mentioning
the ignored harness. The reconciliation is one ignored H.3f.5 measurement
test plus 43 passed tests; H.3g.8a changed Markdown only. Library Unit Tests
are a separate target: 267 registered, 264 passed and 3 ignored on both
Native and WASI. The manual Integration measurement remains ignored. These
functone-project counts are kept separate from measurement-package tests.

The test list is the evidence for target membership and names. `cargo test`
results establish executed pass/ignore counts; `--list` alone is not treated
as a pass result.

## 9. Native, WASI and unknown-unknown Verification

Pinned environment used: Rust 1.85.1, Cargo 1.85.1, Native
`x86_64-unknown-linux-gnu`, WASI `wasm32-wasip1`, Wasmtime 51.0.0, and
`wasm32-unknown-unknown` for library compilation. The root Nix environment was
used for package tests, builds and all Target runs. Read-only `nix develop`
version inspection hit the existing fetcher-lock read-only error during one
attempt; direct `rustc`, `cargo`, and `wasmtime` version commands confirmed the
same pinned versions. No environment, lock or credential settings were
changed.

Both binaries produced the exact expected output and exited successfully in
Native Debug and Release, and WASI Debug and Release under Wasmtime. In
particular, `measure-memory` at this point has no Counting Allocator. These
runs only verify executable startup and public Graph construction. The
measurement library also passed `cargo check` for `wasm32-unknown-unknown`;
the binaries are not expected to run on that target. WASI execution and
unknown-unknown compilation are different checks.

## 10. MA01–MA24 Coverage

| ID | Coverage and evidence |
|---|---|
| MA01 | Confirmed: Cargo metadata lists the new package as a Workspace member. |
| MA02 | Confirmed: all original seven members remain. |
| MA03 | Confirmed: `workspace_default_members` lists exactly those seven. |
| MA04 | Confirmed: manifest has `publish = false`; metadata reports non-publishable. |
| MA05 | Confirmed: version/edition/license/rust-version inherit; metadata resolves to Workspace values. |
| MA06 | Confirmed: normal dependency tree is package → `functone-project` → `functone-math`; no reverse edge. |
| MA07 | Confirmed: no new registry dependency in package manifest or lock diff. |
| MA08 | Confirmed: Cargo.lock adds only the local measurement package stanza and its Project dependency. |
| MA09 | Confirmed: workspace unsafe lint is unchanged. |
| MA10 | Confirmed: Production manifests and sources are unchanged; `functone-project` still inherits workspace lints and forbids unsafe at crate root. |
| MA11 | Confirmed: common lib has crate-level unsafe forbids; source contains no unsafe block. |
| MA12 | Confirmed: time binary has crate-level forbids. |
| MA13 | Confirmed: memory binary root denies unsafe code and forbids unsafe operations in unsafe functions; no exception currently exists. |
| MA14 | Confirmed: manifest deny plus probe verifies ordinary unsafe rejection; unsafe-op probe verifies explicit block requirement. |
| MA15 | Confirmed: Cargo metadata has separate `measure-time` and `measure-memory` bin targets. |
| MA16 | Confirmed: source search and review show no global allocator registration. |
| MA17 | Tested: unit test asserts `time`, `memory`, and unequal modes. |
| MA18 | Tested: smoke function constructs public GraphDefinition and checks six initial-state properties. |
| MA19 | Tested: Native package library tests pass (2). |
| MA20 | Executed: both Native binaries in Debug and Release print the contract output and exit 0. |
| MA21 | Tested: WASI package tests pass (2 library tests; binaries have zero unit tests). |
| MA22 | Executed: both WASI binaries in Debug and Release print the contract output and exit 0. |
| MA23 | Checked: measurement package library compiles for wasm32-unknown-unknown. |
| MA24 | Confirmed: only two smoke-sized unit tests; existing large measurement remains ignored and was not run. |

The lint probes establish Cargo lint composition only; they do not establish
allocator correctness. The Target runs do not establish allocation counting.

## 11. Findings

### F-H3G8A-01 — Open, architecture decided; allocator verification pending

The measurement package boundary is now established as a Workspace member
that depends on Production in one direction. Workspace/default-member behavior
and the lint boundary are implemented. The memory executable is prepared to
allow a narrowly scoped future module-level exception while retaining
`unsafe_op_in_unsafe_fn = forbid`; the temporary compile probe confirms the
lint-level composition. No unsafe exception has been added to repository
source.

Safe synthetic Allocation Accounting has since been implemented in H.3g.8b.2
Step 1. The Counting Allocator adapter, GlobalAlloc registration, System
delegation, Native/WASI real-allocation counting and allocator safety
verification remain unimplemented. Therefore F-H3G8A-01 remains **Open —
architecture decided; adapter implementation and verification pending**,
assigned to H.3g.8b.2 Steps 2–3. Do not claim that the Finding is resolved by
synthetic accounting, smoke runs or compile probes.

No new blocking Finding was found. The previous Integration count discrepancy
is reconciled in Section 8, not left as an open count question.

## 12. H.3g.8b.2 Step 2 Handoff

Safe accounting is implemented in Step 1. The remaining Adapter step must
decide and verify:

* allocator-hook placement and registration in `measure-memory` only;
* System delegation and ordering relative to accounting updates;
* conversion from `Layout` sizes to `u64`, including zero-size preconditions;
* real allocation events observed by the accounting API;
* avoiding allocator-internal recursive allocation;
* safety justification for each explicit unsafe block;
* Native/WASI behavior and interaction with the harness.

The allocator-independent accounting rules and interval implementation are
recorded in Section 15. The later runner must still define how its snapshots
map to Baseline, Retained, Residual and cumulative requested bytes.

Resolve F-H3G8A-01 only after the allocator implementation and Native/WASI
counting checks are complete. Candidate models and measurement protocol remain
for 8b.3–8b.5.

## 13. Later H.3g.8 Sections

* Allocation Accounting: implemented in H.3g.8b.2 Step 1; Adapter and
  Native/WASI event verification remain in Steps 2–3.
* Candidate Models: H.3g.8b.3.
* Workload Specification: H.3g.8b.4.
* Measurement Protocol: H.3g.8b.5.
* Harness Verification: H.3g.8b.6.
* Comparative Results: H.3g.8c.
* Layout Decision: H.3g.8d.
* Production Remeasurement and completion: H.3g.8e.

These are stage responsibilities, not completed sections or current
measurement results.

## 14. H.3g.8b.1 Completion

H.3g.8b.1 is complete. The standalone package, explicit default-member
preservation, Safe Rust common library, separate time/memory executables,
smoke API, lint composition probes, Native/WASI execution, and
unknown-unknown library check are recorded. No Production Model, Runtime,
existing test, external dependency, unsafe implementation, allocator,
candidate model, workload generator, or measurement was added at that stage.
H.3g.8b.1 remains complete; current H.3g.8b.2 Step 1 status is recorded in
Section 15.

## 15. H.3g.8b.2 Step 1 — Safe Allocation Accounting

### CA-D01–CA-D34 decisions

| ID | Decision | Step 1 status |
|---|---|---|
| CA-D01 | Split Accounting, Adapter and Native/WASI Verification | Adopted; Step 1 only is complete. |
| CA-D02 | Keep accounting independent and Safe Rust | Implemented in `allocation_accounting.rs`. |
| CA-D03 | Put allocator implementation in the memory-measurement path | Adapter remains Step 2. |
| CA-D04 | Prefer delegation to System | Unverified; Step 2. |
| CA-D05 | Use `u64` counters and byte sizes | Implemented. |
| CA-D06 | Prefer `AtomicU64` shared counters | Implemented and compiled on requested targets. |
| CA-D07 | Measure on one thread | Exact interval/snapshot contract documented; synthetic counter concurrency tested on Native. |
| CA-D08 | Relaxed numeric atomics unless stronger ordering is needed | Relaxed counters; active/error flags use Acquire/Release. |
| CA-D09 | Do not promise coherent concurrent snapshots | Documented in API. |
| CA-D10 | Distinguish four successful operations | Implemented. |
| CA-D11 | Count failures by operation | Implemented for alloc, alloc_zeroed and realloc. |
| CA-D12 | Sum successful requested sizes | Implemented, including realloc new sizes. |
| CA-D13 | Sum logical released sizes | Implemented, including realloc old sizes. |
| CA-D14 | Successful realloc requests new and releases old | Implemented with checked counters and one checked Live update. |
| CA-D15 | Failed realloc leaves Live unchanged | Implemented. |
| CA-D16 | Maintain Live from accounting initialization | Implemented; interval boundaries do not reset it. |
| CA-D17 | Track Peak for each active interval | Implemented. |
| CA-D18 | Return heap-free Snapshot values | Implemented. |
| CA-D19 | Derive interval values by cumulative differences | Implemented with checked subtraction. |
| CA-D20 | Represent Live delta exactly as signed | Implemented with `i128`. |
| CA-D21 | Forbid overlapping or nested intervals | Implemented with an atomic active claim and single-thread boundary contract. |
| CA-D22 | Detect overflow and invalidate accounting | Implemented with checked atomic updates. |
| CA-D23 | Detect underflow and invalidate accounting | Implemented for dealloc and realloc grow/shrink/same-size. |
| CA-D24 | Keep a sticky error flag | Implemented; no public clear/reset API. |
| CA-D25 | Do not panic in event accounting | Event paths contain no panic, unwrap or expect. |
| CA-D26 | Do not allocate in event accounting | Fixed-size atomics/closures only; no heap-owning values. |
| CA-D27 | Register Global Allocator only for measure-memory | Not implemented; Step 2. |
| CA-D28 | Verify state transitions without actual allocation | Implemented in unit tests. |
| CA-D29 | Verify real operations using fixed Layout and standard containers | Not implemented; Step 3. |
| CA-D30 | Do not require an actual OOM test | Adopted. |
| CA-D31 | Keep allocator self-test out of normal Test Harness | No allocator self-test or global registration was added. |
| CA-D32 | Check Native/WASI Debug and Release | Accounting tests passed in all four configurations. |
| CA-D33 | Resolve F-H3G8A-01 only after integration confirmation | Still Open pending Steps 2–3. |
| CA-D34 | Do not perform main measurements before H.3g.8c | No measurement was run. |

Step 2/3 design remains distinct: the System adapter, registration, Layout
conversion, actual allocations and Native/WASI counting are not implemented
or verified by synthetic accounting tests.

### API and state

The new [`allocation_accounting.rs`](../tools/model-layout-measure/src/allocation_accounting.rs)
module is exposed by the measurement library. Public types are
`AllocationAccounting`, `AllocationSnapshot`, `AllocationInterval`,
`AllocationIntervalToken<'a>`, and `AccountingError`.

`AllocationAccounting::new()` is `const` and initializes seven event counters,
two cumulative byte counters, Live Bytes, interval Peak, interval-active state
and sticky-error state to zero/false. `Default` delegates to `new()`. The
accounting state itself is not Clone or Copy. Its fields are private; there is
no reset, arbitrary counter mutation, or sticky-error clear API.

`AllocationSnapshot` is a Copy value with all counters and status fields.
`snapshot()` only reads state and does not mutate it. Its
`interval_peak_live_bytes` is the last interval Peak (initially zero), not a
lifetime Peak.

`AllocationInterval` uses private fields and read-only getters to preserve the
invariant `peak_live_bytes >= baseline_live_bytes`. It reports event/failure
deltas, requested/released bytes, baseline/final Live and Peak.
`net_live_change()` converts both endpoints to `i128` before subtraction;
`peak_increase()` subtracts only after validated construction.
`AccountingError` is a Copy, heap-free enum with `IntervalAlreadyActive`,
`AccountingInvalid` and `InconsistentSnapshot`.

### Event accounting rules

| Event | Counter | Requested bytes | Released bytes | Live update |
|---|---|---:|---:|---:|
| alloc success | alloc +1 | +size | 0 | checked +size |
| alloc_zeroed success | zeroed +1 only | +size | 0 | checked +size |
| realloc success | realloc +1 only | +new size | +old size | checked `live - old + new` |
| dealloc | dealloc +1 | 0 | +size | checked -size |
| failed alloc/zeroed/realloc | matching failure +1 | 0 | 0 | unchanged |

Requested bytes count successful requested sizes. Released bytes are logical
release accounting, not physical allocator traffic. A synthetic size of zero
counts its event but adds zero bytes; this does not authorize passing a
zero-sized Layout to a future GlobalAlloc adapter. Failed requests do not
contribute byte totals. The public event API is
`record_alloc_success`/`record_alloc_failure`,
`record_alloc_zeroed_success`/`record_alloc_zeroed_failure`,
`record_realloc_success`/`record_realloc_failure`, and `record_dealloc`.

Successful allocation and realloc events use checked atomic updates. Realloc
validates old-size subtraction even when it grows or retains the same size.
Each successful Live `fetch_update` captures the resulting Live value and
feeds it to `fetch_max`; it does not reload a potentially later concurrent
Live value for Peak accounting. Peak starts at interval baseline, never
decreases during an interval, and is untouched by inactive events. Starting a
new interval replaces only Peak; cumulative counters and Live are continuous.

### Atomic ordering and interval lifecycle

Numeric counters and Live use `fetch_update` with `Ordering::Relaxed`. Peak
uses Relaxed `fetch_max`. `interval_active` uses AcqRel/Acquire for the
false-to-true claim and Release when cleared; readers use Acquire. The sticky
error flag uses Release stores and Acquire loads. These orderings make
individual operations race-free and publish control flags; they do not make
separate numeric fields a transaction. Concurrent event increments are not
lost, but exact snapshots and interval boundaries require events to be idle.
Concurrent snapshot coherence and concurrent interval Peak semantics are not
guaranteed.

`begin_interval()` rejects sticky-invalid state, atomically claims the single
active slot, reads a baseline Snapshot, checks
`cumulative_requested - cumulative_released == live`, and initializes Peak
to baseline Live. A failed start releases only its own claim. An already-active
error does not set the sticky flag or alter the existing interval.

The non-Clone, non-Copy token borrows its originating Accounting instance and
stores the baseline Snapshot. `finish(self)` validates the end snapshot,
checked cumulative deltas, Peak against both endpoints, and equality between
requested-minus-released bytes and signed Live change. It consumes the token
and clears active state on success or error. Dropping an unfinished token
cancels the interval by clearing only the active marker; counters, Live, Peak
and sticky error are not reset. Token ownership prevents double finish and
cross-instance finish. `mem::forget` is outside the active-release guarantee.

Every counter increment and Live arithmetic operation uses checked arithmetic.
Overflow or underflow leaves the affected Atomic unchanged, sets the sticky
error, and stops subsequent event accounting. Earlier field updates in that
event may remain; rollback is not attempted. Later snapshots are diagnostic
values only, new intervals are rejected, and an already active token returns
`AccountingInvalid` while releasing its active claim. A future adapter must
continue delegating allocator operations regardless of accounting error.

Event methods use no heap-owning value, formatting, logging, panic path,
`unwrap`/`expect`, unsafe, lock, or dynamic error message. This is a source
review of synthetic accounting, not a runtime proof about a future allocator
hook.

### CA01–CA24 coverage

Coverage refers to assertions in `allocation_accounting.rs` unit tests. These
tests invoke synthetic events and do not allocate through a Global Allocator.

| ID | Coverage and evidence |
|---|---|
| CA01 | Tested: `initial_state_and_default_are_zeroed` checks every initial field and Default. |
| CA02 | Tested: `requested_event_sequence_has_exact_counts_live_and_peak` checks alloc count, bytes and Live/Peak after each event. |
| CA03 | Tested: event-sequence and `realloc_shrink_same_size_and_zero_sized_synthetic_events_are_counted` assertions check separate zeroed count. |
| CA04 | Tested: `allocation_failures_only_increment_their_own_counters` checks alloc failure and unchanged byte/live totals. |
| CA05 | Tested: same failure test checks zeroed failure. |
| CA06 | Tested: event sequence checks realloc growth; `realloc_new_size_overflow_after_old_size_check_invalidates_state` checks overflow handling. |
| CA07 | Tested: event sequence and realloc-shape test check shrink and Live decrease. |
| CA08 | Tested: realloc-shape test checks same-size count and unchanged Live/Peak. |
| CA09 | Tested: event sequence and failure test check failed realloc leaves Live unchanged. |
| CA10 | Tested: event sequence checks dealloc and final balance. |
| CA11 | Tested: event sequence checks multiple live events after each transition. |
| CA12 | Tested: event sequence and baseline test assert requested/released totals. |
| CA13 | Tested: baseline and `cumulative_and_snapshot_inconsistency_is_rejected_and_sticky` check consistency and rejection. |
| CA14 | Tested: event sequence asserts Peak after each increase. |
| CA15 | Tested: sequence and negative-delta test verify release does not lower interval Peak. |
| CA16 | Tested: `interval_can_report_negative_live_delta_and_peak_resets_per_interval` checks next baseline and Peak initialization. |
| CA17 | Tested: `interval_uses_continuous_live_baseline_and_reports_positive_delta` confirms pre-interval Live remains. |
| CA18 | Tested: interval tests assert cumulative counter and byte differences. |
| CA19 | Tested: negative-delta and clone-like tests assert -1000; `signed_difference_handles_u64_values_without_overflow` covers the u64 boundary. |
| CA20 | Tested: overlap/restart, cancellation, empty interval and independent instances are asserted by `interval_rejects_overlap_and_can_restart_after_finish`, `dropping_token_cancels_without_resetting_counters_or_live`, and `empty_interval_and_independent_accounting_instances_work`. |
| CA21 | Tested: `overflow_in_each_counter_family_is_sticky_and_never_wraps` injects maximum counter, cumulative-byte and Live values. |
| CA22 | Tested: `dealloc_and_realloc_underflow_are_sticky_for_all_old_size_shapes` covers dealloc and realloc grow/shrink/same-size old-size underflow. |
| CA23 | Tested: overflow/underflow and sticky-error assertions verify the error remains set and later events stop. |
| CA24 | Tested: `sticky_error_stops_later_events_and_rejects_new_or_active_intervals`, snapshot inconsistency and peak inconsistency tests verify rejection and Active release. |

The Native-only `concurrent_event_updates_do_not_lose_atomic_counter_increments`
test checks event counters after all workers finish. It does not test
concurrent snapshots or exact concurrent Peak behavior. This is not an
allocator self-test and does not invoke the Global Allocator.

### MH-D31/32 correction and target verification

MH-D31 specifies this detailed report; MH-D32 defers main comparative
measurements until H.3g.8c. The previous 8b.1 text incorrectly said D31/D32
were unprovided; that statement is corrected in Section 2.

Rust/Cargo 1.85.1 and Wasmtime 51.0.0 were used. Accounting tests passed on
Native `x86_64-unknown-linux-gnu` in Debug and Release, and WASI
`wasm32-wasip1` in Debug and Release. The library check passed for
`wasm32-unknown-unknown`. These checks confirm AtomicU64 compilation and
synthetic accounting test execution, not a registered allocator or real
allocation counting. No size, allocation, timing, RSS or Graph measurement
was performed.

Commands were `cargo test -p functone-model-layout-measure --locked` and the
same with `--release`; for WASI, both Debug and Release used
`cargo --config 'target.wasm32-wasip1.runner=["wasmtime","run"]' test -p
functone-model-layout-measure --target wasm32-wasip1 --locked` with `--release`
for the latter. Native ran 23 library tests in each profile, including the
Native-only concurrent counter test. WASI ran 22 library tests in each profile;
the Native-only thread test is cfg-excluded. Each profile had zero binary,
integration or doc tests. The unknown-unknown check was
`cargo check -p functone-model-layout-measure --lib --target
wasm32-unknown-unknown --locked`.

### Step 1 status at completion

H.3g.8b.2 Step 1 completed before the adapter work recorded below. At that
point Steps 2 and 3 were unstarted, no allocator was registered, and the
existing smoke binaries were unchanged. This historical Step 1 record is
preserved; the current status is in Section 16.

## 16. H.3g.8b.2 Step 2 — Global Allocator Adapter

### Scope and decisions

Step 2 connects the Safe Rust accounting state to a global allocator only in
the `measure-memory` binary. `measure-time`, the common library, Production
crates, and the Workspace unsafe lint remain unchanged. Fixed-Layout and
container-based counting verification belongs to Step 3; no OOM test or
comparative measurement was performed here.

The adapter decisions AD-D01–AD-D24 are applied as follows:

| ID | Decision | Step 2 record |
|---|---|---|
| AD-D01 | Implementation location | `src/bin/support/counting_allocator.rs`. |
| AD-D02 | State owner | `CountingAllocator` owns one `AllocationAccounting`. |
| AD-D03 | Initialization | `const fn new()`. |
| AD-D04 | Access | `accounting()` returns a shared borrow. |
| AD-D05 | Global Allocator | Static registration is inside the adapter module. |
| AD-D06 | Unsafe exception | `allow(unsafe_code)` is limited to the adapter submodule. |
| AD-D07 | Delegate | Direct calls to `std::alloc::System`. |
| AD-D08 | alloc order | Delegate once, then record success/failure. |
| AD-D09 | alloc_zeroed order | Delegate once, then record the separate zeroed event. |
| AD-D10 | realloc order | Delegate once, then record success/failure. |
| AD-D11 | dealloc order | Record the logical free, then delegate once. |
| AD-D12 | Size conversion | `usize as u64`; compile-time assertion requires `usize::BITS <= 64`. |
| AD-D13 | Pointer | Return the exact pointer from `System`. |
| AD-D14 | Layout | Forward unchanged; no layout rewriting. |
| AD-D15 | Accounting error | Do not alter or stop the underlying allocator operation. |
| AD-D16 | Custom memory management | None; storage is wholly managed by `System`. |
| AD-D17 | Safety reasoning | Each unsafe operation and the unsafe impl has a SAFETY comment. |
| AD-D18 | Recursion | No global allocation API is called from the adapter/accounting path. |
| AD-D19 | Time binary | Unchanged; no allocator registration. |
| AD-D20 | Safe accounting | Step 1 API and implementation are unchanged. |
| AD-D21 | Basic health | Check sticky status, cumulative/live consistency and an empty interval. |
| AD-D22 | Smoke output | Existing three-line success output is preserved. |
| AD-D23 | Detailed real counting | Deferred to Step 3. |
| AD-D24 | Finding | F-H3G8A-01 remains Open pending detailed verification. |

### Implementation and safety boundary

`CountingAllocator` is in the `measure-memory` binary's private support
module. Its const static owns the accounting instance. The binary includes
the module with `#[allow(unsafe_code)]`; its crate root still has
`#![deny(unsafe_code)]` and `#![forbid(unsafe_op_in_unsafe_fn)]`. The common
library and `measure-time` continue to forbid unsafe. Workspace and
Production lint settings were not changed. There is no custom `Send`/`Sync`
implementation; the allocator's state is Atomic-only.

The `unsafe impl GlobalAlloc` forwards all storage operations to `System`
exactly once with original arguments. Its SAFETY comment records that the
wrapper preserves pointer/Layout contracts, uses thread-safe atomics, never
touches user memory, and its accounting path does not unwind. Each unsafe
System call has a local SAFETY comment:

The API review used the pinned Rust 1.85.1 contracts for
[`GlobalAlloc`](https://doc.rust-lang.org/1.85.1/std/alloc/trait.GlobalAlloc.html)
and [`System`](https://doc.rust-lang.org/1.85.1/std/alloc/struct.System.html).
The pinned compiler built and ran the adapter on both configured targets.
Those docs require non-zero allocation/reallocation sizes and valid pointer/
Layout pairs, describe the old-pointer ownership transfer on successful
reallocation, and prohibit unwinding from allocator callbacks. The `System`
API is called directly rather than the global `std::alloc` convenience
functions, avoiding recursion through this registration.

| Operation | Adapter order | Safety and accounting behavior |
|---|---|---|
| `alloc` | `System.alloc(layout)`, then record | Caller supplies non-zero valid Layout; forward unchanged. Null increments only alloc failure; non-null records the successful Layout size. Return the same pointer. |
| `alloc_zeroed` | `System.alloc_zeroed(layout)`, then record | Caller supplies non-zero valid Layout; System performs zeroing. Uses the independent zeroed counter and returns the same pointer. |
| `realloc` | `System.realloc(ptr, layout, new_size)`, then record | Caller supplies this allocator's live pointer, original Layout and valid non-zero new size. On success, never access old pointer and record old/new logical sizes. On null, leave old allocation accounting unchanged except the failed counter. |
| `dealloc` | Record, then `System.dealloc(ptr, layout)` | Caller supplies a live pointer from this allocator and its original Layout. Both are forwarded unchanged. System deallocation is not skipped if accounting has become invalid. |

This ordering records logical events, not the exact physical instant at which
System changes storage. In particular, a successful `realloc` may have
released or reused storage before its accounting update. Concurrent allocator
calls remain memory-safe through `System` and atomics, but the separate
counters and interval Peak are not a linearizable whole-event transaction.
Exact comparison measurements still require the documented single-measuring
thread and no concurrent allocation events.

The supported pointer widths are at most 64 bits; the compile-time assertion
makes the `usize` to `u64` byte conversion lossless for the configured
`x86_64-unknown-linux-gnu` and `wasm32-wasip1` targets. The adapter neither
constructs nor modifies a `Layout`.

### Recursion and accounting errors

The adapter calls `System` methods directly. It does not call
`std::alloc::{alloc, alloc_zeroed, realloc, dealloc}`, which would route
through the registered global allocator. Accounting uses only the Step 1
Atomic and checked-arithmetic paths: no formatting, logging, heap values,
locks, or panic-producing operations. `System` owns allocation, alignment,
zeroing, reallocation and deallocation; this module adds no pointer tracking,
headers, pool, or memory management.

If accounting overflows or underflows, Step 1 sets its sticky error and stops
updating counters. The adapter still performs every `System` call and
preserves its return pointer. A failed System request records the corresponding
failure event, and a failed realloc does not release the old block. An invalid
accounting snapshot invalidates measurement output, not allocation behavior.

### measure-memory health check

After the existing public Graph architecture smoke check, `measure-memory`
checks that the current snapshot is not sticky-invalid and that cumulative
requested minus released bytes equals Live Bytes. It starts and finishes an
empty interval, then verifies all interval event/byte deltas are zero,
baseline equals final Live, Peak equals baseline, and both derived deltas are
zero. The interval contains no output, formatting, argument parsing or
intentional allocation. Output occurs after it. The binary checks accounting
consistency again after output because standard output may allocate. This
does not promise process-exit cleanup or measure allocator behavior.

Success output remains:

```text
mode=memory
architecture_smoke=ok
measurement=not_implemented
```

`measure-time` retains its matching `mode=time` output and does not include
the adapter module or Global Allocator registration.

### Test baseline reconciliation

Before the adapter, `cargo test -p functone-model-layout-measure -- --list`
registered 23 Native library Unit Tests: 21 Allocation Accounting tests and
two architecture tests. Of these, one Accounting test is Native-only
multi-thread coverage. WASI registers and runs 22 library Unit Tests because
that thread test is `cfg`-excluded. Both targets have zero Binary Unit,
Integration, Doctest, and ignored tests. Thus the prior “23 passed / 22
passed” values were totals, not 23 new Accounting tests. Step 2 adds no test
functions; the Accounting suite remains unchanged.

### CA25–CA32 and AD01–AD16 coverage

`Source` means code inspection; `Build` means compiled; `Run` means the
registered binary completed its basic smoke. A smoke run does not establish
that every operation was exercised or that the byte counts are exact.

| Contract | Evidence and limit |
|---|---|
| CA25 | Source shows direct `System.alloc`; Native/WASI binary smoke starts successfully. No isolated fixed-Layout operation asserted yet. |
| CA26 | Source shows direct `System.alloc_zeroed` and distinct zeroed counter. Actual zeroed request/content is Step 3. |
| CA27 | Source shows direct `System.realloc`, success/failure accounting and unchanged result pointer. Growth/shrink/content checks are Step 3. |
| CA28 | Source shows accounting before direct `System.dealloc`; registered smoke completes. Exact deallocation counts are Step 3. |
| CA29 | Synthetic failure paths are covered by Step 1 tests; adapter null-return paths are source-reviewed, not induced. |
| CA30 | Targeted Clippy and workspace lint compile the module; source confirms the sole module `allow`. This is lint/build evidence, not a formal proof of unsafe soundness. |
| CA31 | Source call graph has only `System` plus atomic/check arithmetic; smoke exercises process startup. No recursion instrumentation was added. |
| CA32 | `measure-time.rs` unchanged and builds/runs in both targets/profiles; allocator module is included only by `measure-memory.rs`. |
| AD01–AD04 | Source: owned accounting field, const constructor, borrowed accessor and module-local static. |
| AD05–AD06 | Source: one Global Allocator static in the memory-only support module; output pointer is passed through. |
| AD07–AD09 | Source: zeroed event is separate; realloc updates only after System success and does not use old pointer afterwards. Failure records only the failure event. |
| AD10 | Source confirms dealloc accounting precedes System delegation. |
| AD11–AD12 | Step 1 sticky behavior stops counters; adapter has no conditional that skips System calls. |
| AD13–AD14 | Source review and Clippy: no custom pointer operation, heap value, logging, panic, or lock in adapter/accounting paths. |
| AD15 | Native/WASI Debug/Release run and empty interval assertions in the binary succeeded. |
| AD16 | Native/WASI Debug/Release output matches the established three-line smoke contract. |

CA33–CA40 remain for Step 3: actual fixed-Layout allocation/zeroing,
reallocation content preservation, deallocation and baseline return, and
standard-container behavior. This step did not run OOM tests, detailed
allocation verification, size measurements, timing, RSS or Graph workloads.

### Verification environment and results

Toolchain: Rust/Cargo 1.85.1, Wasmtime 51.0.0; Native
`x86_64-unknown-linux-gnu`, WASI `wasm32-wasip1`, portable library check
`wasm32-unknown-unknown`.

| Verification | Result |
|---|---|
| Native measure-memory and measure-time, Debug and Release | All four runs exit 0; exact success output preserved. |
| WASI measure-memory and measure-time, Debug and Release via Wasmtime | All four runs exit 0; exact success output preserved. |
| Measurement package Unit Tests | Native Debug/Release 23 passed; WASI Debug/Release 22 passed; zero ignored. No Binary, Integration or Doctests. |
| `functone-project` Native | Unit 264 passed/3 ignored; Integration 43 passed/1 ignored; normal Doctest 28; compile_fail 25. |
| `functone-project` WASI | Unit 264 passed/3 ignored; Integration 43 passed/1 ignored. |
| `wasm32-unknown-unknown` library checks | Production project and measurement common library checks passed. The allocator binary was not run on this target. |
| Workspace fmt, tests and strict Clippy | Passed. Existing ignored Measurement Harness was not run. |

The current `functone-project` normal dependency remains `functone-math`.
The measurement package normal dependency remains the local
`functone-project` path dependency. No manifest, lockfile, Production,
Runtime, existing test, Workspace lint, Nix, or flake file changed.

### Finding and handoff

F-H3G8A-01 remains **Open — allocator adapter implemented; detailed
allocation verification pending**. The architecture/lint boundary and
adapter are implemented, but direct real allocation event values, allocator
failure behavior, and clone/drop baseline recovery have not been verified.
No new Finding blocks this step.

H.3g.8b.2 Step 3 owns CA33–CA40, fixed Layout checks, zero initialization,
realloc content preservation, deallocation/baseline recovery, Box/Vec/String/
BTreeMap paths, a separate Self-test CLI, and Native/WASI detailed allocation
verification. Keep the time binary uninstrumented and do not require a real
OOM test. F-H3G8A-01 may be resolved only after that verification and its
safety review succeed. H.3g.8b.3–8b.6 and later stages remain outside this
step.

H.3g.8b.2 Step 2 is complete. Step 3 remains unstarted; H.3g.8b.2, H.3g.8b,
H.3g.8c–8e, H.3g.9 and H.3g overall remain incomplete.
