# H.3d Musical Foundations Model Layout Measurements

This document consolidates existing H.3d measurements and adds the H.3d.6
measurements for `TimePosition` and `TimeRange`. Values are
`size_of / align_of` in bytes. They are compiler/target observations, not a
stable ABI, Project Format, serialization, or persistent-hash guarantee.
Inline sizes exclude heap data owned by `String`, `Vec`, typed IDs and other
indirect payloads, as well as allocator metadata, fragmentation, and RSS.

## Measurement conditions

- Rust 1.85.1 and Cargo 1.85.1.
- Release profile, default Rust enum/struct layout, with no `repr` layout
  attributes.
- Native measurements execute on `x86_64-unknown-linux-gnu`.
- `wasm32-wasip1` measurements execute under Wasmtime 51.0.0.
- `wasm32-unknown-unknown` values come from compile-time
  `size_of`/`align_of` constants emitted into LLVM IR and decoded from the
  retained `LAYOUT_EXPORT` constant. This target is not executed in a
  browser.
- The temporary harness at `/tmp/functone-h3d1-layout` uses the actual
  `functone-project` crate by path. It is outside the repository and is not a
  workspace member or production dependency.

The H.3d.1, H.3d.3 and H.3d.4 values below are transcribed from their existing
measurement records. Only `TimePosition` and `TimeRange` were newly measured
for H.3d.6.

## Measurements

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` | Measurement record |
| --- | ---: | ---: | ---: | --- |
| `Rational` | 16/8 | 16/8 | 16/8 | H.3d.1 record |
| `FiniteF64` | 8/8 | 8/8 | 8/8 | H.3d.1 record |
| `Pitch` | 16/8 | 16/8 | 16/8 | H.3d.1 record |
| `Ratio` | 24/8 | 24/8 | 24/8 | H.3d.1 record |
| `TuningDefinition` | 112/8 | 80/8 | 80/8 | H.3d.3 record |
| `TuningScale` | 24/8 | 12/4 | 12/4 | H.3d.3 record |
| `TempoMapDefinition` | 88/8 | 56/8 | 56/8 | H.3d.4 record |
| `TempoChange` | 32/8 | 32/8 | 32/8 | H.3d.4 record |
| `TimePosition` | 40/8 | 32/8 | 32/8 | H.3d.6 new measurement |
| `TimeRange` | 80/8 | 64/8 | 64/8 | H.3d.6 new measurement |

The H.3d.6 Native and WASI values were obtained by executing the Release
harness. The unknown-unknown values were read from the LLVM IR byte array:

```text
TimePosition = 32 / 8
TimeRange    = 64 / 8
```

The new measurement commands were:

```text
nix develop -c cargo run --manifest-path /tmp/functone-h3d1-layout/Cargo.toml --release --offline
nix develop -c cargo build --manifest-path /tmp/functone-h3d1-layout/Cargo.toml --target wasm32-wasip1 --release --offline
wasmtime run /tmp/functone-h3d1-layout/target/wasm32-wasip1/release/functone-h3d1-layout.wasm
nix develop -c cargo rustc --manifest-path /tmp/functone-h3d1-layout/Cargo.toml --target wasm32-unknown-unknown --release --offline -- --emit=llvm-ir
```

`TimePosition` contains a tagged coordinate. Its Beat variant stores a typed
`TempoMapId`, whose string allocation is not part of the inline measurement.
`TimeRange` contains two inline `TimePosition` values; its measurement agrees
with the previously recorded boxed `TimeRange` payload size in
`H3C_MODEL_LAYOUT.md` (80 Native and 64 WASI bytes). The other aggregate
types also contain inline `String` and/or `Vec` headers but not their owned
text or elements.

## Existing detailed records

- [`H3D1_MODEL_LAYOUT.md`](H3D1_MODEL_LAYOUT.md): `Pitch`, `Ratio`,
  `FiniteF64`, and `Rational`.
- [`H3D3_MODEL_LAYOUT.md`](H3D3_MODEL_LAYOUT.md): Tuning definitions and
  H.3d.1 numeric comparators.
- [`H3D4_MODEL_LAYOUT.md`](H3D4_MODEL_LAYOUT.md): Tempo Map definitions and
  related H.3d types.
- [`H3C_MODEL_LAYOUT.md`](H3C_MODEL_LAYOUT.md): the boxed TimeRange payload
  comparator and H.3c values.

No fixed-size assertions, `repr` attributes, boxing changes, interning, RSS
measurement, or benchmark were added. Layout may vary with compiler,
architecture, or target configuration.
