# AI6b.4a — Runtime DAG Last-Consumer Output Release

Status: **Complete; adopted as the first bounded AI6b.4 change.** This does
not complete AI6b.4 or AI6b. AI6b.4b Mix copy reduction and the conditional
Native authoring Profile remain undecided/not started.

## Decision

Adopt the evaluator-only release of a Runtime DAG node's output bundle after
its last reachable Input edge has been processed successfully. The deciding
measurement is T03 Final: median child Peak RSS fell by 122,288 KiB (24.6%)
with the same output SHA-256, unchanged Resource plan, and overlapping Wall / CPU
time ranges. This is a representative real Project and the RSS reduction is
well outside the observed run ranges. The benefit did not carry to T03's
multi-root cached render or the 192-second Jazz fixture; those limits are part
of the decision, not a reason to generalize the result.

## Implementation and ownership contract

`AudioGraph::render_signal` still builds the same backward-reachable set and
uses the same topological order. It now counts each edge whose destination is
in that set. After a node has rendered, its output bundle has passed the
existing type/port checks, and the bundle has been inserted into the local
evaluation map, the evaluator drops its cloned input arguments and consumes
that node's incoming-edge records. A source bundle is removed from the local
map only when the last such edge has succeeded. Since map entries contain the
whole output `Vec<SignalValue>`, all Ports of a node remain together until the
node's complete edge count reaches zero. Repeated use of one source in
different Input Ports counts as separate edges.

The requested root is retained until return, then the requested Port is cloned
as an `Arc` for the caller as before. Other `Arc` owners keep their existing
lifetime: an enabled Runtime Cache still retains cacheable bundles, and
multi-root rendering still shares those Cache entries within its render
request. Cleanup occurs only after successful Consumer evaluation. On an error,
the stack unwinds the local evaluation map as before; completed Cache inserts
and Cache statistics keep their prior behavior. Topological ordering, Input
ordering, Render Keys, Cache policy, Resource accounting, and DSP/Mix arithmetic
are unchanged.

The implementation is limited to `crates/functone-dsp/src/lib.rs`. It does not
change Mix's input cloning, Resource limits or estimates, the Runtime Cache
contract, Freeze, Persistent Cache, or output encoding.

## Verification of lifetime behavior

New unit coverage verifies that a multi-Port output bundle remains strongly
owned after the first of two Consumers and that both payloads are released
after the final edge. Graph-level coverage exercises a shared source connected
to two distinct Mix Inputs, cached and uncached renders, a requested root that
is an ancestor of a later requested root, and a failed downstream Mix. The
failure test confirms that successful upstream Cache entries remain reusable
and failed output is not inserted. Existing fanout/merge tests remain in place.
The T03 six-root case below exercises the actual multi-Stem Cache route and
checks its manifest against all WAV files.

Targeted tests:

```sh
cargo test -p functone-dsp evaluator_releases_output_bundle_after_its_last_input_edge --locked
cargo test -p functone-dsp evaluator_preserves_duplicate_inputs_requested_roots_and_cache_errors --locked
```

Both passed. `cargo test --workspace --locked`, strict Workspace Clippy,
`cargo test -p functone-cli --features render-profiling --locked`, and the
Native Release build also passed; see Verification below.

## Controlled Release comparison

Baseline source: `324edb7d4cc4220a75127f75fcd6df8b24c83a00`.
Baseline executable SHA-256:
`088142edc8f673cd1698b13a3b59f691f6bf52fbdb05b7b959c58feef53af522`.
Candidate executable SHA-256:
`f628aa3934ef7c2df72fc93b15b5cb15f0202cc012ec1777caaabf8ac10f134b`.

Both were Native Release binaries built with Rust/Cargo 1.85.1 on the same
NixOS x86_64 host (AMD Ryzen 9 5900X, Linux 6.18.67). The baseline executable
was copied aside before the candidate build. Each workload used a large-Profile
Preflight, PCM24 output, one warm-up per binary, then three independent child
processes per binary. The measured order alternated baseline/candidate by
iteration. Linux `wait4` supplied child Wall, user/system CPU, and `ru_maxrss`.
No allocator instrumentation or system memory settings were used. Successful
baseline and candidate plans were exactly equal. Output Hashes matched both
within and across binaries.

