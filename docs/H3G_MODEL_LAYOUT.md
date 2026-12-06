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
| 8b.2 | Counting Allocator | Counting rules, allocator implementation and checks | Not started |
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
| MH-D31 | N/A | No additional MH-D31 was approved; the plan has MH-D01–MH-D30. |
| MH-D32 | N/A | No additional MH-D32 was approved; the plan has MH-D01–MH-D30. |

The task named MH-D01–MH-D32 but supplied decisions only through MH-D30. The
two absent IDs are explicitly recorded as unprovided, not silently assigned
new design content.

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

Counting Allocator, GlobalAlloc registration, System delegation, Native/WASI
counting, allocation accounting and safety verification remain unimplemented.
Therefore F-H3G8A-01 remains **Open — architecture decided; allocator
implementation and verification pending**, assigned to H.3g.8b.2. Do not
claim that the Finding is resolved by smoke runs or compile probes.

No new blocking Finding was found. The previous Integration count discrepancy
is reconciled in Section 8, not left as an open count question.

## 12. H.3g.8b.2 Handoff

The next stage must decide and verify:

* exact allocator module and registration location;
* delegation allocator (including System support) on Native and WASI;
* alloc/alloc_zeroed/realloc/dealloc event and failure rules;
* cumulative requested bytes, continuously tracked Live Bytes, interval Peak,
  snapshots, Baseline/Retained/Residual definitions;
* overflow/underflow and atomic operations;
* avoiding allocator-internal recursive allocation;
* realloc failure preserving the old allocation/accounting;
* safety justification for each explicit unsafe block;
* how pre-measurement allocations and Clone source liveness are accounted;
* a real allocation that proves the counters observe events;
* keeping the allocator out of `measure-time`.

Resolve F-H3G8A-01 only after the allocator implementation and Native/WASI
counting checks are complete. Candidate models and measurement protocol remain
for 8b.3–8b.5.

## 13. Later H.3g.8 Sections

* Allocation Accounting: H.3g.8b.2.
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
candidate model, workload generator, or measurement was added. H.3g.8b.2 is
the next stage; H.3g.8b as a whole and H.3g.8 remain incomplete.
