# H.3d.1 Pitch and Ratio Model Layout Measurements

This document records `size_of / align_of` observations for the H.3d.1
Project-owned `Pitch` and `Ratio` enums and their existing numeric payload
types. Values are bytes. They are compiler/target observations, not a stable
ABI, Project Format, serialization, or persistent-hash guarantee. Inline
layout excludes payload heap allocations, allocator metadata, fragmentation,
and total RSS.

## Measurement conditions

- Rust 1.85.1 and Cargo 1.85.1, Release profile, default Rust enum layout,
  without `repr` attributes.
- Native execution target: `x86_64-unknown-linux-gnu`.
- WASI execution target: `wasm32-wasip1`, run with Wasmtime 51.0.0.
- `wasm32-unknown-unknown`: compile-time `size_of`/`align_of` constants were
  emitted into LLVM IR and decoded from the retained `LAYOUT_EXPORT` constant;
  this target was not executed in a browser.
- The temporary measurement harness at `/tmp/functone-h3d1-layout` used the
  actual `functone-project` crate as a path dependency. It was kept outside
  the repository and is not a workspace member or production dependency.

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
| `Pitch` | 16/8 | 16/8 | 16/8 |
| `Ratio` | 24/8 | 24/8 | 24/8 |
| `FiniteF64` | 8/8 | 8/8 | 8/8 |
| `Rational` | 16/8 | 16/8 | 16/8 |

Native and WASI values came from running the harness. The unknown-unknown
values came from the LLVM IR `LAYOUT_EXPORT` byte constant. No size assertions
or representation attributes were added. The enum layout reflects the
payloads and compiler-selected discriminant representation; it must not be
relied on as a fixed contract.

`Pitch` and `Ratio` directly store their payloads as designed. No boxing,
interning, RSS measurement, allocation counting, or performance benchmark was
performed or implied by these layout observations.
