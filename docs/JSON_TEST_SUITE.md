# H.2a.4 JSONTestSuite verification

This is an auxiliary compatibility check for the private Functone JSON
Lexer/Parser. It does not replace the Functone-specific parser tests, select
or add an external parser dependency, or define Project Format acceptance.

## Reproduction

- Upstream: <https://github.com/nst/JSONTestSuite>
- Pinned revision: `1ef36fa01286573e846ac449e8683f8833c5b26a`
- Upstream license at that revision: MIT, copyright Nicolas Seriot (2016).
- Corpus directory: `test_parsing/` (318 files); the corpus is not vendored.
- Tested with Rust/Cargo 1.85.1.

Fetch the fixed revision and run the optional test harness:

```sh
git clone --filter=blob:none --no-checkout https://github.com/nst/JSONTestSuite.git /tmp/json-test-suite
git -C /tmp/json-test-suite fetch --depth 1 origin 1ef36fa01286573e846ac449e8683f8833c5b26a
git -C /tmp/json-test-suite checkout --detach 1ef36fa01286573e846ac449e8683f8833c5b26a
FUNCTONE_JSON_TEST_SUITE=/tmp/json-test-suite cargo test -p functone-project optional_json_test_suite_corpus -- --nocapture
```

For the same corpus under Wasmtime, build the test binary for WASI and run the
generated `functone_project-*.wasm` with the corpus directory preopened:

```sh
cargo test --target wasm32-wasip1 -p functone-project --no-run
wasmtime run --dir /tmp --env FUNCTONE_JSON_TEST_SUITE=/tmp/json-test-suite target/wasm32-wasip1/debug/deps/functone_project-<hash>.wasm
```

The harness is a `#[cfg(test)]` test and uses only the pinned external files
when `FUNCTONE_JSON_TEST_SUITE` is set. Normal workspace tests do not access
the network or filesystem for this corpus.

## Results

At the pinned revision, the harness observed:

| Prefix | Count | Result |
|---|---:|---|
| `y_` | 95 | 93 accepted; 2 rejected by Functone's stricter duplicate-key rule |
| `n_` | 188 | All 188 rejected |
| `i_` | 35 | 10 accepted and 25 rejected; classification is implementation-defined |

The two intentional differences from the upstream `y_` expectation are
`y_object_duplicated_key.json` and
`y_object_duplicated_key_and_value.json`. The Project Format contract rejects
duplicate decoded Object keys, while JSONTestSuite uses a general JSON parser
acceptance classification that permits these examples. The Parser reports
`duplicate_key`; the harness classifies these separately and does not treat
them as implementation defects. No `n_` input was accepted. The `i_` outcomes
are reported as counts only; they are not treated as a normative pass/fail
classification.

No resource-limit outcome occurred in this corpus under the initial limits.
The corpus does not prove behavior for arbitrary input or allocation failure.

## H.2f final regression

The same pinned revision was rerun for H.2f after finalizing `JsonLimits`, on
Native and under Wasmtime 51.0.0/WASI. Both runs produced the same class counts
and classifications as above:

- `y_`: 95 total, 93 accepted and the same two documented duplicate-key
  rejections; no other Functone-specific difference.
- `n_`: all 188 rejected.
- `i_`: 10 accepted and 25 rejected, with the suite's implementation-defined
  classification.
- No resource-limit case was encountered under the initial defaults.

The Native command was
`FUNCTONE_JSON_TEST_SUITE=/tmp/json-test-suite cargo test -p functone-project optional_json_test_suite_corpus -- --nocapture`.
The WASI test binary was run under Wasmtime with `/tmp` preopened and the same
environment variable. The test printed identical counts and the same exact
two strict-duplicate filenames. This is a comparison of the fixed corpus,
not a proof of equivalence for every input or target allocation outcome.
Initial defaults and performance observations are in
[`H2F_RESOURCE_LIMITS.md`](H2F_RESOURCE_LIMITS.md).

## Parser comparison context

The isolated H.2a.1 `json-syntax` and `serde_json` comparison remains in
[`../experiments/json-parser-poc/RESULTS.md`](../experiments/json-parser-poc/RESULTS.md).
Those candidate results were not folded into the production crate or lockfile.
This H.2a.4 run validates the Functone-owned implementation against the pinned
corpus; it does not re-run the old candidate comparison. Functone-specific
tests additionally check exact number lexemes, all-level decoded-key
duplicates and spans, bounded iterative parsing, Node/depth accounting,
pointer locations, and Arena invariants.
