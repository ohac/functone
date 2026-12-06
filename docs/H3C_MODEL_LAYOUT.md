# H.3c Model Layout Measurements

This index consolidates the H.3c layout observations recorded during the
individual implementation steps. Values are `size_of / align_of` in bytes
unless marked as a Box payload size. They are observations for Rust 1.85.1,
not ABI, Project Format, serialization, or persistent-hash guarantees. Inline
layout does not include heap allocations, allocator metadata, fragmentation,
or total RSS.

## Measurement conditions and sources

- The H.3c.2 candidate study used the actual `functone-project` model types,
  Rust/Cargo 1.85.1, Release, default Rust enum layout, and no `repr`.
- Native results were executed on `x86_64-unknown-linux-gnu`.
- WASI results were executed for `wasm32-wasip1` with Wasmtime 51.0.0.
- `wasm32-unknown-unknown` results were obtained from compile-time layout
  constants in emitted LLVM IR; no browser execution was performed.
- The detailed candidate comparison and workload estimates remain in
  [`H3C2C_MEMORY_LAYOUT.md`](H3C2C_MEMORY_LAYOUT.md). H.3c.4 binding results
  and reproduction details remain in
  [`H3C4_BINDING_LAYOUT.md`](H3C4_BINDING_LAYOUT.md). H.3c.5a/5b measurements
  were recorded in [`DECISIONS.md`](DECISIONS.md).

The tables below transcribe previously recorded measurements. No layout was
remeasured as part of H.3c.5c.

## Recorded size and alignment

| Type | Native | wasm32-wasip1 | wasm32-unknown-unknown | Existing record |
|---|---:|---:|---:|---|
| `ParameterType` | 24/8 | 12/4 | 12/4 | H.3c.5b |
| `String` | 24/8 | 12/4 | 12/4 | H.3c.5b |
| `Option<String>` | 24/8 | 12/4 | 12/4 | H.3c.5b |
| `TypedLiteral` | 40/8 | 40/8 | 40/8 | H.3c.2c, 5a, 5b |
| `Option<TypedLiteral>` | 40/8 | 40/8 | 40/8 | H.3c.5a, 5b |
| `BuiltinValue` | 32/8 | 32/8 | 32/8 | H.3c.2c |
| `RawLiteral` | 24/8 | 12/4 | 12/4 | H.3c.2d, 4 |
| `LiteralValue` | 40/8 | 40/8 | 40/8 | H.3c.2d, 4 |
| `StaticBinding` | 40/8 | 40/8 | 40/8 | H.3c.4 |
| `AnalysisKind` | 1/1 | 1/1 | 1/1 | H.3c.3 |
| `AnalysisKindError` | 0/1 | 0/1 | 0/1 | H.3c.3 |
| `PortType` | 1/1 | 1/1 | 1/1 | H.3c.3 |
| `ParameterId` | 24/8 | 12/4 | 12/4 | H.3c.4 |
| `NodeId` | 24/8 | 12/4 | 12/4 | H.3c.4 |
| `OutputPortId` | 24/8 | 12/4 | 12/4 | H.3c.4 |
| `InputPortId` | 24/8 | 12/4 | 12/4 | H.3c.4 |
| `NodeOutputRef` | 48/8 | 24/4 | 24/4 | H.3c.4 |
| `NoteField` | 1/1 | 1/1 | 1/1 | H.3c.4 |
| `NoteFieldError` | 0/1 | 0/1 | 0/1 | H.3c.4 |
| `SignalBinding` | 48/8 | 40/8 | 40/8 | H.3c.4 |
| `ParameterConstraints` | 80/8 | 80/8 | 80/8 | H.3c.5a, 5b |
| `ParameterDefinition` | 216/8 | 168/8 | 168/8 | H.3c.5b |
| `Vec<FiniteF64>` | 24/8 | 12/4 | Not recorded | H.3c.2c |
| `Vec<i32>` | 24/8 | 12/4 | Not recorded | H.3c.2c |

`BuiltinValue` stores `ControlDefinition` and `TimeRange` behind Box, while
the other four Builtin variants remain direct. The H.3c.2c record reports the
boxed payload sizes as follows; these are payload sizes, not the inline size
of the Box pointer or a separately reported `size / align` pair:

| Box payload | Native payload bytes | wasm32-wasip1 payload bytes | wasm32-unknown-unknown |
|---|---:|---:|---|
| `ControlDefinition` | 48 | 32 | Not recorded |
| `TimeRange` | 80 | 64 | Not recorded |

## Not separately measured or not recorded

The reviewed H.3c measurement records do not provide standalone `size / align`
values for the following types. Their sizes are intentionally not inferred
from variant payloads, field types, or pointer widths:

- Primitive types and helpers: `bool`, `i32`, `u32`, `i64`, `u64`, `f64`,
  `usize`, `FiniteF64`, `Rational`, `LogicalId`, `Box<FiniteF64>`.
- Type vocabulary: `EnumChoices`, `BuiltinType`, and their error types.
- Time and simple Builtin values: `TimePosition`, `TimeRange` as a type,
  `SamplerRange`, `SamplerLoop`, `SinePartial`, `CompressorKnee`.
- Control values: `ControlDefinition` as an inline type, `ControlCurve`,
  `ControlPoint<i64>`, `ControlPoint<Rational>`, and `ControlInterpolation`.
- Other ID newtypes not listed in the recorded H.3c.4 table, plus
  `RawLiteralRef` and additional `Option`/`Box` wrappers.

H.3c.2c workload notes estimate the storage of vectors of Control Points and
Samples for illustrative workloads; those estimates are not a standalone
cross-target size/alignment table. No new Box, arena, interning, or layout
optimization is implied by this consolidated record.

# H.3f.5 follow-up

The Asset and Control ownership/layout review extends these historical H.3c
measurements without replacing them. See [H3F5_MODEL_LAYOUT.md](H3F5_MODEL_LAYOUT.md)
for current Rust 1.85.1 Native/WASI measurements and the H.3c comparison.
