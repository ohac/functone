# JSON Parser Proof of Concept Results

## Purpose and decision status

This proof of concept compares parser capabilities for H.2a only. It does not
select a production parser. Candidate types do not appear in the production
crate, and all dependencies are isolated in this directory's lockfile.

Test commands ran with `rustc 1.85.1 (4eb161250 2025-03-15)` and Cargo 1.85.1.
The experiment was compiled with the same toolchain used by the workspace.

## Candidates

### `json-syntax`

- Tested version: `0.12.5`, exact-pinned.
- Features: `default-features = false`; no optional features enabled. The
  crate's core parser is available without the optional Serde, serde_json, or
  canonicalization integrations.
- Declared MSRV: Rust 1.71.0. It compiled and its tests ran using Rust 1.85.1.
- License: MIT OR Apache-2.0.
- Direct dependencies resolved by the POC: `decoded-char 0.1.1`, `hashbrown
  0.12.3`, `indexmap 1.9.3`, `json-number 0.4.10`, `locspan 0.8.2`,
  `locspan-derive 0.6.0`, `smallstr 0.3.1`, `smallvec 1.16.6`, and
  `utf8-decode 1.0.1`.
- Important transitive dependencies include `ahash 0.7.9`, `getrandom
  0.2.17`, `libc 0.2.191`, `once_cell 1.21.4`, `lexical 7.0.5` and its
  `lexical-*` components, and the `proc-macro2` / `quote` / `syn` procedural
  macro chain. Optional `contextual`, `ryu-js`, `serde`, and `serde_json`
  dependencies were not activated.
- Unsafe: the library and `json-number` contain internal unsafe blocks; this
  does not introduce unsafe code in Functone. The resolved tree also includes
  `getrandom` and `libc` through `hashbrown` → `ahash`; the `runtime-rng`
  feature is not enabled by this resolution. WASI runtime tests passed, but
  browser-style WASM execution was not tested.
- Maintenance: `0.12.5` is the Rust-1.85-compatible line verified here. The
  current `0.13.1` package metadata declares Rust 1.96, so using a later line
  would require raising the workspace MSRV. Pinning `0.12.5` would make
  security and bug-fix updates dependent on a compatible upstream release or a
  deliberate MSRV decision.

The parser exposes an iterative RFC 8259 parser, ordered object entries that
retain duplicates, lexical number buffers, a CodeMap for fragments, and
byte-based parse errors. The 0.12.5 implementation was compiled on all tested
targets. Its public `Parse` entry points construct the complete `Value` and
CodeMap; there is no public callback for enforcing depth, token-length, or
node-count limits during construction.

### `serde_json`

- Tested version: `1.0.154`, exact-pinned.
- Features: default features disabled; explicitly enabled `std`,
  `arbitrary_precision`, `raw_value`, and `preserve_order`.
- Declared MSRV: Rust 1.71. The compatible exact Serde version used by this
  POC is `serde 1.0.220` (declared MSRV 1.56), with `serde_core 1.0.220`.
  The full locked dependency set compiled and ran under Rust 1.85.1.
- License: MIT OR Apache-2.0.
- Direct dependencies: `serde 1.0.220`, `serde_core 1.0.220`, `itoa 1.0.19`,
  `memchr 2.8.3`, and `zmij 1.0.23`. The `preserve_order` feature adds
  `indexmap 2.14.2`, `equivalent 1.0.3`, `hashbrown 0.17.2`, and `foldhash
  0.2.0` (Zlib license). `raw_value` and `arbitrary_precision` add no separate
  crates.
- Unsafe: `serde_json` uses internal unsafe code, including its borrowed
  `RawValue` representation. The POC itself contains no unsafe code.
- Maintenance: active upstream releases and the latest version tested here
  remain compatible with Rust 1.85. Pinning the parser alone does not pin the
  whole Serde stack; the POC pins Serde and commits a separate lockfile so the
  tested dependency set is repeatable.

