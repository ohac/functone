# H.3f.5 Ownership and Model Layout Review

## 1. Scope and baseline

This review measures the existing Asset and Control Project Models at baseline
`25c6ec82df46398a644c611cd1bd46107bd16a29`. It adds no Production Model API,
JSON behavior, limits, Runtime behavior, or dependencies. The one ignored test
in `crates/functone-project/tests/model_layout_measurements.rs` is a manual
measurement harness; ordinary tests do not execute its large workloads.

The complete timing records, including each run's minimum, median, and maximum,
are preserved in [Native measurements](H3F5_NATIVE_MEASUREMENTS.txt) and
[WASI measurements](H3F5_WASI_MEASUREMENTS.txt). These records are observations,
not performance thresholds.

## 2. Measurement environment

- Rust/Cargo: `1.85.1` (`rustc 1.85.1 (4eb161250 2025-03-15)`)
- Native: x86_64 Linux, NixOS, AMD Ryzen 9 5900X, Linux `6.18.64`, Release
- WASI: `wasm32-wasip1`, Release, Wasmtime `51.0.0`
- Layout follows Rust's default layout; no `repr` guarantee is implied.
- Construction, Clone, Equality, and Drop each use five repetitions, with a
  small warm-up. The 5-repeat result is reported as minimum/median/maximum.
- Equality cases: EQ1 equal Clone; EQ2 first element differs; EQ3 last element
  differs; EQ4 element count differs. The compared data is prepared outside the
  timed comparison. Results are consumed and checked.
- Construction includes deterministic value/string generation, allocations,
  typed-ID/AssetPath validation, Rational construction and map insertion. It
  excludes JSON parsing, hashing file contents, and Runtime lowering.
- The RSS test binary was built before running it directly under GNU `time` at
  `/run/current-system/sw/bin/time`; Cargo compilation is excluded.
- For `wasm32-unknown-unknown`, compile the ignored test target to LLVM IR and
  read the 54 little-endian 32-bit constants from `H3F5_LAYOUT_EXPORT` as 27
  `(size, alignment)` pairs in the source-array order:

  ```sh
  cargo rustc -p functone-project --test model_layout_measurements --target wasm32-unknown-unknown --release -- --emit=llvm-ir
  rg -n -C 1 H3F5_LAYOUT_EXPORT target/wasm32-unknown-unknown/release/deps/model_layout_measurements-*.ll
  ```

  The values in this review came from that emitted LLVM IR. No WASI result was
  used as a substitute for this target.
- Unit for MB is 1,000,000 bytes; MiB is 1,048,576 bytes. Time values are ms.

Native commands:

```sh
cargo test -p functone-project --test model_layout_measurements --release -- --ignored --nocapture --test-threads=1
/run/current-system/sw/bin/time -v env FUNCTONE_H3F5_RSS=control-samples-1m-construct target/release/deps/model_layout_measurements-<hash> --exact measure_h3f5_model_layout_and_workloads --ignored --nocapture
```

WASI command:

```sh
cargo --config 'target.wasm32-wasip1.runner=["wasmtime","run"]' test -p functone-project --test model_layout_measurements --target wasm32-wasip1 --release -- --ignored --nocapture --test-threads=1
```

RSS cases can be selected with `FUNCTONE_H3F5_RSS` as shown by the harness.
The exact Release test binary name varies by build. The harness can also run
W5b by setting `FUNCTONE_H3F5_RUN_W5B=1`.

## 3. Inline layout

Each cell is `size/alignment` in bytes. Native and WASI were measured by
`size_of`/`align_of`; `wasm32-unknown-unknown` was read from the emitted LLVM IR
constant `H3F5_LAYOUT_EXPORT`, not inferred from WASI. In this build the two
WASM targets report equal layouts.

