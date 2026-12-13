# AI4c.2 — Stem Semantics & Multi-output Render

## Status

AI4c.2 is complete for the bounded Early CLI subset. AI4c.3 (Stem analysis
integration), AI4d, and the rest of AI4 remain unfinished. M5.1 remains
deferred: H.3g.8b.2 Step 3 is unstarted, F-H3G8A-01 is open, and H.3g/H.3/M5.1
are incomplete.

## Contract

`functone stems render FILE --request REQUEST.json --output-dir NEW_DIR`
accepts an independent CLI-only Stem Request v1. `functone schema
stem-request` returns its JSON Schema and example. The request identifies one
Graph and an ordered list of `{id,node_id,port_id}` selections. Only top-level
Audio outputs are supported, with the existing `audio` port. Empty lists,
unknown fields, duplicate JSON keys, missing/wrongly typed fields, unknown
versions, invalid IDs, collisions, unknown Nodes/Ports, and non-Audio outputs
are rejected. The JSON request is bounded to 1 MiB and 32 stems.

```json
{
  "stem_request_version": 1,
  "graph_id": "main",
  "stems": [
    {"id": "piano", "node_id": "piano", "port_id": "audio"},
    {"id": "bass", "node_id": "bass", "port_id": "audio"}
  ]
}
```

Stem IDs are 1–64 ASCII letters/digits, `_`, or `-`. Case-fold collisions and
Windows reserved device names are rejected. Filenames are exactly
`<id>.wav`; request paths are not accepted. Existing output directories are
never replaced. Full render is the default. A common exact half-open `--range`
is also accepted and uses full evaluation followed by a checked crop. Preview
is rejected. PCM16/PCM24 and standard/large Resource Profiles are supported;
PCM24 and standard are defaults.

Each result is a `node_tap`: a signal observed at a node in the original DAG.
Required upstream Audio, Control, Sidechain, and shared dependencies remain in
the evaluation. This is not Solo Render, Mix Contribution, Source Separation,
or a fixed Track. No Project Format fields are added. Arbitrary Node Taps can
overlap, include shared dependencies/effects, and have different channel
counts or frame extents; summing them is not guaranteed to reproduce Final
Output. Manifest reconstruction is `not_guaranteed` with reason
`arbitrary_node_taps`.

## Shared evaluation

The CLI reads the Project once, resolves the request once, performs the
existing validation/Preflight, prepares Composition Sequence and Sample
sources once, lowers one graph, and evaluates the requested roots in Request
order through a shared Runtime `MemoryRenderCache`. Output WAVs are encoded
one at a time from each root's Q4.28 buffer; encoded file contents are not all
held together in memory. Repeated taps remain repeated output artifacts but
may share the Runtime evaluation. No Cache behavior is persisted between CLI
invocations. Existing Cache Key and Exact/Pure/Impure contracts are unchanged.

The composition Preflight remains the existing full Composition plan, and
pre-materialized renderer sources may include work not required by a
particular root. Resource Summary is this conservative plan, not an observed
memory measurement. The CLI additionally limits total output channel frames
to 64,000,000 and WAV payload bytes to 256 MiB; duplicate tap artifacts count
again. Multi-root evaluation also caps the sum of retained full-root channel
frames at 64,000,000 before evaluating another root, bounding simultaneous
root buffers (cache/source buffers remain governed by existing limits).
Request and Stem ID limits are exposed by `functone limits --json` and
capabilities. The Request cap is 1 MiB, max stems 32, and ID cap 64 ASCII
bytes.

## Files and reports

The command writes staged WAVs and `manifest.json`, then creates a new
destination directory exclusively and hard-links WAVs followed by the
Manifest. The Manifest is the completion marker. On ordinary failures, files
created by the operation are cleaned up. This is not a whole-directory
crash-atomic transaction, durable publication guarantee, or concurrent-writer
atomicity guarantee. Existing paths, including symlinks, are not overwritten.

Manifest v1 records Project and Request SHA-256 of the exact input bytes,
Graph, render mode, profile, encoding, common range, request-ordered Stem
records, Resource Summary, Cache counters, diagnostics, and reconstruction
status. Each Stem record includes its relative WAV path, WAV SHA-256, byte
size, operation/node/port identifiers, sample rate, channels, native frame
count, frame-zero origin, output range, internal Q4.28 sample peak, and count
whose ties-to-even PCM conversion exceeds a PCM rail before encoder clamp.
Optional `--stats` describes the actual encoded WAV. Project hash alone does
not identify external Asset contents.

The JSON command report is `stems_render_report_version: 1`; it reports
success/failure, output directory, Manifest path/hash, Stem count, total WAV
plus Manifest bytes, output records, Resource Summary, and evaluation/cache
counters. Failed requests do not claim a completed artifact set.

## Verification evidence

