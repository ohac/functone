# Plugin Runtime Optimization and Hi-Hat Trap Investigation

## Result

Project Plugin rendering now creates one Wasmtime Engine per Plugin-authorized
render and reuses immutable compiled Modules by verified Module and Manifest
identity. Each Note continues to create an independent Wasmtime Store, Guest
Memory, ABI handle, allocator state, Parameter set and DSP state. The ABI v1
Note lifecycle, one-active-Instance limit, Fuel policy, 64 MiB Guest Memory
limit, Module/Manifest size limits, no-import Core WASM contract, Impure
classification, and persistent Sequence Cache exclusion are unchanged.

The Host also stops calling Guest cleanup exports after a Guest call has failed
or trapped. The original failure is returned and the failed Store/Instance is
discarded. This prevents a later deallocation trap from masking the earlier
Process or Create failure.

## Cache identity and lifetime

The cache belongs to the `PluginRuntime` held by one Project render's
`PluginAuthorization`. It is dropped when that render request finishes. There
is no global cache, serialized Module cache, or reuse across independent CLI
invocations. A cloned authorization shares the same render-local runtime for
the duration of the request.

The Module key includes:

- SHA-256 recomputed from the exact Module bytes and matched to both the
  validated bundle identity and Manifest claim;
- SHA-256 of the exact validated Manifest bytes;
- ABI version;
- Host crate version, Wasmtime 31.0.0, fuel-enabled Engine configuration,
  Wasmtime default SIMD configuration, target OS/architecture, 64 MiB Store
  Memory ceiling, and the no-import policy.

Bundle resolution, Manifest parsing, Project ID/version/hash matching, Module
SHA-256 verification, import checks and ABI/export validation still happen in
Project authorization. The runtime checks Module bytes and claims again before
every cache lookup. A cache hit therefore cannot authorize a changed Bundle.
Fuel numbers are Store-local, not Engine configuration: every Note gets its
own note counter and Store while the Project ledger alone aggregates calls
across Notes.

The cache is FIFO-bounded to four entries and 64 MiB of original WASM byte
weight. An individual Module still obeys the existing 32 MiB Module limit.
Reported `module_cache_bytes` is this bounded WASM byte weight; Wasmtime does
not expose the exact retained machine-code allocation, so this is not a hard
process RSS ceiling. Each Guest Store remains independently limited to 64 MiB.

JSON Plugin usage reports now include Engine creation count, Module compile
count, Cache hits/misses/evictions, live entry count, and byte weight, in
addition to the existing Fuel and timing fields. Project validation compiles
and validates the Module but does not call Guest DSP exports.

## Measurements

Measurements were taken on the current local x86_64-linux NixOS environment
using Wasmtime 31.0.0. Timings are one local run and are not portable
performance guarantees.

| Case | Notes / Frames | Module bytes | Engine / Module compiles | Cache hits | Render wall time |
|---|---:|---:|---:|---:|---:|
| Parameter Sine Project | 4 / 96,001 | 51,330 | 1 / 1 | 4 | 72.816 ms |
| TimGM Strings CLP Project | 4 / 96,001 | 725,192 | 1 / 1 | 4 | 101.037 ms |
| Cymbalium Plate 128 P08 | 3 / 66,001 | 804,748 | 1 / 1 | 3 | 575.098 ms |
| Cymbalium Hi-Hat P06 | 1 / 150,001 | 1,752,494 | 1 / 1 | 1 | 2,160.247 ms |

The existing Resource Policy measurements for the same P08 fixture recorded
three Module compilations and about 1.60 s aggregate compile time, with about
2.18 s total CLI render time. The new run compiled once in 534.458 ms and
rendered in 575.098 ms. This is a 66.6% reduction in measured Module compile
time and a 73.6% reduction in total CLI time for those recorded runs.

The earlier four-Note Strings CLP Project measurement recorded about 83.1 ms
aggregate Module compilation and 184.517 ms total render time. The new run
compiled once in 21.653 ms and rendered in 101.037 ms (about 74% and 45%
reductions respectively). The WAV SHA-256 remained
`240fcbaecb394f8d4d723ce17256957b087b48b2172a40e6aac3211ef4809aed`.

Direct 128-frame ABI tests with the current Host recorded:

| Plugin | Module bytes | Fuel total | Create / Process / Destroy Fuel | Module compile |
|---|---:|---:|---:|---:|
| Built-in Sine | 6,349 | 39,724 | 312 / 38,529 / 397 | 8.333 ms |
| SF2 Nylon Guitar | 48,840 | 10,254,525 at 10M/call | 2,614 / 10,249,826 / 515 | 16.323 ms |
| SF2 Strings CLP | 725,192 | 40,337,361 at 500M/call | 3,004 / 40,332,272 / 515 | 20.061 ms |
| Cymbalium Plate 128 | 804,748 | 3,412,866 | 1,931,255 / 1,459,605 / 16,182 | 544.125 ms |
| Cymbalium Natural Ride 512 | 3,162,023 | 38,251,810 | 14,879,550 / 23,349,295 / 17,703 | 549.803 ms |
| Cymbalium Crash 16 Thin | 3,162,276 | 25,407,684 | 14,908,733 / 10,475,686 / 17,793 | 547.099 ms |
| Cymbalium Dual-Shell Hi-Hat | 1,752,494 | 51,571,573 | 14,234,848 / 37,289,129 / 41,950 | 529.565 ms |

