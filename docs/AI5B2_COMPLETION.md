# AI5b.2 — Uncached Input Hash Elimination

## Scope and result

AI5b.2 removes Render-Key-only work when `AudioGraph` evaluates without a
`MemoryRenderCache`. The Runtime still validates node existence, ports, input
presence and typed signal compatibility before rendering. When a cache is
present, the same operation key parameters, ordered input hashes, output port,
environment and `RenderKey` construction are used as before. No Cache, DSP,
numeric, Resource, diagnostic, CLI, Project Format or audio-output contract
was changed. GM Source Runtime Reuse remains AI5b.3 and was not implemented.

AI5b.2 is complete. AI5b as a whole and AI5 remain incomplete.

## Starting state and environment

- Requested baseline: `0cbd26cd4401681ec9257d48bdd1a09c8df0f771`.
- Branch `main`; HEAD and local `origin/main` matched; tree clean.
- No external Git lookup was performed.
- Baseline source was exported to a temporary directory and built separately;
  the repository worktree was not reset, stashed or checked out.
- Linux 6.18.67 x86_64, Ryzen 9 5900X, Rust/Cargo 1.85.1, Native Release.
- Same Nix-pinned toolchain, machine and fixtures; regular OS page cache,
  sequential child processes, no concurrent builds during timed runs.
- Before/after normal binaries: `34755caa219ed900bf63ba65f63f6f2f085d20b7eab8d048f7f6cd10a07a47b4` /
  `eae0efcd3fecc5fe692e50712e3687c8bb7e6cbaacf8e9906bfcdda56ca91af1`.
- Before/after profiling binaries: `89273db852fa42d4be7d7a424b515b13ab5f5cb210a4e26cefc08b4040454b80` /
  `505b734d1926c2605fe3349f5a4ba004bb12eece5fa2988735c2a488bcaceb01`.

The existing Linux `wait4` harness used one warm-up and five measured trials
per workload. Runs were grouped by binary (baseline, then optimized), not
interleaved; therefore the observed speed changes include possible host drift.
Raw process timings, CPU, RSS, artifacts and hashes are preserved in
[`benchmarks/ai5b2`](../benchmarks/ai5b2/README.md).

## Code path and safety basis

Before the change, `AudioGraph::render_signal` computed `op_key` and built a
`Vec<AudioHash>` for every node before checking whether the optional Cache was
present. The `op_key` result and input-hash vector were only consumed by
`RenderKey::new`; repository search found no other consumer. `op_key` also
hashes PCM Source content into key parameters and creates parameter bytes, so
that Render-Key-only work was unnecessary on an uncached graph.

Now both `op_key` and ordered input-hash construction run inside the existing
`caching.as_ref().map(...)`. With no Cache, neither key-only calculation nor
the input-hash vector is created. `args` construction and all graph/input
validation remain before this branch and are unchanged. The render closure,
operation order and output-port selection are unchanged.

With a Cache—including a Cache supplied for an Impure operation—the previous
key calculation remains in the same node traversal and input order. Impure
Cache bypass, hit/miss accounting and insertion behavior were not changed.
Typed Audio, Control and Analysis signals use the same hash functions. Sampler
Audio inputs retain their source-rate hash special case. No key version or
field changed.

The profiler's existing `input_hash` phase now encloses only actual work. Its
`calls` is the number of node-level hash scopes; `units` is the number of input
signals hashed. Each input signal contributes one hash target, so `units`
also counts those targets. No new production counter was needed. The test-only
thread-local counter proves uncached renders hash zero input signals and
cached renders hash the expected signals; it is compiled only under `cfg(test)`.

## Hash scope and cache behavior

Representative profiled first measured trials:

| Workload | Before `input_hash` calls / signals / time | After calls / signals / time |
|---|---:|---:|
| FBlue single-root Full (W04) | 861 / 404 / 76.19 ms | no scope / 0 / 0 ms |
| FBlue shared five-Stem (W08) | 868 / 407 / 107.19 ms | 12 / 7 / 73.93 ms |

The seven remaining W08 hashes are required by the cached composition graph.
The removed W08 scopes are uncached Voice Graph evaluations performed while
preparing the shared stems. `render_key` remained 12 calls in W08 and measured
about 16 μs in both builds. W08 continued to report one graph lowering, seven
Cache hits, five misses and five renders. W04 has no Runtime Cache counters.

The uncached branch also skips `op_key`'s PCM Source content hashes and
temporary parameter bytes; those were Render-Key parameters, not Runtime
input-signal hashes, and were not included in the `input_hash` timing scope.
The Cache-enabled path retains them unchanged.

## Release performance comparison

Wall time is median `[min, max]`; CPU is median user/system seconds; RSS is
median process peak. Percent reduction is descriptive, not an isolated causal
estimate, because the full suites were not interleaved. All paired artifact
Hashes and sizes matched.

