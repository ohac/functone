# H.3d.4 Tempo Model Layout Measurements

This document records `size_of / align_of` observations for the Project-owned
`TempoMapDefinition` and `TempoChange`, with H.3d's related types as
comparators. Values are bytes. They are compiler/target observations, not a
stable ABI, Project Format, or persistent-hash guarantee. Inline layout
excludes `String` and `Vec` heap allocations, allocator metadata,
fragmentation, and total RSS.

## Measurement conditions

- Rust 1.85.1 and Cargo 1.85.1, Release profile, default Rust enum/struct
  layout, without `repr` attributes.
- Native execution target: `x86_64-unknown-linux-gnu`.
- WASI execution target: `wasm32-wasip1`, run with Wasmtime 51.0.0.
- `wasm32-unknown-unknown`: compile-time `size_of`/`align_of` constants were
  emitted into LLVM IR and decoded from the retained `LAYOUT_EXPORT` constant;
  this target was not executed in a browser.
- The existing temporary harness at `/tmp/functone-h3d1-layout` was extended
  to use the actual `functone-project` crate and report `TempoMapDefinition`
  and `TempoChange`, alongside `Pitch`, `Ratio`, `FiniteF64`, `Rational`, and
  the H.3d.3 tuning types. It remains outside the repository and is not a
  workspace member or production dependency.

Commands:

```text
nix develop -c cargo run --manifest-path /tmp/functone-h3d1-layout/Cargo.toml --release --offline
nix develop -c cargo build --manifest-path /tmp/functone-h3d1-layout/Cargo.toml --target wasm32-wasip1 --release --offline
wasmtime run /tmp/functone-h3d1-layout/target/wasm32-wasip1/release/functone-h3d1-layout.wasm
nix develop -c cargo rustc --manifest-path /tmp/functone-h3d1-layout/Cargo.toml --target wasm32-unknown-unknown --release --offline -- --emit=llvm-ir
```

## Measurements

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
|---|---:|---:|---:|
| `TempoMapDefinition` | 88/8 | 56/8 | 56/8 |
| `TempoChange` | 32/8 | 32/8 | 32/8 |
| `Rational` | 16/8 | 16/8 | 16/8 |
| `Pitch` | 16/8 | 16/8 | 16/8 |
| `Ratio` | 24/8 | 24/8 | 24/8 |
| `TuningDefinition` | 112/8 | 80/8 | 80/8 |
| `TuningScale` | 24/8 | 12/4 | 12/4 |

Native and WASI values came from running the harness. Unknown-unknown values
came from the LLVM IR `LAYOUT_EXPORT` byte constant. `TempoMapDefinition`
includes the inline representations of its two `Option<String>` fields, one
`Rational`, and the `Vec` header; it excludes string bytes and change elements.
`TempoChange` consists of its two inline `Rational` values. No size assertions,
representation attributes, boxing, interning, RSS measurements, or performance
benchmarks were added. Layout observations must not be relied on as a fixed
contract.