`preserve_order` preserves map order but does not preserve duplicate entries.
The normal `Value` model collapses duplicate keys. `arbitrary_precision`
preserves a broad number representation and `-0` in this version, but it does
not preserve every lexical spelling: for example, `1e0` and `1E0` display as
`1e+0`, and `1e400` displays as `1e+400`. A generic custom visitor observes
large/fractional numbers through serde_json's private in-band Number map
representation; an ordinary object with the marker key can have the same
visitor-visible shape. `RawValue` retains a raw slice, but does not provide
object-key/value byte offsets or recursive duplicate diagnostics.

## Requirement comparison

`PASS` means directly demonstrated in the configured candidate. `CONDITIONAL`
means an adapter could meet part of the need but adds material work or a limit.
`FAIL` means the tested approach misses a mandatory condition. `UNVERIFIED`
means the test did not establish the property.

| Requirement | json-syntax 0.12.5 | serde_json 1.0.154 | Evidence / qualification |
|---|---|---|---|
| Strict JSON syntax | PASS | PASS | Invalid number forms, comments, trailing comma, single quotes, unquoted keys, malformed escapes, unterminated values, multiple roots, empty input, and invalid whitespace rejected. |
| Valid root scalars | PASS | PASS | Parsing JSON scalar syntax is separate from the Project root-object check. |
| Complete number-token bytes | PASS | FAIL | All requested tokens, including `1e400`, long integer/fraction/exponent, and nested tokens, matched exactly only in json-syntax. |
| `-0` token retention | PASS | PASS | json-syntax retains the token; serde_json 1.0.154 `Number` display retained `-0`. |
| Every spelling (`E/e`, plus, zeros) | PASS | FAIL | serde_json normalizes exponent spelling, e.g. `1E0` → `1e+0`. |
| Oversized integers / non-finite f64 lexemes | PASS | CONDITIONAL | Both parse JSON-number syntax; serde_json retains a normalized representation under `arbitrary_precision`. |
| Object order and duplicate entry retention | PASS | FAIL | json-syntax stores an ordered entry list; serde_json `Value` last-wins even with `preserve_order`. A custom visitor can collect entries but collides with arbitrary-precision's in-band Number map. |
| Duplicate detection after key decoding | PASS | CONDITIONAL | json-syntax exposes decoded ordered keys; Rust-side duplicate detection is still needed. A custom serde visitor can inspect keys, but the complete combination with arbitrary-precision has the marker ambiguity. |
| Unicode-escape / surrogate duplicate cases | PASS | CONDITIONAL | json-syntax decodes escaped keys and preserves each occurrence. serde_json MapAccess can decode keys but does not supply their byte positions and has the Number-map issue. |
| Key Source Span | PASS | FAIL | json-syntax CodeMap exposes key fragment byte spans including quotes. serde_json has no public per-key byte offset. |
| Value Source Span | PASS | FAIL | json-syntax CodeMap exposes value/container fragment byte spans. serde_json error line/column and RawValue text are not per-value source spans. |
| Strict Unicode and UTF-8 | PASS | PASS | Invalid UTF-8, bad escapes, isolated surrogates, invalid pairs, and unescaped controls rejected. Prechecking bytes with `str::from_utf8` yields `valid_up_to` and `error_len`. |
| BOM behavior | PASS | PASS | Both reject a UTF-8 BOM prefix; final Project policy remains unchanged. |
| Parser error byte location | PASS | CONDITIONAL | json-syntax errors expose byte position. serde_json reports line/column, requiring conversion and still not supplying general token spans. |
| Pre-parse input-byte limit | CONDITIONAL | CONDITIONAL | A wrapper can reject `bytes.len() > limit` before either parser is called. |
| Configurable depth limit during parse | FAIL | CONDITIONAL | json-syntax is iterative and handled depth 512 but exposes no limit hook. serde_json has a fixed recursion guard around depth 128; an external Visitor can impose a lower limit, not raise/configure the parser's internal guard. |
| Number-token byte limit during parse | FAIL | FAIL | Both accept 4,097-byte tokens and expose no limit hook before the token is buffered. A pre-scan or parser modification would be needed. |
| Node-count limit before full tree | FAIL | CONDITIONAL | json-syntax returns the completed tree; its `volume()` count is post-parse. serde_json streaming `Visitor`/`MapAccess` can abort a custom model during traversal, but number representation and marker collision complicate one uniform model. |
| Resource-limit vs syntax error distinction | CONDITIONAL | CONDITIONAL | A wrapper can use a separate limit error; neither candidate provides Functone's final Diagnostic/Validation status integration. |
| Rust 1.85 | PASS | PASS | Actual Rust/Cargo 1.85.1 native compilation and tests. |
| Native | PASS | PASS | POC compiled and 23 integration tests passed. |
| `wasm32-unknown-unknown` | PASS (compile) | PASS (compile) | `cargo check` and test harness `--no-run` succeeded; no runtime execution. |
| `wasm32-wasip1` | PASS | PASS | `cargo check` and test harness compile succeeded; Wasmtime ran all 23 tests. |

