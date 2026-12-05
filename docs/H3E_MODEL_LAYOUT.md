# H.3e Project Model Layout Measurements

This document records inline `size_of / align_of` observations for Project
Sequence Model types as they are implemented. Values are bytes and are not a
stable ABI, serialization contract, or fixed-size guarantee. The observations
do not include heap-owned strings, Vec elements/capacity, allocator metadata,
or total memory use.

## H.3e.1 Note Event

### Measurement conditions

- Rust 1.85.1 and Cargo 1.85.1, Release profile, default layout without
  `repr` attributes.
- Native execution: `x86_64-unknown-linux-gnu`.
- WASI execution: `wasm32-wasip1`, run with Wasmtime 51.0.0.
- `wasm32-unknown-unknown`: `size_of` and `align_of` constants emitted into
  LLVM IR and read from the retained `LAYOUT_EXPORT` byte constant; no browser
  execution.
- A temporary harness at `/tmp/functone-h3e1-layout` used the actual
  `functone-project` crate as a path dependency and was kept outside the
  repository/workspace.

Commands:

```text
nix develop -c cargo run --manifest-path /tmp/functone-h3e1-layout/Cargo.toml --release --offline
nix develop -c cargo build --manifest-path /tmp/functone-h3e1-layout/Cargo.toml --target wasm32-wasip1 --release --offline
wasmtime run /tmp/functone-h3e1-layout/target/wasm32-wasip1/release/functone-h3e1-layout.wasm
nix develop -c cargo rustc --manifest-path /tmp/functone-h3e1-layout/Cargo.toml --target wasm32-unknown-unknown --release --offline -- --emit=llvm-ir
```

### Measurements

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
| --- | ---: | ---: | ---: |
| `NoteEvent` | 96/8 | 88/8 | 88/8 |
| `NoteEventId` | 24/8 | 12/4 | 12/4 |
| `Rational` | 16/8 | 16/8 | 16/8 |
| `Pitch` | 16/8 | 16/8 | 16/8 |
| `FiniteF64` | 8/8 | 8/8 | 8/8 |
| `Vec<NoteEvent>` | 24/8 | 12/4 | 12/4 |

Native values came from executing the Release harness. WASI values came from
executing the Release WASI binary under Wasmtime 51.0.0. The unknown-unknown
values were decoded from its LLVM IR `LAYOUT_EXPORT` bytes, not executed.
`NoteEvent` is 96 bytes on Native and 88 bytes on both 32-bit WASM targets;
this agrees with the design estimate. `Vec<NoteEvent>` is only the inline Vec
header, not the elements or allocated capacity. `NoteEventId`'s inline size
excludes its owned logical-ID text. No allocation, capacity, RSS, or
performance measurement was made. No layout assertion, representation
attribute, boxing, interning, or SoA change was introduced.

## H.3e.2 Sequence Instance

The same measurement harness was extended outside the repository to report
the actual Project `SequenceInstance`, its typed ID wrappers, `Option<String>`,
and `Vec<SequenceInstance>`. Conditions remained Rust/Cargo 1.85.1, Release,
default layout, with Native execution, Wasmtime execution for `wasm32-wasip1`,
and LLVM IR `LAYOUT_EXPORT` inspection for `wasm32-unknown-unknown`.

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
| --- | ---: | ---: | ---: |
| `SequenceInstance` | 152/8 | 104/8 | 104/8 |
| `SequenceInstanceId` | 24/8 | 12/4 | 12/4 |
| `SequenceId` | 24/8 | 12/4 | 12/4 |
| `Option<String>` | 24/8 | 12/4 | 12/4 |
| `Vec<SequenceInstance>` | 24/8 | 12/4 | 12/4 |