| Type | Native x86_64 | wasm32-wasip1 | wasm32-unknown-unknown |
|---|---:|---:|---:|
| AssetId | 24/8 | 12/4 | 12/4 |
| AssetPath | 24/8 | 12/4 | 12/4 |
| FileHash | 32/1 | 32/1 | 32/1 |
| Option<FileHash> | 33/1 | 33/1 | 33/1 |
| AudioAssetFormat | 0/1 | 0/1 | 0/1 |
| AssetDefinition | 112/8 | 72/4 | 72/4 |
| Option<AssetDefinition> | 112/8 | 72/4 | 72/4 |
| AssetPathError | 16/8 | 8/4 | 8/4 |
| FileHashError | 16/8 | 8/4 | 8/4 |
| FiniteF64 | 8/8 | 8/8 | 8/8 |
| Rational | 16/8 | 16/8 | 16/8 |
| TempoMapId | 24/8 | 12/4 | 12/4 |
| ControlInterpolation | 1/1 | 1/1 | 1/1 |
| ControlPoint<i64> | 24/8 | 24/8 | 24/8 |
| ControlPoint<Rational> | 32/8 | 32/8 | 32/8 |
| Vec<FiniteF64> | 24/8 | 12/4 | 12/4 |
| Vec<ControlPoint<i64>> | 24/8 | 12/4 | 12/4 |
| Vec<ControlPoint<Rational>> | 24/8 | 12/4 | 12/4 |
| ControlCurve | 48/8 | 24/4 | 24/4 |
| ControlDefinition | 48/8 | 32/8 | 32/8 |
| Box<ControlDefinition> handle | 8/8 | 4/4 | 4/4 |
| ControlDefinition Box payload | 48/8 | 32/8 | 32/8 |
| Option<ControlDefinition> | 48/8 | 32/8 | 32/8 |
| BuiltinValue | 32/8 | 32/8 | 32/8 |
| TypedLiteral | 40/8 | 40/8 | 40/8 |
| LiteralValue | 40/8 | 40/8 | 40/8 |
| StaticBinding | 40/8 | 40/8 | 40/8 |
| SignalBinding | 48/8 | 40/8 | 40/8 |

`AudioAssetFormat` has one inhabited unit variant, so its current layout is a
zero-sized value; this is not a promised representation. `Option<FileHash>` is
33 bytes because `[u8; 32]` has no niche to encode `None`. `Option` does not
increase the size of `AssetDefinition` or `ControlDefinition` in these builds.
The `Box` handle remains small while its payload is separately allocated.

The H.3c comparison agrees with the recorded layouts: BuiltinValue 32 B,
TypedLiteral/LiteralValue/StaticBinding 40 B, SignalBinding Native 48 B and
WASI 40 B, ControlDefinition Box payload Native 48 B and WASI 32 B, and
Vec<FiniteF64> Native 24 B and WASI 12 B. There is no unexplained change in
the Box-related model layouts.

## 4. Owned storage estimates

Inline size includes the Vec/String/BTreeMap handles, but not their owned
payloads. Estimates below add Vec element capacity and measured String
capacities; they exclude allocator metadata, size-class rounding, executable,
stack, and process/runtime overhead.

For one Control Definition:

```text
Control inline size + Vec.capacity() * element inline size + owned String capacity
```

| 1,000,000 elements | Native | WASI |
|---|---:|---:|
| Samples (`FiniteF64`, 8 B) | 8,000,048 B | 8,000,032 B |
| Frame (`ControlPoint<i64>`, 24 B) | 24,000,048 B | 24,000,032 B |
| Seconds (`ControlPoint<Rational>`, 32 B) | 32,000,048 B | 32,000,032 B |
| Beat (Rational point plus 16 B TempoMapId capacity) | 32,000,064 B | 32,000,048 B |

All these Vecs had `len == capacity == requested element count` under the
pre-reserved construction. Beat owns its TempoMap ID string once per Definition,
not per point.

Asset capacity estimates use `size_of::<AssetDefinition>() * Vec.capacity()`
for Vecs, plus Name/Description/Path capacities. For maps, the recorded
key/value inline estimate is `len * (size_of::<AssetId>() +
size_of::<AssetDefinition>())` plus owned string capacities. The `BTreeMap`
header and node allocation/unused slots are not a complete heap estimate; map
node overhead is omitted.

| 100,000 Assets | Native | WASI |
|---|---:|---:|
| Vec Minimal: inline + 48 B Path each | 16,000,024 B | 12,000,012 B |
| Vec Full: inline + 208 B strings each | 32,000,024 B | 28,000,012 B |
| BTreeMap Minimal: key/value inline + 64 B strings each | 20,000,024 B | 14,800,012 B |
| BTreeMap Full: key/value inline + 224 B strings each | 36,000,024 B | 30,800,012 B |

The string counts include map-key AssetId capacity where applicable. The
measured capacities equal the requested lengths for these ASCII strings (48 B
Path, 16 B key, 32 B Name, 128 B Description). AssetPath/ID constructors
validate and move the original String; they do not copy or reallocate it.
These capacities are specific to the harness and do not impose model limits.

