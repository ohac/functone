# H.3c.2c Typed Literal Memory Layout Study

This note records the Step 1 investigation and the Step 2 measurement of the
implemented `TypedLiteral` and `BuiltinValue`. The layouts are observations for
the recorded compiler and targets, not stable ABI or Project Format guarantees.

## Step 1 setup

- Rust 1.85.1 / Cargo 1.85.1, Release profile, default Rust enum layout
  (no `repr` attribute).
- Host: `x86_64-unknown-linux-gnu`, x86_64, 64-bit pointers, Linux on an
  AMD Ryzen 9 5900X.
- WASI: `wasm32-wasip1`, 32-bit pointers, executed with Wasmtime 51.0.0.
- `wasm32-unknown-unknown` candidate constants were emitted at compile time
  and inspected in LLVM IR; the module was not run in a browser.
- The temporary harness at `/tmp/functone-layout-study` used the actual
  `functone-project` model types as a path dependency. It defined all twenty
  TypedLiteral variants and all six BuiltinValue variants for each candidate.

Commands included:

```text
nix develop -c cargo run --manifest-path /tmp/functone-layout-study/Cargo.toml --target x86_64-unknown-linux-gnu --release
nix develop -c cargo build --manifest-path /tmp/functone-layout-study/Cargo.toml --target wasm32-wasip1 --release
wasmtime run /tmp/functone-layout-study/target/wasm32-wasip1/release/functone-layout-study.wasm
nix develop -c cargo rustc --manifest-path /tmp/functone-layout-study/Cargo.toml --target wasm32-unknown-unknown --release -- --emit=llvm-ir
```

## Candidate comparison

All values below are `size_of` bytes. Every candidate had alignment 8 for both
enums on the tested targets.

| Candidate | Layout | TypedLiteral Native | BuiltinValue Native | TypedLiteral WASI | BuiltinValue WASI | TypedLiteral unknown-unknown | BuiltinValue unknown-unknown |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A | Everything direct | 80 | 80 | 64 | 64 | 64 | 64 |
| B | Box BuiltinValue in TypedLiteral | 40 | 80 | 32 | 64 | 32 | 64 |
| C | B plus Box TimePosition | 32 | 80 | 24 | 64 | 24 | 64 |
| D | Box ControlDefinition and TimeRange variants only | 40 | 32 | 40 | 32 | 40 | 32 |
| E | D plus Box TimePosition | 32 | 32 | 32 | 32 | 32 | 32 |

The WASI and unknown-unknown candidate constants matched. The unknown-unknown
result came from compile-time constants in LLVM IR, not target execution.

Candidate D was selected as a balance: it reduces TypedLiteral from 80 to 40
bytes on Native and 64 to 40 bytes on WASI, reduces BuiltinValue to 32 bytes,
does not add allocations for the four smaller Builtins, and keeps TimePosition
inline. Candidate D is not smallest for every workload. Candidate E saves a
further 8 inline bytes but adds one Box for every TimePosition. Candidates B
and C box every Builtin regardless of its size.

## Step 1 representative workload estimates

The figures are theoretical `Vec capacity × TypedLiteral size` plus payload
bytes for additional Boxes. Capacity is assumed equal to length. Values are
decimal MB (1 MB = 1,000,000 bytes). They exclude the Vec header, allocator
metadata/rounding, and heap data already owned by String, LogicalId, Control
Curve point vectors, Samples vectors, or nested arrays. Box counts are derived
from the chosen variant mix; allocator calls were not measured. These are not
RSS or peak-memory measurements.

| Workload | Native A | B | C | D | E | WASI A | B | C | D | E |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| F64, 1,000,000 | 80 | 40 | 32 | 40 | 32 | 64 | 32 | 24 | 40 | 32 |
| I32, 1,000,000 | 80 | 40 | 32 | 40 | 32 | 64 | 32 | 24 | 40 | 32 |
| SinePartial, 10,000 | 0.80 | 1.20 | 1.12 | 0.40 | 0.32 | 0.64 | 0.96 | 0.88 | 0.40 | 0.32 |
| TimePosition, 100,000 | 8.00 | 4.00 | 7.20 | 4.00 | 7.20 | 6.40 | 3.20 | 5.60 | 4.00 | 6.40 |
| SamplerRange/Loop/Knee, each 10,000 | 0.80 | 1.20 | 1.12 | 0.40 | 0.32 | 0.64 | 0.96 | 0.88 | 0.40 | 0.32 |
| TimeRange, 10,000 | 0.80 | 1.20 | 1.12 | 1.20 | 1.12 | 0.64 | 0.96 | 0.88 | 1.04 | 0.96 |
| ControlDefinition, 10,000 | 0.80 | 1.20 | 1.12 | 0.88 | 0.80 | 0.64 | 0.96 | 0.88 | 0.72 | 0.64 |
| Mixed Literal, 100,000 | 8.00 | 4.40 | 4.00 | 4.106 | 3.706 | 6.40 | 3.52 | 3.04 | 4.080 | 3.600 |

The additional Box counts for the workload rows, in candidate order A–E,
were:

