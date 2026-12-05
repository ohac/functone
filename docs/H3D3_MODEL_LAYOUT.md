# H.3d.3 Tuning Model Layout Measurements

This document records `size_of / align_of` observations for the Project-owned
`TuningDefinition` and `TuningScale` and their existing numeric payload types.
Values are bytes. They are compiler/target observations, not a stable ABI,
Project Format, or persistent-hash guarantee. Inline layout excludes `String`
and `Vec` heap allocations, allocator metadata, fragmentation, and total RSS.

## Measurement conditions

- Rust 1.85.1 and Cargo 1.85.1, Release profile, default Rust enum layout,
  without `repr` attributes.
- Native execution target: `x86_64-unknown-linux-gnu`.
- WASI execution target: `wasm32-wasip1`, run with Wasmtime 51.0.0.
- `wasm32-unknown-unknown`: compile-time `size_of`/`align_of` constants were
  emitted into LLVM IR and decoded from the retained `LAYOUT_EXPORT` constant;
  this target was not executed in a browser.
- The temporary harness at `/tmp/functone-h3d1-layout` used the actual
  `functone-project` crate as a path dependency and reported
  `Pitch`, `Ratio`, `FiniteF64`, `Rational`, `TuningDefinition`, and
  `TuningScale`. It is outside the repository and not a workspace member or
  production dependency.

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
| `TuningDefinition` | 112/8 | 80/8 | 80/8 |
| `TuningScale` | 24/8 | 12/4 | 12/4 |
| `Pitch` | 16/8 | 16/8 | 16/8 |
| `Ratio` | 24/8 | 24/8 | 24/8 |
| `FiniteF64` | 8/8 | 8/8 | 8/8 |
| `Rational` | 16/8 | 16/8 | 16/8 |

Native and WASI values came from running the harness. Unknown-unknown values
came from the LLVM IR `LAYOUT_EXPORT` byte constant. The `TuningDefinition`
layout includes the inline representations of its two `Option<String>` fields,
`FiniteF64`, `i64`, `Ratio`, and `TuningScale`; it excludes string and ratio
vector allocations. `TuningScale` stores either a `u32` or the `Vec` header,
not the Vec elements. No size assertions, representation attributes, boxing,
interning, RSS measurements, or performance benchmarks were added. Layout
observations must not be relied on as a fixed contract.