### Test inputs covered

Number tests included the requested lexical set, 256-digit integers, long
fractions and exponents, nested values, and string-vs-number distinction.
Duplicate-key cases covered direct repeats, `\u0067ain`, `あ` versus
`\u3042`, literal and escaped surrogate-pair keys, three occurrences, nested
objects, empty and digit-only keys, case differences, normalization differences
and serde_json's private marker-looking key.

Unicode tests covered valid direct UTF-8, valid escapes and surrogate pairs,
invalid start/continuation bytes, overlong encodings, truncated sequences,
UTF-8 encoded surrogate values, isolated high/low surrogates, invalid pairs,
bad escapes, controls, CRLF/LF and BOM. Grammar tests covered strict number
forms, JSON5-like syntax, malformed containers, root scalars, multiple roots,
empty input and disallowed whitespace.

## Resource-limit assessment

The input-byte limit is inexpensive and exact: check the byte slice length
before converting to `&str` or invoking the backend. `std::str::from_utf8`
can then classify malformed byte sequences without lossy replacement.

json-syntax's parser uses an explicit heap stack rather than recursive descent,
so parser nesting itself did not overflow at tested depth 512. However, it
builds the full `Value`, each object's lookup index, and CodeMap before
returning. A 128-depth cap, a 4,096-byte token cap, and a one-million-node cap
cannot be enforced before those allocations through the public API. Traversing
the completed value to check limits is too late for the requirement. The
recursive ownership/drop behavior of arbitrarily deep completed values was not
stress-tested at extreme depth; a depth cap remains necessary.

serde_json's recursive deserializer has a built-in depth guard (the tested
configuration accepted 127 nested arrays and rejected 128+). A custom visitor
can count nodes while consuming map/sequence entries and can stop model
construction. That is useful, but it does not expose byte offsets, and
arbitrary-precision numbers arrive at generic visitors using a private map
protocol. Its number-token limit also arrives too late for a visitor because
the token has already been scanned/buffered.

A pre-scanner could enforce number lengths and count tokens, but it must skip
JSON strings, escapes and Unicode correctly and distinguish keys from values
if it wants exact node counts. This duplicates a significant portion of the
lexer. A custom `json-syntax` adapter that reimplements the private container
parser would similarly couple to internals. A small source-indexing pass after
json-syntax parsing is much less work than a full grammar parser and can
associate existing CodeMap fragments with Project paths.

## Dependency, platform and maintenance notes

The POC lockfile resolves current compatible transitive versions as of the
recorded lock. Both candidates compile for native and the two requested WASM
targets with Rust 1.85.1. `wasm32-unknown-unknown` was compile-only; Wasmtime
executed the 23-test suite under WASI. This does not establish browser-runtime
behavior.