The Native and WASI measurements were obtained by running the Release harness;
the unknown-unknown values were decoded from emitted LLVM IR, not executed.
The `SequenceInstance` measurements match the design estimates. Its inline
size contains two typed-ID String headers and two `Option<String>` headers,
but excludes the logical ID text and metadata text. `Vec<SequenceInstance>`
is the Vec header only; it excludes element storage, capacity, allocator
metadata, and total heap/RSS. No layout assertions, representation
attributes, boxing, interning, SoA, capacity measurement, or benchmark were
added. These observations are not an ABI or persistent-format guarantee.

## H.3e.3 Sequence Defaults

The temporary harness used the actual Project `SequenceDefaults`, typed IDs,
`Option` wrappers, and existing `ProjectDefaults`. Conditions remained
Rust/Cargo 1.85.1, Release, default layout, with Native execution, Wasmtime
execution for `wasm32-wasip1`, and LLVM IR `LAYOUT_EXPORT` inspection for
`wasm32-unknown-unknown`.

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
| --- | ---: | ---: | ---: |
| `SequenceDefaults` | 48/8 | 24/4 | 24/4 |
| `TuningId` | 24/8 | 12/4 | 12/4 |
| `TempoMapId` | 24/8 | 12/4 | 12/4 |
| `Option<TuningId>` | 24/8 | 12/4 | 12/4 |
| `Option<TempoMapId>` | 24/8 | 12/4 | 12/4 |
| `ProjectDefaults` | 48/8 | 24/4 | 24/4 |

Native and WASI values were measured by running the Release harness. The
unknown-unknown values were decoded from its LLVM IR bytes and not executed.
In these compiler/target observations, `Option` adds no inline size to either
typed ID. `SequenceDefaults` matches its estimate and has the same measured
layout as `ProjectDefaults`, while remaining a distinct type by scope and API.
The inline ID headers exclude owned logical-ID text. No layout assertions,
representation attributes, boxing, interning, RSS, or benchmark were added;
the observed niche optimization and sizes are not guaranteed ABI.

The later stage sections below append their measurements and conditions.

## H.3e.4 Sequence Definition

The existing out-of-workspace harness at `/tmp/functone-h3e1-layout` was
extended to measure the actual Project `SequenceDefinition` and its requested
component/container types. Conditions remained Rust 1.85.1 and Cargo 1.85.1,
Release profile, default Rust layout, Native `x86_64-unknown-linux-gnu`,
`wasm32-wasip1` executed with Wasmtime 51.0.0, and
`wasm32-unknown-unknown` inspected through LLVM IR `LAYOUT_EXPORT` constants.
The first two targets were measured by running the harness; the last was not
executed.

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
| --- | ---: | ---: | ---: |
| `SequenceDefinition` | 160/8 | 88/8 | 88/8 |
| `Vec<SequenceDefinition>` | 24/8 | 12/4 | 12/4 |
| `SequenceDefaults` | 48/8 | 24/4 | 24/4 |
| `Option<String>` | 24/8 | 12/4 | 12/4 |
| `Rational` | 16/8 | 16/8 | 16/8 |
| `Vec<NoteEvent>` | 24/8 | 12/4 | 12/4 |
| `Vec<SequenceInstance>` | 24/8 | 12/4 | 12/4 |

Native and WASI values were Release execution measurements. The
unknown-unknown values came from the LLVM IR bytes, not browser execution.
`SequenceDefinition` matches the 160-byte Native and 88-byte 32-bit WASM
design estimates. These are inline size/alignment observations, not ABI
guarantees. A `Vec<T>` measurement is only its inline header; it excludes the
element allocation and its capacity. On Native, allocated Note and Instance
elements occupy 96 and 152 bytes each respectively, based on the H.3e.1 and
H.3e.2 measurements. A rough owned-storage estimate is therefore
`160 + 96 * notes.capacity() + 152 * instances.capacity()` plus the allocated
capacities of owned name, description, and logical-ID strings (including
references in defaults and child instances). On the 32-bit WASM targets, the
corresponding measured Note and Instance element sizes are 88 and 104 bytes.
Vec length and capacity are distinct; allocation headers, allocator metadata,
fragmentation, process RSS, and transitive allocator costs were not measured.
The referenced Sequence Definitions are not owned by an Instance, and Repeat
does not increase the Project Model's stored element count. No layout
assertion, `repr` attribute, boxing, interning, field reordering, or memory
optimization was introduced.