The initial worktree was clean on `main`, at `0a1a5598d3ccf630e60645e9ca755af34d78072b`, matching the local `origin/main`. No external Git communication was used during initial checks.

Implemented automated coverage includes strict Request parsing, CLI Schema
and capabilities discovery, primitive roots matching independent AI4c.1
renders, Composition roots matching independent renders, exact range
agreement, Sample Renderer dependency loading, and a shared-cache hit across
selected roots. The WASI smoke harness also evaluates two roots through the
same cache and asserts shared Source reuse.

### Frequency of Blue observations

The five requested taps (`piano`, `bass`, `drums`, `balance`, `room`) all
rendered at 48 kHz, stereo, 1,536,000 frames each. PCM24 WAVs were 9,216,044
bytes each; the complete artifact set plus Manifest was 46,087,579 bytes, and
the Manifest was 7,359 bytes. The Runtime reported one graph lowering, 5
cache misses/renders and 7 cache hits. The shared Composition Preflight
reported 15,849,600 / 16,000,000 cumulative voice graph node frames and
15,360,000 / 16,000,000 intermediate channel frames. That is estimated
Composition usage, not an RSS measurement.

| Stem | Internal sample peak | PCM out-of-range | SHA-256 |
|---|---:|---:|---|
| piano | 0.2729008048772812 | 0 | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` |
| bass | 0.05050909146666527 | 0 | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` |
| drums | 0.4751080274581909 | 0 | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` |
| balance | 0.21652907878160477 | 0 | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` |
| room | 0.18276475369930267 | 0 | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |

Each artifact matched the independent AI4c.1 Node Output hash; `room` also
matched the established Frequency of Blue final WAV. The common exact range
8–12 seconds produced five WAVs totaling 5,765,009 bytes including the
Manifest. Each 4-second PCM frame payload exactly matched its corresponding
slice from the full output (1,152,000 payload bytes per stem). A separate
`one_shot` Sample Renderer plus Sequence Renderer request also completed.
The generated `piano.wav` was then analyzed by the unchanged Analysis Report
v1 CLI with spectral features, Loudness, and True Peak enabled; it reported
the same WAV SHA-256, 48 kHz, and 1,536,000 frames.

One Debug-build timing observation on the same machine and Project measured
the five-output batch at 22.740 s and five separate AI4c.1 invocations at a
combined 48.991 s (piano 7.906 s, bass 7.891 s, drums 7.936 s, balance
11.790 s, room 13.468 s). Each measurement includes process startup, Project
read/Preflight/source preparation, lowering, evaluation, and WAV output. This
single sequential observation is not a benchmark or performance guarantee.
The `--stats` Manifest was 7,359 bytes; the Exact Range Manifest was 4,789
bytes. Timing is not stored in the Manifest.

No listening assessment was performed. No external communications were used
for this trial.

### Regression and build checks

All four baseline render hashes matched:

| Fixture | Result |
|---|---|
| 32-bar Jazz, large profile | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` match |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` match |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` match |
| Frequency of Blue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` match |

Final verification on the implementation state:

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --locked`: passed; the new `stems_render` CLI
  integration suite passed all five tests.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed
  after the initial lint findings were resolved by grouping request/report
  inputs into structs.
- `cargo check --target wasm32-unknown-unknown` for the portable workspace
  crates and `cargo build --target wasm32-unknown-unknown -p functone-wasm
  --release`: passed.
- `cargo check --target wasm32-wasip1 -p functone-wasm --bin wasm-smoke`,
  WASI Release smoke build, and Wasmtime execution: passed. The smoke checks
  two cached roots and an upstream cache hit.
- `nix build .#functone`: passed after staging the added CLI module so the
  Git-backed flake source included it.
- `nix flake check`: command succeeded, but reported `running 0 flake checks`;
  it only evaluated output/derivation metadata. The package was built
  separately with `nix build`.
- `git diff --check` and staged diff checks: passed.

The WASI smoke executable is not the native CLI; it verifies the portable
Runtime shared-root cache behavior. No Native CLI WASI execution was attempted.

## Scope limits and follow-up

- Only top-level Audio output taps are accepted; Voice Graph internals,
  occurrence taps, Graph Instances, Solo Render, and Mix Contribution are not
  supported.
- Exact Range is full render then crop; Preview is unsupported.
- No alignment, padding, resampling, channel conversion, gain, or
  normalization is applied.
- No automatic linearity or additive-reconstruction analysis is attempted.
- Detailed time-domain/spectral/loudness analysis integration belongs to
  AI4c.3. Formal EBU Test Set verification remains open.
- AI4c.3 should consume this Manifest and add opt-in per-artifact analysis
  without changing Node Tap semantics. AI5 owns cross-invocation persistent
  Cache and broader Cache lifetime work.
