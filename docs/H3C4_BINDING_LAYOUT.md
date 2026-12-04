# H.3c.4 Binding Model Layout Measurements

This records `size_of` / `align_of` observations for the H.3c.4 reference and
binding types. Measurements used the real `functone-project` and
`functone-math` types, Rust 1.85.1, Cargo 1.85.1, and optimized Release builds.
Native was `x86_64-unknown-linux-gnu`; WASI was `wasm32-wasip1`, executed with
Wasmtime 51.0.0. `wasm32-unknown-unknown` values were read from LLVM IR layout
constants; no browser execution was performed. No explicit `repr` was used.

The temporary harness was kept outside the repository at
`/tmp/functone-binding-final-layout` and used the repository's
`crates/functone-project` as a path dependency. Native and WASI measurements
were executed. For `wasm32-unknown-unknown`, the harness emitted LLVM IR and
the `H3C4_LAYOUT` static encoded the compile-time size/alignment pairs.

| Type | Native size / align | wasm32-wasip1 size / align | wasm32-unknown-unknown size / align |
| --- | ---: | ---: | ---: |
| `NodeId` | 24 / 8 | 12 / 4 | 12 / 4 |
| `OutputPortId` | 24 / 8 | 12 / 4 | 12 / 4 |
| `InputPortId` | 24 / 8 | 12 / 4 | 12 / 4 |
| `ParameterId` | 24 / 8 | 12 / 4 | 12 / 4 |
| `NodeOutputRef` | 48 / 8 | 24 / 4 | 24 / 4 |
| `NoteField` | 1 / 1 | 1 / 1 | 1 / 1 |
| `NoteFieldError` | 0 / 1 | 0 / 1 | 0 / 1 |
| `TypedLiteral` | 40 / 8 | 40 / 8 | 40 / 8 |
| `RawLiteral` | 24 / 8 | 12 / 4 | 12 / 4 |
| `LiteralValue` | 40 / 8 | 40 / 8 | 40 / 8 |
| `StaticBinding` | 40 / 8 | 40 / 8 | 40 / 8 |
| `SignalBinding` | 48 / 8 | 40 / 8 | 40 / 8 |

The `SignalBinding` measurements fall within the pre-measurement estimates of
48–56 bytes Native and 40–48 bytes for wasm32. Every previously measured
H.3c.4a/4b type retained its prior size and alignment. The directly stored
`NodeOutputRef` is the largest `SignalBinding` payload in these layouts;
`Constant` stores the 40-byte `StaticBinding` on all three targets.

These values exclude heap storage owned by `String`, `Vec`, `Box`, or the
`RawLiteral` arena. They are compiler/target observations, not ABI, format,
or persistent-hash guarantees. No fixed-size assertions or representation
attributes were added. RSS, allocation counts, and performance were not
measured.
