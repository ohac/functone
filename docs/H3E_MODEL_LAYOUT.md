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

H.3e.4–H.3e.6 will append their own measurements and conditions here.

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