## H.3e.1–.4 aggregate layout

The individual sections above preserve each stage's measurement provenance.
This table indexes their inline `size_of / align_of` observations. Rust/Cargo
1.85.1 Release was used throughout; Native is `x86_64-unknown-linux-gnu`,
WASI is `wasm32-wasip1` executed under Wasmtime 51.0.0, and
`wasm32-unknown-unknown` values were read from LLVM IR constants rather than
executed.

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
| --- | ---: | ---: | ---: |
| `NoteEvent` | 96/8 | 88/8 | 88/8 |
| `SequenceInstance` | 152/8 | 104/8 | 104/8 |
| `SequenceDefaults` | 48/8 | 24/4 | 24/4 |
| `SequenceDefinition` | 160/8 | 88/8 | 88/8 |
| `NoteEventId` | 24/8 | 12/4 | 12/4 |
| `SequenceInstanceId` | 24/8 | 12/4 | 12/4 |
| `SequenceId` | 24/8 | 12/4 | 12/4 |
| `TuningId` | 24/8 | 12/4 | 12/4 |
| `TempoMapId` | 24/8 | 12/4 | 12/4 |
| `Option<TuningId>` | 24/8 | 12/4 | 12/4 |
| `Option<TempoMapId>` | 24/8 | 12/4 | 12/4 |
| `String` / `Option<String>` | 24/8 | 12/4 | 12/4 |
| `Rational` | 16/8 | 16/8 | 16/8 |
| `FiniteF64` | 8/8 | 8/8 | 8/8 |
| `Pitch` | 16/8 | 16/8 | 16/8 |
| `Vec<NoteEvent>` | 24/8 | 12/4 | 12/4 |
| `Vec<SequenceInstance>` | 24/8 | 12/4 | 12/4 |
| `Vec<SequenceDefinition>` | 24/8 | 12/4 | 12/4 |
| `ProjectDefaults` (comparison) | 48/8 | 24/4 | 24/4 |

ID wrapper values include only the inline `String` header; their owned logical
ID text is separately allocated. `Option<String>` and optional typed IDs
showed no inline size increase on these targets/compiler, but that is an
observed niche optimization, not an ABI guarantee. A Vec row is its header,
not its elements or allocation. `SequenceDefinition`'s inline layout includes
its metadata and ID headers, defaults, Rational length, and two Vec headers;
it excludes strings' backing buffers and vector element storage.

## H.3e.5 workload measurements

`crates/functone-project/examples/sequence_model_memory.rs` directly
constructs Project values with public APIs; it does not use JSON parsing. The
Release example was built once for Native and once for `wasm32-wasip1`. Each
W0–W4 run was then executed in a fresh process three times. The build-time
measurement starts before `SequenceDefinition::new`, so it includes Vec
preallocation, ID string generation/validation and ownership transfer,
Rational construction, and element pushes; it excludes Cargo compilation,
process startup, argument parsing, and output formatting. Workload length is
explicit: W0=1 beat, W1=20,000, W2=200,000, W3=2,000,000, W4=1 beat. This is
test setup, not an automatic length calculation.

Each ID is generated in an eight-byte `String::with_capacity(8)`, and the
actual backing String Capacity is counted before `TryFrom<String>` moves it
into the typed ID. The implementation of that public conversion validates
and moves the String without reallocating. All generated IDs have an observed
Capacity of 8 bytes. The shared `phrase01` target is separately owned by each
Instance. Metadata is None and defaults are empty. Vecs are preallocated to
the requested element count; the Example reports their actual Capacity. The
Owned Storage Estimate is inline Definition size + `notes.capacity() *
size_of::<NoteEvent>()` + `instances.capacity() *
size_of::<SequenceInstance>()` + measured backing String capacities.
Allocator headers, allocation rounding, fragmentation, and Map nodes are
excluded. The workload has no external Sequence Map, so there are no map keys
or referenced definitions in the estimate.