## 5. Workload definition and timing

W1–W4 each use 1,000, 100,000, and 1,000,000 values on both targets. Values
are deterministic; there is no random source, Tempo Map resolution, time
conversion, or lowering. Native and WASI each completed all twelve workloads.
The exact min/median/max for construction, Clone, EQ1–EQ4, and cloned-value
Drop are in the linked measurement records. The 1,000,000-element medians are:

| Workload | Native construct / clone / EQ1 / EQ2 / EQ3 / EQ4 / drop (ms) | WASI construct / clone / EQ1 / EQ2 / EQ3 / EQ4 / drop (ms) |
|---|---|---|
| W1 Samples | 1.975 / 0.265 / 0.504 / <0.001 / 0.502 / <0.001 / <0.001 | 3.475 / 0.194 / 0.745 / <0.001 / 0.752 / <0.001 / <0.001 |
| W2 Frame Curve | 2.796 / 12.828 / 3.239 / <0.001 / 5.659 / <0.001 / 1.439 | 3.405 / 4.623 / 2.925 / <0.001 / 2.764 / 0.001 / 0.001 |
| W3 Seconds Curve | 23.768 / 16.093 / 4.678 / <0.001 / 4.432 / <0.001 / 1.788 | 75.180 / 7.063 / 4.539 / <0.001 / 4.572 / <0.001 / 0.001 |
| W4 Beat Curve | 22.420 / 16.157 / 4.333 / <0.001 / 4.185 / <0.001 / 1.778 | 70.255 / 6.794 / 4.243 / <0.001 / 4.926 / <0.001 / 0.001 |

`<0.001` reflects the harness's millisecond formatting/timer granularity, not
zero work. EQ2 exits at the first item; EQ4 exits on length mismatch. EQ1 and
EQ3 compare all items. The sequence-based construction and full comparisons
grow with element count in the source implementation and measurements. Five
samples are not a formal complexity proof. Rational construction dominates
Seconds/Beat construction relative to Frame/Samples. Results vary by host,
allocator, Wasmtime, cache state, and scheduling; outliers remain in the
measurement records.

Asset workload timings and full operation ranges are likewise in the records. At
100,000 elements, selected medians (construct / clone / EQ1 / EQ2 / EQ3 / EQ4 /
drop, ms) were:

| Asset workload | Native | WASI |
|---|---|---|
| Vec Minimal | 25.809 / 2.774 / 0.970 / <0.001 / 1.007 / <0.001 / 1.410 | 50.058 / 2.195 / 2.873 / <0.001 / 2.865 / <0.001 / 1.089 |
| Vec Full | 47.912 / 17.560 / 4.678 / <0.001 / 4.755 / <0.001 / 8.642 | 73.014 / 7.074 / 13.167 / <0.001 / 13.359 / <0.001 / 3.518 |
| BTreeMap Minimal | 58.672 / 15.282 / 8.031 / <0.001 / 7.837 / <0.001 / 6.715 | 116.165 / 10.744 / 9.005 / <0.001 / 8.737 / <0.001 / 4.331 |
| BTreeMap Full | 78.566 / 23.077 / 11.099 / <0.001 / 11.412 / <0.001 / 11.716 | 139.217 / 16.539 / 20.070 / <0.001 / 20.559 / <0.001 / 8.148 |

WASI times include execution in Wasmtime and are not directly comparable to
Native CPU times. Full Metadata increases both owned bytes and per-item string
allocation work. BTreeMap construction/comparison includes ordered-tree
operations and node allocations; it is not expected to match a contiguous Vec.

## 6. Vec capacity and long Samples

For one million Samples and Frame points, `with_capacity(1_000_000)` ended at
capacity 1,000,000. Incremental `Vec::new()`/push ended at 1,048,576 with 48,576
unused slots. This is an observation of the current allocator/standard-library
growth strategy, not a Functone contract. Native medians for pre-reserved vs
incremental construction were 1.996 vs 1.941 ms (Samples) and 2.308 vs 2.339
ms (Frame); WASI medians were 3.457 vs 3.464 ms and 3.366 vs 3.316 ms.
Measured run ranges are included in the records. No automatic capacity shrinking
was introduced.