| Workload | Before wall s | After wall s | Change | Before → after user/sys s | RSS MiB |
|---|---:|---:|---:|---:|---:|
| FBlue Full | 1.302 `[1.293,1.325]` | 1.178 `[1.164,1.187]` | −0.124 s (9.52%) | 1.153/.144 → 1.043/.126 | 122.5 → 122.3 |
| FBlue Exact 8–12 s | 1.260 `[1.255,1.270]` | 1.149 `[1.144,1.165]` | −0.111 s (8.81%) | 1.132/.122 → 1.013/.128 | 122.9 → 122.7 |
| FBlue Preview 8–12 s | .175 `[.174,.177]` | .160 `[.159,.160]` | −0.015 s (8.58%) | .159/.015 → .146/.012 | 20.7 → 20.5 |
| Five Stems shared | 1.764 `[1.748,1.777]` | 1.715 `[1.701,1.727]` | −0.049 s (2.76%) | 1.587/.159 → 1.543/.156 | 123.0 → 123.1 |
| Afterglow Full | 3.772 `[3.761,3.781]` | 3.666 `[3.653,3.680]` | −0.106 s (2.80%) | 3.581/.160 → 3.471/.164 | 125.0 → 124.6 |
| Jazz 32-bar Full, large | 10.777 `[10.736,10.778]` | 10.599 `[10.534,10.624]` | −0.178 s (1.65%) | 10.273/.424 → 10.056/.464 | 240.5 → 240.0 |
| Five independent Stems, sequential total | 5.636 `[5.632,5.655]` | 5.293 `[5.280,5.315]` | −0.343 s (6.09%) | 5.104/.499 → 4.727/.514 | per-child max 123.3 → 122.9 |

The wall-time changes are consistent with removed work and clearly outside
the per-run ranges for the FBlue Full, Exact and Preview samples on this
recorded run. The 5-Stem shared result is smaller. These measurements do not
promise the same percentage on other machines or fixtures.

## Output regression

The plain Release harness retained the same 16 artifact keys and exact SHA-256
values before/after: the four established WAVs, five independent Stems, and
five Stems in the shared Manifest (including repeated trials). The W08 Cache
statistics also remained 1 lowering / 7 hits / 5 misses / 5 renders. These
four canonical hashes matched:

| Artifact | SHA-256 |
|---|---|
| Jazz 32-bar | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |
| FBlue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` |

The five Stem hashes matched both the Manifest values and actual WAV bytes:

| Stem | SHA-256 |
|---|---|
| piano | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` |
| bass | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` |
| drums | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` |
| balance | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` |
| room | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |

Profiling and non-profiling runs emitted identical artifacts.

## Tests and verification

- New `uncached_graph_skips_input_hashes_and_cached_graph_preserves_them`
  test: uncached Audio Source→Gain output is expected and hashes zero input
  signals; cached first/second renders hash one input per invocation, produce
  the same Q4.28 output, and report the original miss/hit counts; changing the
  source input misses and matches an uncached render.
- Existing typed Audio/Control dependency and input-change tests passed,
  including `typed_graph_rejects_audio_control_mix_and_hashes_control_dependencies`,
  `sampler_graph_hashes_controls_and_reuses_only_identical_results`, and
  `graph_cache_reuses_shared_nodes_and_impure_is_never_cached`.
- Full Workspace tests passed with default features and with
  `functone-cli/render-profiling`.
- Strict Workspace Clippy passed with and without `render-profiling`.
- AI5a harness benchmark passed for W02–W08 before/after and profiled W04/W08.
- Native plain and profiling Release binaries built; paired output hashes
  matched as above.
- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed.
- `nix develop -c cargo test --workspace --locked --features functone-cli/render-profiling` — passed.
- Strict Workspace Clippy passed with and without `functone-cli/render-profiling`.
- `wasm32-unknown-unknown` portable Workspace check and WASM Release build — passed.
- `wasm32-wasip1` portable Workspace check and WASI Release smoke build — passed.
- Portable `wasm32-unknown-unknown` and `wasm32-wasip1` checks with the
  `functone-dsp/render-profiling` feature — passed.
- `nix develop -c wasmtime run target/wasm32-wasip1/release/wasm-smoke.wasm` — passed (exit 0).
- `nix build .#functone --no-link` — passed.
- `nix flake check` — exit 0; the Functone check derivation was evaluated,
  but Nix reported `running 0 flake checks`. The package build above was run
  separately.
- `git diff --check` and staged diff check passed before commit.

## Roadmap

| Stage | Status |
|---|---|
| AI5a Performance Baseline & Profiling | Complete |
| AI5b.1 Phase Profiling & Reuse Survey | Complete |
| AI5b.2 Uncached Input Hash Elimination | Complete |
| AI5b.3 GM Source Runtime Reuse | Pending |
| AI5c Cache Identity & Invalidation | Pending |
| AI5d Persistent Render Cache | Pending |
| AI5e Selective Incremental Rendering | Pending |
| AI5f Iterative Workflow Verification | Pending |

H.3g.8b.2 Step 3 remains Not started; F-H3G8A-01 remains Open; H.3g, H.3
and M5.1 remain incomplete/deferred. AI5b.3 is not started.