| Workload | Plan (`intermediate_channel_frames`; output) | Baseline Wall median [range] s | Candidate Wall median [range] s | Baseline CPU median [range] s | Candidate CPU median [range] s | Baseline Peak RSS median [range] KiB | Candidate Peak RSS median [range] KiB | Output / result |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| 16-Gain chain, 30 s mono | 24,480,000; 1,440,000 frames | 0.1633 [0.1609, 0.1644] | 0.1282 [0.1250, 0.1292] | 0.1617 [0.1592, 0.1626] | 0.1267 [0.1236, 0.1278] | 100,828 [100,828, 101,020] | 16,440 [16,440, 16,688] | 4,320,044 B; same SHA `9c111a6a…` |
| 3-Gain chain, 300 s mono | 57,600,000; 14,400,000 frames | 0.8063 [0.7982, 0.8672] | 0.8242 [0.8123, 0.8320] | 0.8005 [0.7936, 0.8575] | 0.8187 [0.8072, 0.8267] | 229,660 [229,580, 230,044] | 117,624 [117,624, 117,848] | 43,200,044 B; same SHA `ed971dd2…` |
| Four-branch Mix, 30 s mono | 8,640,000; 1,440,000 frames | 0.1098 [0.1061, 0.1103] | 0.1092 [0.1074, 0.1121] | 0.1084 [0.1043, 0.1087] | 0.1078 [0.1060, 0.1103] | 61,276 [61,276, 61,660] | 55,788 [55,668, 55,788] | 4,320,044 B; same SHA `f4088423…` |
| T03 Final, 62.3 s stereo | 113,546,560; 2,992,264 frames; 388 Notes; 5 Renderers | 6.9449 [6.9300, 6.9772] | 6.9675 [6.9655, 6.9884] | 6.9064 [6.8936, 6.9380] | 6.9244 [6.9234, 6.9488] | 496,312 [496,104, 497,408] | 374,024 [373,972, 374,264] | 17,953,628 B; identical SHA `bc5fb2f9…` |
| T03 six requested Roots | same plan/output as Final | 8.4841 [8.4665, 8.5103] | 8.5081 [8.4904, 8.6113] | 8.4399 [8.4245, 8.4526] | 8.4640 [8.4471, 8.5596] | 495,524 [494,760, 495,572] | 494,820 [494,480, 495,268] | 6 WAVs + Manifest; 101,826,163 B; same set SHA `c68366ee…`; manifest/WAV hashes consistent |
| AI5c repetitive Jazz, 192 s stereo | 92,160,000; 9,216,000 frames; 2,496 Notes; 6 Renderers | 2.4239 [2.3952, 2.4541] | 2.4264 [2.4229, 2.4357] | 2.4101 [2.3815, 2.4376] | 2.4132 [2.4043, 2.4216] | 516,700 [516,620, 517,468] | 517,244 [516,948, 517,264] | 55,296,044 B; same SHA `488fbaa7…` |

Because the 300-second chain's initial timings suggested a small slowdown, it
was repeated with seven alternating measured runs. Wall medians were 0.8151 s
[0.7998, 0.8442] baseline and 0.8242 s [0.8197, 0.8357] candidate; CPU medians
were 0.8081 s and 0.8172 s. Ranges overlap. The absolute Wall difference was
9.1 ms (about 1.1%); it is recorded as a small synthetic-chain difference and
not hidden. In contrast, T03 Final had overlapping timing ranges and a
122,288 KiB RSS reduction with non-overlapping RSS ranges. T03 multi-root
showed no useful RSS reduction because Cache-owned outputs remain live. The
192-second Jazz RSS is also unchanged within observed ranges.

