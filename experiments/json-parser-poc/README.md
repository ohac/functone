# JSON Parser Proof of Concept

This isolated Cargo workspace compares `json-syntax` and `serde_json` for
Functone M5.1-H.2a. It is an experiment, not the production parser and not a
parser selection decision.

The crate is intentionally outside the root Cargo workspace. Its dependencies
and lockfile do not affect `functone-project` or the production workspace.

## Reproduce

From this directory, using the repository's pinned Rust 1.85.1 toolchain:

```sh
cargo test --locked
cargo check --locked --target wasm32-unknown-unknown
cargo check --locked --target wasm32-wasip1
cargo test --locked --target wasm32-wasip1 --no-run
wasmtime target/wasm32-wasip1/debug/deps/parser_comparison-7be4ff7a3de6552e.wasm
cargo test --locked --target wasm32-unknown-unknown --no-run
```

The WASI test executable hash can change when the test source or compiler
changes; use the `parser_comparison-*.wasm` executable emitted by the preceding
build. The `wasm32-unknown-unknown` test is compile-only. WASI execution is a
separate runtime check using Wasmtime.

## Contents

- `Cargo.toml` and `Cargo.lock`: exact candidate versions and features.
- `tests/parser_comparison.rs`: shared lexical, duplicate-key, Unicode, span,
  strict-grammar, and depth checks, plus candidate-specific probes.
- `RESULTS.md`: observations, limits, dependency review, and a nonbinding
  recommendation.

No external test corpus is vendored. No production crate or public API is
changed here.