| Workload | Additional Box counts A–E |
| --- | --- |
| F64 / I32 | 0 / 0 / 0 / 0 / 0 |
| SinePartial | 0 / 10,000 / 10,000 / 0 / 0 |
| TimePosition | 0 / 0 / 100,000 / 0 / 100,000 |
| SamplerRange, SamplerLoop, CompressorKnee | 0 / 10,000 / 10,000 / 0 / 0 |
| TimeRange | 0 / 10,000 / 10,000 / 10,000 / 10,000 |
| ControlDefinition | 0 / 10,000 / 10,000 / 10,000 / 10,000 |
| Mixed Literal | 0 / 5,000 / 15,000 / 1,664 / 11,664 |

For the mixed case, counts follow the requested proportions: Bool 5k, I32 10k,
U32 5k, F64 35k, Rational 5k, String 5k, Enum 5k, semantic integer variants
2.5k each, four reference kinds 1.25k each, TimePosition 10k, and Builtin 5k.
TimePosition is split approximately evenly among Frame, Seconds and Beat.
Builtin contains 834 each of ControlDefinition, SamplerRange, SamplerLoop,
SinePartial and CompressorKnee, plus 830 TimeRange. This is a synthetic mix,
not a measurement of real Projects. The mixed totals exclude common dynamic
String/ID payloads and, for Curve/Samples, their internal point/value Vecs.

For the separate Beat TimePosition workload, an 8-byte owned TempoMap ID text
would add 0.8 MB of common string payload for 100,000 values, independent of
candidate. A Frame Control Curve with eight `ControlPoint<i64>` points has
192 bytes of point storage per curve; a Samples value with 64 `FiniteF64`
elements has 512 bytes of value storage. These common payloads are not in the
table.

## Step 2 implemented layout

The implementation uses candidate D. Re-measurement with the actual public
model types on Rust 1.85.1, Release profile:

| Type | Native size / align | WASI size / align | unknown-unknown size / align |
| --- | ---: | ---: | ---: |
| `TypedLiteral` | 40 / 8 | 40 / 8 | 40 / 8 |
| `BuiltinValue` | 32 / 8 | 32 / 8 | 32 / 8 |

Native and WASI values were obtained by running the measurement harness. The
unknown-unknown values were extracted from emitted compile-time layout
constants in LLVM IR, without browser execution. They match the candidate-D
values recorded in Step 1. The enum sizes are implementation observations,
not fixed-size assertions or compatibility promises.

The direct-storage references remain `Vec<FiniteF64>` (24 / 8 Native,
12 / 4 WASI) and `Vec<i32>` (24 / 8 Native, 12 / 4 WASI); their element buffers
are 8 bytes and 4 bytes per item respectively. Candidate D does not add
per-element allocation for small Builtins or TimePosition. Each
ControlDefinition or TimeRange held by `BuiltinValue` adds one Box allocation
whose payload is respectively 48 / 32 bytes and 80 / 64 bytes on Native / WASI.

## Limits and recommendation

No Vec/Box allocator call counting, RSS, build/clone/traversal/drop timing, or
real Project distribution was measured. The estimates omit allocator
bookkeeping, size-class rounding, fragmentation and any platform-specific
allocation failure. The candidate comparison informs the explicit candidate-D
choice; it does not demonstrate a runtime performance advantage. Real Project
variant distributions and larger TypedLiteral workloads may motivate a later
measurement, without treating Rust enum layout as a stable contract.

## Step 3 LiteralValue layout

For H.3c.2d, the same Rust 1.85.1 Release harness measured the actual public
model types using `/tmp/functone-literal-layout` as a path-dependent harness.
Native and WASI values came from executing the harness; unknown-unknown values
were read from the emitted `LAYOUT_EXPORT` LLVM IR constant, without browser
execution.

| Type | Native size / align | WASI size / align | unknown-unknown size / align |
| --- | ---: | ---: | ---: |
| `TypedLiteral` | 40 / 8 | 40 / 8 | 40 / 8 |
| `BuiltinValue` | 32 / 8 | 32 / 8 | 32 / 8 |
| `RawLiteral` | 24 / 8 | 12 / 4 | 12 / 4 |
| `LiteralValue` | 40 / 8 | 40 / 8 | 40 / 8 |

Commands used:

```text
nix develop -c cargo run --manifest-path /tmp/functone-literal-layout/Cargo.toml --target x86_64-unknown-linux-gnu --release
nix develop -c cargo build --manifest-path /tmp/functone-literal-layout/Cargo.toml --target wasm32-wasip1 --release
wasmtime run /tmp/functone-literal-layout/target/wasm32-wasip1/release/functone-literal-layout.wasm
nix develop -c cargo rustc --manifest-path /tmp/functone-literal-layout/Cargo.toml --target wasm32-unknown-unknown --release -- --emit=llvm-ir
```

`LiteralValue` measured 40 / 8 on all three targets, equal to the larger
`TypedLiteral` variant. Adding the Raw variant therefore did not increase its
observed inline size in this compiler/target set; this is not a layout
guarantee. `RawLiteral` is a post-order node `Vec`, and its header layout
follows target pointer width. `LiteralValue` directly stores either value as
specified; no measurement-driven boxing change was made. The harness used
actual Model types and added no source or dependency to the workspace.