`intermediate_channel_frames × 4` is only a cumulative logical Q4.28 payload
proxy, not live payload or RSS. `wait4.ru_maxrss` is a process high-water mark
that includes runtime, I/O and allocator-retained pages; these measurements do
not attribute RSS to an individual allocation or Clone. The single-host result
does not establish cross-platform behavior.

Raw samples and every run's plan, timing, RSS, output Hash and artifact details
are in [`benchmarks/ai6b4a/raw_results.json`](../benchmarks/ai6b4a/raw_results.json).
The seven-run repeat is in
[`benchmarks/ai6b4a/gain300_repeat.json`](../benchmarks/ai6b4a/gain300_repeat.json).
The comparison runner is
[`benchmarks/ai6b4a/compare_lifetimes.py`](../benchmarks/ai6b4a/compare_lifetimes.py).

Re-run with the same baseline binary and private T03 inputs:

```sh
nix develop -c python3 benchmarks/ai6b4a/compare_lifetimes.py \
  --baseline /path/to/baseline/functone \
  --candidate target/release/functone \
  --t03-project /path/to/T03/raindrop_afterimage.json \
  --t03-stems /path/to/T03/stems_request.json \
  --output /tmp/ai6b4a-results.json --runs 3
```

Use `--only gain_chain_3_300s --runs 7` to repeat the long-chain timing check.
Generated Projects, WAVs, manifests, and child logs use a temporary directory;
private trial inputs remain read-only.

## Canonical regression

The candidate Release binary reproduced the four AI5f canonical WAVs and all
five Frequency of Blue Stem WAV hashes. The Stem Manifest's hashes and file
sizes matched the generated WAVs. The Manifest itself is not counted as one of
the nine audio outputs. Its SHA-256 was
`7911a5baed8b6049ee4f7ad706061cfaaa85c217a0e4e8a4708a4456b69bd551`; the
same request with the baseline binary produced the identical Manifest hash,
and all nine audio outputs also matched the canonical hashes. The historical
AI5f artifact list recorded Manifest SHA-256
`310f89b31be3efa6da603d80975d78c5efdc1457ddadb96ef4582e97cba09ce8`; that
older Manifest hash differs for both binaries under this invocation, while
the current Manifest's per-WAV SHA/size entries match. The difference therefore
does not come from the last-consumer change. Detailed candidate results and
the baseline comparison are in
[`benchmarks/ai6b4a/canonical_regression.json`](../benchmarks/ai6b4a/canonical_regression.json),
using the unchanged expectations in
[`benchmarks/ai5f/canonical_hashes.json`](../benchmarks/ai5f/canonical_hashes.json).

## Verification

Executed for the adopted Production change:

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- `cargo test -p functone-cli --features render-profiling --locked` — passed.
- `cargo build --release -p functone-cli` — passed; candidate binary SHA above.
- CI-equivalent `wasm32-unknown-unknown` workspace check and WASM Release build — passed.
- WASI Release and debug `wasm-smoke` builds and both Wasmtime smokes — passed.
- `nix flake check` — passed; it ran **1** local check action. Incompatible systems omitted: `aarch64-darwin`, `aarch64-linux`, `x86_64-darwin`.
- `nix build .#functone --no-link` — passed.
- AI5f 4 WAV + 5 Stem audio Hash regression — passed; Stem Manifest/WAV integrity passed.
- Changed-path Rust tests for lifetime, duplicate Inputs, requested-root ownership, Cache and error behavior — passed.

No CI run was initiated. No old verification result was substituted for the
candidate's canonical audio or platform checks. Resource Profile values and
Resource rejection behavior were not changed.

## Remaining AI6b.4 work

This experiment does not reduce the cumulative Preflight estimate and cannot
release a Node output still owned by the Runtime Cache. The measured T03
multi-root result makes Cache lifetime a separate decision; do not shorten it
as part of this change. Mix input Deep Clone reduction remains a separate
experiment requiring its own before/after run. Do not infer that its benefit
has been measured here. Native authoring Profiles, Freeze, Persistent Cache,
and simultaneous-live-audio limits also remain separate decisions. AI6b.4 as a
whole remains in progress.