Both candidate families contain internal unsafe code. `functone-project` can
continue to forbid unsafe in its own code; this is a dependency-audit item, not
a change to that policy. The json-syntax dependency set is larger and includes
old `hashbrown 0.12` / `ahash 0.7`, a separate number parsing/formatting stack,
and a procedural-macro crate. serde_json has a smaller runtime tree, but its
ordered-map feature adds `indexmap`/`hashbrown` and does not solve duplicates.
Both dependency sets use permissive MIT/Apache terms, with `foldhash` using
Zlib; review the exact locked SBOM before production adoption.

Neither candidate depends on filesystem or networking for parsing. `json-syntax`
does resolve `getrandom`/`libc` transitively through `ahash`/`hashbrown`; the
resolved `ahash` features did not enable `runtime-rng`, and the WASI tests
passed. The `wasm32-unknown-unknown` proof is compilation only, so no browser
runtime claim is made.

## Adapter and implementation cost

### json-syntax

- Convert its ordered `Value` and CodeMap into a Functone-owned raw JSON tree;
  do not expose crate types publicly.
- Walk objects in order, compare already-decoded keys, and retain the first
  occurrence plus every duplicate span for Diagnostic construction.
- Map each parser fragment offset to `SourceSpan`; CodeMap key spans include
  the quotes. Build JSON Pointer from the traversal path.
- Keep exact number bytes from `NumberBuf` until H.2b/H.2c typed conversion.
- Enforce the input limit before parse. To enforce depth, node and numeric
  token limits during parse requires upstream API support, a compatible fork,
  or a pre-lexer. Post-parse checks are not equivalent.
- Converting to a distinct Functone tree copies decoded strings and numeric
  buffers and allocates nodes while the parser tree/CodeMap still exist. Peak
  memory can approach both representations at once. Reusing parser-owned
  values internally reduces copies but entangles the Data Model with an
  external crate and still leaves limit injection unresolved.

### serde_json

- A custom recursive Serde Visitor can preserve entries into `Vec` and count
  nodes while receiving them; `serde_json::Value` is unsuitable because it
  collapses duplicates.
- Exact numeric tokens need either a trusted private representation or raw
  source slices. `Number::to_string()` does not retain every spelling. RawValue
  keeps text but a second scan is needed to identify its starting offset and
  to recursively visit nested members.
- Object key and value spans need an independent scanner/index. Serde's public
  Visitor/MapAccess interface has no source byte offset; reparsing substrings
  by searching is ambiguous for repeated keys/values.
- A streaming Visitor can enforce a node budget while building a custom model.
  Token length must be checked before arbitrary-precision buffering, which
  needs a pre-scanner or upstream hook. The built-in depth cap is fixed rather
  than a caller-supplied resource setting.
- RawValue avoids copying each captured substring but retains a borrow into
  the entire input buffer. A recursive raw-subtree strategy can reparse bytes
  repeatedly; a separate tree requires allocations/copies.

## Recommendation (not an adoption decision)

For a backend-only experiment, `json-syntax 0.12.5` is the stronger fit: it
directly demonstrated exact number-token preservation, duplicate retention,
decoded key access, and byte spans, with native and WASM-target compatibility
on Rust 1.85.1. serde_json is attractive for its broader ecosystem and visitor
model, but the tested public APIs do not provide the combined lexical,
duplicate, and location contract without private-marker handling and an
additional scanner.

Neither candidate meets the agreed condition of parser-time resource limits
for depth, number-token length and node count through its public API. Therefore
H.2a does **not** recommend formal adoption yet. The least costly next evidence
would be to ask whether upstream `json-syntax` can expose bounded parse
callbacks/options (or to prototype a small adapter against a local compatible
patch) and measure peak memory when converting the parser value to an owned
Functone tree. If these are unacceptable, compare a dedicated event/streaming
parser or a limited independent lexer/parser. Do not add a dependency to
`functone-project` until that review selects an approach.

## Reproduce commands and results

Commands executed from this directory:

```sh
rustc --version
cargo --version
cargo test --locked
cargo check --locked --target wasm32-unknown-unknown
cargo check --locked --target wasm32-wasip1
cargo test --locked --target wasm32-wasip1 --no-run
cargo test --locked --target wasm32-unknown-unknown --no-run
wasmtime target/wasm32-wasip1/debug/deps/parser_comparison-<build-hash>.wasm
```

Results: 23/23 native integration tests passed; 23/23 tests passed under
Wasmtime/WASI; both WASM targets passed compile checks and test-harness builds.
The POC was not executed on `wasm32-unknown-unknown`. No external corpus was
used. No production parser, dependency, API or resource-limit default was
selected.

## Upstream references

## H.2f re-comparison and performance sample

The isolated candidates were re-run at their original lockfile versions and
features; no production dependency changed. The timing harness is an ignored
release test, `h2f_candidate_parser_timing_fixture`, and is reproduced with:

```sh
cargo test --manifest-path experiments/json-parser-poc/Cargo.toml --locked --release h2f_candidate_parser_timing_fixture -- --ignored --nocapture
```

It parses the same deterministic 100,000-event-like JSON text (7,877,781
bytes, 600,001 JSON Values) three times per candidate in two fresh test
processes. Local run timings in microseconds were:

| Candidate | Three-run values | Median |
|---|---:|---:|
| `json-syntax 0.12.5` + Value/CodeMap | 235,434; 162,355; 153,110; 248,768; 158,436; 156,082 | 160,395.5 |
| `serde_json 1.0.154` + `Value` | 135,501; 91,775; 90,623; 139,311; 93,058; 94,541 | 93,799.5 |

These are exploratory timings, not benchmark guarantees. They differ from
Functone's work: `json-syntax` builds a CodeMap and a parser Value, while the
serde Value collapses duplicate keys and does not retain spans or original
number spelling. In the same release harness, Functone parsed that fixture in
approximately 123 ms and converted it to RawLiteral in approximately 98–112
ms, additionally checking decoded-key duplicates, keeping spans and exact
number lexemes, and constructing the owned normalized arena. This is not an
apples-to-apples ranking: Functone's parser+RawLiteral combined work is about
221–235 ms in those observations. No candidate meets the parser-time cap and
combined duplicate/span/lexeme requirements through the candidate APIs. The
original choice of the in-house parser remains justified by behavior and
limit placement, not by speed.

Separate direct-test-process peak RSS readings were 147,120 KiB for the
Functone multi-fixture harness and 181,832 KiB for the POC candidate harness.
Python `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss` measured each process.
These harnesses do not have identical allocation lifetimes, and the readings
include source generation and test runtime; they are contextual measurements,
not a fair memory comparison or an allocation breakdown. Both measurements
ran in Release on Linux x86_64 (AMD Ryzen 9 5900X, NixOS kernel 6.18.64), Rust
1.85.1. Wasmtime was 51.0.0. Browser/WASM runtime performance was not measured.

The final pinned JSONTestSuite run is documented in `docs/JSON_TEST_SUITE.md`.
Native and WASI outcomes retained the H.2a counts and the two known strict
duplicate-key differences.

- [`json-syntax 0.12.5` package metadata and source](https://crates.io/crates/json-syntax/0.12.5)
- [`json-syntax` 0.12.5 manifest](https://raw.githubusercontent.com/timothee-haudebourg/json-syntax/v0.12.5/Cargo.toml)
- [`json-syntax` 0.12.5 parser source](https://github.com/timothee-haudebourg/json-syntax/tree/v0.12.5/src)
- [`serde_json 1.0.154` package metadata](https://crates.io/crates/serde_json/1.0.154)
- [`serde_json 1.0.154` number representation source](https://github.com/serde-rs/json/blob/v1.0.154/src/number.rs)
- Exact resolved versions, checksums and active features are recorded in this experiment's `Cargo.lock` and `Cargo.toml`.