Native Peak RSS was measured on the already-built executable using GNU Time
1.10 at `/run/current-system/sw/bin/time`; Cargo is not part of the measured
process. WASI host Peak RSS was measured around `wasmtime run` with the same
GNU Time. WASI RSS includes Wasmtime/JIT/runtime/process memory and must not be
compared directly to the Model estimate or treated as allocator overhead.
Times and RSS below show median [minimum, maximum] across three runs.
Storage sizes are deterministic for these capacities and string allocations.

| Workload | Notes / capacity | Instances / capacity | Owned string bytes | Native estimate | Native build seconds | Native peak RSS KiB | WASI estimate | WASI build seconds | Wasmtime process peak RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| W0 | 0 / 0 | 0 / 0 | 0 | 160 B | 0.00000048 [0.00000024, 0.00000052] | 2188 [2188, 2188] | 88 B | 0.00000122 [0.00000104, 0.00000125] | 40832 [39868, 40988] |
| W1 | 10,000 / 10,000 | 0 / 0 | 80,000 | 1,040,160 B (0.99 MiB) | 0.001146 [0.001129, 0.001186] | 3132 [3132, 3132] | 960,088 B (0.92 MiB) | 0.001689 [0.001604, 0.001973] | 41548 [41484, 41576] |
| W2 | 100,000 / 100,000 | 0 / 0 | 800,000 | 10,400,160 B (9.92 MiB) | 0.011565 [0.011458, 0.011919] | 14460 [14460, 14460] | 9,600,088 B (9.16 MiB) | 0.017382 [0.017159, 0.017497] | 51452 [50892, 52132] |
| W3 | 1,000,000 / 1,000,000 | 0 / 0 | 8,000,000 | 104,000,160 B (99.18 MiB) | 0.114638 [0.113576, 0.116127] | 126972 [126780, 126972] | 96,000,088 B (91.55 MiB) | 0.169657 [0.169521, 0.171179] | 142832 [142516, 142844] |
| W4 | 0 / 0 | 10,000 / 10,000 | 160,000 | 1,680,160 B (1.60 MiB) | 0.001745 [0.001634, 0.001776] | 4092 [3900, 4092] | 1,200,088 B (1.14 MiB) | 0.001790 [0.001612, 0.001937] | 42368 [41976, 42600] |

W3 completed all three Native and all three WASI runs; no workload was
skipped. Native W0 Peak RSS is the process baseline for this executable. The
RSS difference from W0 is contextual only and is not a measurement of exact
Model heap usage. The estimates agree with the expected fixed-size formula;
the million-Note RSS includes process and allocator behavior beyond that
formula. No Project size limit or Runtime expansion limit is inferred from
these observations.

Repeat memory check: the test changes one stored Instance's repeat from 1 to
`u32::MAX` and verifies that Note count, Instance count, and both Vec
capacities are unchanged. One stored Instance continues to own only its typed
IDs and transform values. Explicitly copying one Note adds a measured 96-byte
Native Note element plus its owned ID string capacity; Repeat does not do so
in the Project Model. Any future expanded Runtime memory is a separate cost.

The measurements do not justify changing the current model. ID interning may
be worth evaluating if representative projects contain many repeated target
Sequence references, but it changes ownership and adds lookup/table costs.
Per-Note IDs are unique within a definition, so interning them has less
obvious value. Small-string/arena storage, SoA, Box, `Arc`, and a dedicated
allocator are not warranted without representative profiles. Preallocating
Vecs worked as specified in this controlled workload; a real Reader/editor
must choose its own capacity policy. None of these optimizations was
implemented.
