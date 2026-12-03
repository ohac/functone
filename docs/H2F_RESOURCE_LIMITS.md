# M5.1-H.2f Resource Limits and Integration Evidence

H.2f completes the JSON Parser and validated base-type foundation in H.2.
It does not add the Project Data Model, Reader, full Project validation, or a
JSON Writer.

## Limits

`functone_project::JsonLimits` is public at the crate root and its fields are
public `usize` settings. `Default` is the same on Native and WebAssembly:

| Setting | Initial default | Counting rule |
|---|---:|---|
| `max_input_bytes` | 64 MiB | Whole byte slice, including whitespace and BOM; checked before UTF-8 validation |
| `max_depth` | 128 | Simultaneously open Array/Object containers; scalar values use no depth |
| `max_number_bytes` | 4,096 | Raw Number token bytes, including sign, fraction and exponent |
| `max_string_bytes` | 8 MiB | Raw String token bytes including quotes/escapes; applies to values and Object Keys |
| `max_nodes` | 1,000,000 | JSON Values, root/scalars/containers included; charged at Value start, keys/closing tokens excluded |

All limits are inclusive. Zero means a zero cap, not unlimited. Hosts can
override settings explicitly. These are read-side processing controls, not
Project grammar restrictions, Schema fields or Render Key inputs. The JSON
Parser, document, and arena remain crate-private; this change does not expose
a Project Reader.

`RawLiteralLimits` is a separate public settings type with defaults of
1,000,000 cumulative Nodes and 64 MiB logical owned text bytes. Text counts
exact Number lexemes and decoded UTF-8 String/Object Key bytes. It excludes
escape spelling, container punctuation, `Vec` capacity, fixed node storage,
allocator overhead and temporary stack memory. It is not a heap/RSS ceiling.
Public RawLiteral constructors keep their existing no-default-cap contract.

The crate-private `RawLiteralBudget` is reusable across subtree conversions.
Each attempt carries pending Node/text counts, checks against both prior
committed use and pending use, and commits both counters only after the owned
RawLiteral and its arena are complete. Any failure drops pending usage and
leaves earlier successful conversions intact. Each visited Value is charged
once, including root and containers; repeated subtree conversions are charged
again. Direct child count is checked against remaining Node budget before the
converter reserves child Tasks. Number, String and aggregate Object Key text
budgets are checked before their corresponding ownership copies. The
converter still stores child Tasks for a wide container, but the direct
width is bounded by the remaining configured Node budget; no Task list is
scheduled for an over-budget width.

## Errors and Validation State

JSON parse limits have structured internal kinds for input bytes, Number
bytes, String bytes, nesting depth and Node count. Diagnostic details include
`limit_kind`, `limit`, and `observed_at_least`; SourceSpan/JSON Pointer are
included only if the Parser has them. Input-size checks happen before UTF-8,
so an oversized invalid byte stream is classified as an input resource cap.

RawLiteral conversion errors distinguish resource caps, allocation failure,
size arithmetic overflow, duplicate construction keys and invalid internal
document references. Resource details include the kind, maximum, prior use,
requested amount, an observed lower bound and the relevant `SourceSpan` from
the input `JsonDocument` where one is available. RawLiteral conversion does
not build a JSON Pointer, so it remains absent rather than guessed.
Resource/allocation interruptions are `Failed`/`Incomplete`;
duplicate-key rejection is `Failed`/`Complete`; internal invariant errors are
`Failed`/`Incomplete` and map to `internal_error`, not `invalid_json`.

The shared non-suppressible `resource_limit_exceeded` Diagnostic is permitted
in Parse, Structure and Runtime; `allocation_failed` is permitted in Parse and
Structure. Both block Load. Diagnostic retention is a separate concern: a
zero retained-detail cap can omit the Diagnostic while preserving failed
Stage state, `Incomplete`, error summary and blockers. Full Reader locations
and Project-wide report assembly remain H.5 responsibilities.

## Performance Fixture

An ignored Release test is available as:

```sh
cargo test -p functone-project --release h2f_measure_project_json_and_raw_conversion -- --ignored --nocapture
```

It measures JSON parse and RawLiteral conversion durations separately for the
sample project, deterministic event-like arrays, wide containers, long
strings and the parser depth boundary. It generates fixtures in the test
process and does not add large checked-in files. Local observations:

| Fixture | Input bytes | Nodes | Max depth | Parse | RawLiteral | Raw owned text |
|---|---:|---:|---:|---:|---:|---:|
| Morning Sketch `project.json` | 31,209 | 976 | 10 | 282 µs | 173 µs | 9,479 B |
| Event-like 1,000 | 74,781 | 6,001 | 2 | 1,068 µs | 819 µs | 44,780 B |
| Event-like 10,000 | 767,781 | 60,001 | 2 | 12,582 µs | 10,501 µs | 467,780 B |
| Event-like 100,000 | 7,877,781 | 600,001 | 2 | 123,983 µs | 97,486 µs | 4,877,780 B |
| Wide Array 100k | 200,001 | 100,001 | 1 | 7,110 µs | 5,259 µs | 100,000 B |
| Wide Object 100k | 1,200,001 | 100,001 | 1 | 44,435 µs | 12,167 µs | 800,000 B |
| ASCII String 7 MiB | 7,340,034 | 1 | 0 | 14,461 µs | 608 µs | 7,340,032 B |
| Escaped String 1m (`\\u0041`) | 6,000,002 | 1 | 0 | 18,256 µs | 124 µs | 1,000,000 B |
| Depth boundary 128 | 257 | 129 | 128 | 24 µs | 9 µs | 1 B |

The timings are one local Release observation, not a performance guarantee.
The process peak RSS was 147,120 KiB for the whole multi-fixture test process,
measured with Python `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss` while
running the already-built test binary. This includes source fixture buffers,
test runtime and allocator state; it is not attributable to one fixture or
one allocation category. `/usr/bin/time` was unavailable in this Nix
environment. For a fresh process using the same 7,877,781-byte/600,001-Node
event-like fixture, the explicit parser-only sample peaked at 79,296 KiB RSS
(128,505 µs parse), while the parser plus RawLiteral conversion sample peaked
at 147,008 KiB (128,178 µs parse plus 99,534 µs conversion). The harness builds
the input fixture in-process, and RSS includes that source buffer, test runtime
and allocator state; this is a paired process observation, not an allocation
breakdown. A separate run showed that the 100k-wide Object's conversion phase
is shorter than parsing; the converter's sort-index and child Task storage
are bounded by actual object/remaining Node counts, but may still use
substantial memory near the configured maximum. Hosts with tighter budgets
can choose smaller limits. Memory scarcity can still lead to detected
allocation failure or process-level OOM; the defaults do not guarantee
success on every Host.

Measurement environment: Linux x86_64, AMD Ryzen 9 5900X, kernel 6.18.64,
Rust/Cargo 1.85.1 in the repository Nix shell, Release profile. Wasmtime 51.0.0
was used for execution checks, not performance measurement. No browser WASM
runtime measurements were made.

## Parser Re-comparison and Corpus

The existing pinned `json-syntax 0.12.5` and `serde_json 1.0.154` comparison
was repeated in its isolated POC workspace using the same 100k event-like
input. The observed six samples, candidate feature differences and limits
are in [`../experiments/json-parser-poc/RESULTS.md`](../experiments/json-parser-poc/RESULTS.md).
The parser-only timings distinguish the candidates: `serde_json` is faster
than Functone in this fixture (about 94 ms versus 124 ms), while
`json-syntax` is slower (about 160 ms). Functone's Parser plus RawLiteral
conversion takes about 221–235 ms in the recorded observations. These are not
equivalent workloads: serde's `Value` drops duplicate entries, and neither
candidate's public parser-time options satisfy all configured token/depth/
Node caps together with Functone's exact spans, duplicate diagnostics and
number spelling. No production dependency or parser-selection change was
made.

The final JSONTestSuite run used pinned revision
`1ef36fa01286573e846ac449e8683f8833c5b26a` on Native and Wasmtime/WASI. Both
retained the prior result: `y_` 95 total (93 accepted, two intentional
duplicate-key rejections), `n_` all 188 rejected, and `i_` 10 accepted/25
rejected. Exact case details are in [`JSON_TEST_SUITE.md`](JSON_TEST_SUITE.md).

## Cross-Target Transcript and Checks

The H.2f Parser limit transcript encodes input, code, Stage, status, Completion,
limit kind/maximum/observed, optional SourceSpan and JSON Pointer presence as
length-prefixed UTF-8 and fixed-width little-endian integers. Its test-only
FNV-1a digest is `d0b876a90f8f173d`. The RawLiteral budget transcript encodes
the defaults, Node/text usage, resource error kind/maximum/used/requested/
observed, optional SourceSpan and absent JSON Pointer, plus rollback/reuse
results the same way; its FNV-1a digest is `3e3324345c6c7a48`. Both digests
match in Native and WASI. Existing H.2c, H.2d and
H.2e fixed transcript tests also pass in Native and Wasmtime/WASI. These
fixtures compare a bounded deterministic input set; they do not prove all
possible inputs equivalent.

H.2f checks were run with Rust 1.85.1. `cargo test --workspace`, strict
workspace Clippy, Project Debug/Release tests, Native/WASI fixed JSONTestSuite,
wasm32-unknown-unknown workspace compilation, and WASI Debug/Release Project
tests succeeded. The test suites include the existing H.2a–H.2e boundary,
round-trip, RawLiteral, rational and float tests. The Project production
dependency tree is only `functone-project -> functone-math`; no third-party
dependency or lockfile version was added/updated.