The long P06 Hi-Hat Project completed at 1,000,000,000 Fuel per call: 33.631B
total Fuel, 74 Process calls, one Instance, one Module compile, 522.069 ms
Module compile and 2.160 s render time. At the historical 10M/call default it
failed during Create. At 500M/call it failed during a 2,048-frame Process call
after consuming the configured call budget. Neither current failure was a
deallocation trap. The 500M failure is not evidence that raising Fuel is a
general fix; it only records the observed per-call budget requirement for this
fixture.

No Peak RSS or exact compiled-code memory high-water measurement was taken.
Wasmtime Host Fuel is reported exactly for completed calls; the call that
exhausts Fuel reports the configured budget, not an unknowable exact
instruction count after the trap. Direct test Plugin instances have no Cache
hits by design. Project reports show reuse within a multi-Note render.

## Hi-Hat allocator and trap analysis

The Cymbalium `ad505ae` Guest allocator tracks each allocated pointer with its
exact size and alignment. Host request buffers use `(68, 8)` for Create,
`(100, 8)` for Process, `(16, 8)` for Destroy, and output buffers use
`(frame_count * 4, 4)`. Parameter tables use their exact aligned byte length
and alignment 8. Host deallocation passes these matching tuples. The checked
CY7a Guest removes an allocation record before calling its allocator's
`dealloc`; an unknown pointer or mismatched descriptor returns an ABI status.
The Host's per-Note Store and linear Memory are separate, and Wasmtime Module
reuse does not share Guest Memory.

The exact originally reported full-Project Guest panic ending in
`functone_dealloc` was not reproduced from the available CY7a bundle and
project. The current 150,001-frame P06 render succeeds at 1B/call, and
Full/Node/Exact Range/Stem/repeated renders have identical PCM SHA-256:
`00372943dafe505d11c7856830ba241379d495b8ba194096ee2092e617f67851`. The
current 10M and 500M cases are classified as Create and Process Fuel exhaustion
respectively.

The Host did have a failure-path defect: after Process returned a Guest error,
it still called one or more `functone_dealloc` exports, and an error in that
cleanup took precedence over the original Process error. A focused WAT test
with a nonzero Process status and a trapping output deallocator previously
would have reported the cleanup trap. It now reports the original Process
status and discards the Store. Cleanup calls are also sequential: the Host
does not invoke more Guest cleanup after a deallocator itself traps. Create
errors likewise return before entering Guest deallocation. This fixes Host
error masking and prevents post-trap Guest calls; it does not assert that the
old Cymbalium Guest panic was necessarily caused by that path. No Cymbalium
source or Bundle was modified.

After a trapped Instance, a second Plugin Instance using the same render-local
Runtime and cached Engine successfully rendered. The regression verifies that
the failed Store is isolated and the Module Cache remains usable.

## Verification

- `nix develop -c cargo test --workspace --locked`: passed.
- `nix develop -c cargo test --workspace --features
  functone-cli/plugin-wasmtime --locked`: passed.
- `nix develop -c cargo fmt --all --check`: passed.
- Strict Clippy passed with Plugin runtime disabled and enabled:
  `cargo clippy --workspace --all-targets --locked -- -D warnings` and the
  same command with `--features functone-cli/plugin-wasmtime`.
- Native Release passed for the whole Workspace and for the Plugin-enabled
  CLI.
- Workspace check and Release build passed for `wasm32-unknown-unknown` and
  `wasm32-wasip1`.
- `nix flake check`: passed on x86_64-linux. Nix reported
  aarch64-linux, x86_64-darwin and aarch64-darwin as incompatible/unverified.
- `nix build .#functone .#functone-tiny --no-link`: passed. The standard
  Plugin-enabled Package and Plugin-disabled tiny Package both built.
- AI5f canonical regression passed all 9 WAV artifacts with expected hashes
  and sizes using `benchmarks/ai6b4a/run_canonical_regression.py`.
- The Host-focused and CLI Plugin integration tests passed as part of the
  feature-on Workspace run, including Module reuse/state isolation, bounded
  cache/eviction, trap isolation, cleanup-trap masking, four-Note counters,
  re-render PCM equality, Exact Range, Node Output and Stem.
- Additional local Cymbalium/SF2 direct Plugin tests, P08 and P06 Project
  renders, repeat render, Node Output, Exact Range and Stem: passed as tabulated.
- `git diff --check`: passed.

All Cymbalium Bundles and generated WAVs used for this review remained outside
the Functone Git repository. No external Plugin Store was modified. The
persistent Plugin ABI, cross-Project Module Cache, Guest Asset sharing, and
the original non-reproduced Cymbalium panic remain out of scope.