W5a (48 kHz, 60 s) held 2,880,000 Samples. Payload was 23,040,000 B (23.04 MB,
21.97 MiB); owned estimate was 23,040,048 B Native and 23,040,032 B WASI.
Pre-reserved construction median was 5.660 ms Native and 10.004 ms under WASI.
W5b (14,400,000 Samples, 115.2 MB payload) was not run; it is optional stress
testing and is not needed to assess the current 1-minute storage structure.

## 7. Native process peak RSS

GNU `time -v` measured the prebuilt Release test executable in separate
processes, one observation each:

| State | Maximum RSS |
|---|---:|
| Baseline test process | 3,412 KiB |
| 1m Samples, construct and retain one | 10,900 KiB |
| 1m Samples, retain original and Clone | 18,772 KiB |
| 1m Frame Curve, construct and retain one | 26,644 KiB |
| 100k Full Assets, Vec, retain one | 39,124 KiB |
| 100k Full Assets, BTreeMap, retain one | 55,636 KiB |
| 100k Full Assets, BTreeMap, retain original and Clone | 109,396 KiB |

RSS includes test executable/libraries, allocator state, stack, resident pages,
and other process costs. Baseline differences are not exact model heap sizes.
WASI host RSS was not collected; Wasmtime runtime/JIT/linear-memory accounting
would make it a different process-level measure. Capacity-derived estimates
are therefore the WASI memory comparison. RSS values are one-off observations,
not thresholds.

## 8. Ownership evaluation

The Asset Vec representation has one contiguous `AssetDefinition` element
buffer, plus each Asset's separately owned strings. A BTreeMap additionally
allocates nodes and stores its String keys. Control uses one contiguous Vec
payload; Clone duplicates it, preserving independent ownership. No additional
per-element Box is introduced for Control points or Samples. Boxing the
ControlDefinition inside `BuiltinValue` keeps the large payload out of the
enum's inline layout: the measured BuiltinValue remains 32 B on all three
targets while its payload is 48 B Native and 32 B WASM.

Measurements do not justify changing the current public ownership model.
Potential future options remain conditional on actual Project editing,
snapshot, undo/redo, JSON, and Runtime workloads:

- `Arc`/copy-on-write could reduce repeated large Control clones but changes
  mutation and snapshot semantics.
- SoA or compact interpolation could lower point padding, at the cost of
  coupled arrays or more complicated editing.
- External Control Assets could help long Samples but require a binary asset
  format and asset-management policy.
- ID interning/SSO and specialized allocators are not justified by this
  synthetic workload alone.

These are not selected designs. JSON byte/node/raw-literal limits and Runtime
resource limits remain separate; a Rust model that can represent one million
points does not imply a Project JSON with that many points is accepted.

## 9. EV01–EV12

| ID | Result | Evidence |
|---|---|---|
| EV01 | Pass | Layout table and enum/Option explanation; Rust default layout only. |
| EV02 | Pass | BuiltinValue remains 32 B; Box handle and payload measured separately; matches H3C records. |
| EV03 | Pass | Control payloads use their Vec; Asset strings are the explicit per-Asset allocations. |
| EV04 | Pass | Construction measurements and loops scale with input count; timing is workload-dependent. |
| EV05 | Pass | Clone copies Vec/string-owned data; 1m results and capacities recorded. |
| EV06 | Pass | EQ1/EQ3 traverse equal content; timings recorded across sizes. |
| EV07 | Pass | EQ2 stops at first mismatch; observed below timer display resolution; EQ4 length mismatch returns early. |
| EV08 | Pass | Equality variants edit independent Clones; original inputs remain borrowed and unchanged. |
| EV09 | Pass | String capacities and Full/Minimal owned estimates are reported; BTreeMap node costs excluded. |
| EV10 | Pass | WASM pointers/headers are smaller; WASI execution includes Wasmtime overhead and different timing behavior. |
| EV11 | Pass | Inline estimates match measured capacities; process RSS is higher and includes non-model memory. |
| EV12 | Pass | Conditional optimization options recorded above; no Production change warranted. |

## 10. Completion

The existing Vec/Box/String ownership is retained. No unexplained layout change,
unexpected per-point allocation, or measured issue requires a Production Model
change. H.3f.5 is complete. H.3f.6, H.3f as a whole, later H.3 milestones, and
M5.1 remain incomplete.

The following Production behavior remains out of scope and unchanged: JSON
reader/serializer and resource limits, validation, Runtime lowering, DSP,
Asset resolution, SHA-256 calculation, file I/O, and rendering.
