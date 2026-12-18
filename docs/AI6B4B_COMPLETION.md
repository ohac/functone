# AI6b.4b — Runtime Graph Mix Borrowed Inputs

Status: **Complete; adopted as a separate AI6b.4 experiment.** AI6b.4 remains
in progress. Native authoring Profiles, simultaneous-live-audio limits,
Freeze, and Persistent Render Cache remain undecided or deferred.

## Decision

Adopt the narrow Graph Mix change. It replaces the per-input
`PositionedAudio::clone()` collection with a short-lived vector of frame
positions and borrowed `AudioBuffer` references, then calls the existing
`mix_in_range_refs` accumulation path. T03 Final, the 192-second Jazz project,
and a synthetic four-branch Mix all showed repeated Peak RSS reductions; their
WAV bytes and Resource plans remained identical. Wall and CPU measurements did
not regress on those workloads. The six-root T03 case showed only a small RSS
reduction because the Runtime Cache retains outputs; its timings were neutral.

## Implementation and contract

`render_node_outputs`, `AudioOp::Mix` now gathers `(start, &AudioBuffer)` for
each argument in its existing input order. `mix_positioned_refs` validates the
same flattened input-channel count and matrix shape as `mix`, derives the same
union range over nonempty positioned inputs, and delegates to
`mix_in_range_refs`. Empty inputs still select the zero-length range at frame
zero. The borrowed references end when Mix returns; AI6b.4a's last-consumer
release can then remove evaluator ownership normally.

This does not change Mix Matrix lowering, Mix coefficients, i128 accumulation
order, Q4.28 conversion, ties-to-even, saturation, output positioning,
Resource accounting, Render Keys, Cache policy, or diagnostics. Repeated
connections remain repeated input columns in the same order. No `PositionedAudio`
payload is deep-cloned by the Graph Mix arm. Existing borrowed/owned equivalence
coverage and a new Graph-level test cover shared Source, duplicate inputs,
different positions and lengths, a requested Mix root, a downstream root, and
cached and uncached evaluation.

## Controlled Release measurements

Baseline source: `3fc869a687d4a7cb0a6cdd04706f9c1380f3d8a6` (AI6b.4a).
Baseline Binary SHA-256:
`f628aa3934ef7c2df72fc93b15b5cb15f0202cc012ec1777caaabf8ac10f134b`.
Candidate Binary SHA-256:
`fabf52dc838f83fd8df2680d6e266d0f953e04d308032702c08ed8e5958a1833`.

Both are Native Release binaries built on NixOS x86_64, AMD Ryzen 9 5900X,
Linux 6.18.67, Rust/Cargo 1.85.1. Each case used one warm-up and three
alternating baseline/candidate measurements in independent child processes.
`wait4` measured Wall time, User/System CPU time and child Peak RSS. The
T03 six-root case received seven additional alternating runs because its first
RSS difference was small. The cgroup reported no CPU or memory cap. Resource
preflight was `large`; output was PCM24. Values below are median `[min, max]`.

| Workload | Same Resource plan: intermediate channel-frames; output frames | Wall seconds, baseline → candidate | CPU seconds (user + system), baseline → candidate | Child Peak RSS KiB, baseline → candidate | Output bytes / SHA-256 |
|---|---|---|---|---|---|
| Four-branch shared-Source Mix, 30 s mono | 8,640,000; 1,440,000 | 0.1053 [0.1049, 0.1124] → 0.0897 [0.0891, 0.0919] | 0.1040 [0.1036, 0.1109] → 0.0885 [0.0879, 0.0907] | 55,864 [55,732, 55,916] → 33,396 [32,996, 33,448] | 4,320,044 B; `f4088423…` both |
| T03 Final, 62.3 s stereo, 388 Notes / 5 Renderers | 113,546,560; 2,992,264 | 6.9291 [6.9249, 6.9366] → 6.8598 [6.8595, 6.8607] | 6.8921 [6.8909, 6.9009] → 6.8262 [6.8243, 6.8268] | 372,752 [372,620, 372,828] → 274,320 [274,108, 274,456] | 17,953,628 B; `bc5fb2f9…` both |
| T03 six requested Roots, 6 WAVs + Manifest | 113,546,560; 2,992,264 | 8.4866 [8.4741, 8.5057] → 8.4973 [8.4818, 8.5187] | 8.4392 [8.4319, 8.4499] → 8.4499 [8.4345, 8.4736] | 496,688 [496,284, 496,904] → 490,040 [489,800, 490,128] | 101,826,163 B; set SHA `c68366ee…` both |
| AI5c Jazz, 192 s stereo, 2,496 Notes / 6 Renderers | 92,160,000; 9,216,000 | 2.4468 [2.4104, 2.4507] → 2.2895 [2.2825, 2.2906] | 2.4338 [2.3976, 2.4358] → 2.2771 [2.2698, 2.2778] | 516,724 [516,724, 516,916] → 373,108 [373,108, 373,300] | 55,296,044 B; `488fbaa7…` both |

The four-branch Mix reduced median RSS by about 40%; T03 Final by 26%; and
192-second Jazz by 28%. Their observed RSS ranges do not overlap. For T03
six-root, seven additional runs gave baseline RSS 496,540 [496,424, 497,296]
and candidate 490,144 [489,672, 490,564] KiB, a repeatable but small 6,396 KiB
(about 1.3%) median reduction. Wall medians were 8.4791 [8.4728, 8.4962] s
and 8.4919 [8.4704, 8.5397] s; CPU medians were 8.4374 [8.4308, 8.4459] s
and 8.4477 [8.4286, 8.4841] s. The timing ranges overlap. Cache-held Node
outputs remain alive, limiting the improvement. No practical time regression
was observed on the requested workloads.

Gain-only control graphs, where Graph Mix is absent, remained effectively
unchanged: 16 Gains / 30 s RSS 16,504→16,620 KiB and Wall 0.1246→0.1271 s;
3 Gains / 300 s RSS 117,688→117,492 KiB and Wall 0.8120→0.8136 s. These
control differences are within the scale of process/allocation noise and do
not indicate a generalized renderer change.

Preflight values, code-derived payload quantities, and Peak RSS are distinct.
For example, `intermediate_channel_frames × 4` remains only a cumulative
logical Q4.28 proxy. `wait4.ru_maxrss` is a process high-water mark and cannot
attribute savings to one particular allocation. Full per-run plans,
measurements, output hashes, execution order, and manifests are in
[`benchmarks/ai6b4b/raw_results.json`](../benchmarks/ai6b4b/raw_results.json);
the additional six-root series is in
[`benchmarks/ai6b4b/t03_six_roots_repeat.json`](../benchmarks/ai6b4b/t03_six_roots_repeat.json).

## Canonical output comparison

The baseline and candidate each reproduced all four AI5f canonical WAV hashes
and all five Frequency of Blue Stem hashes. Both Stem Manifests matched their
WAV file hashes and sizes. The Manifest SHA-256 was identical between the
Binary runs (`7911a5ba…`). The per-output results are in
[`benchmarks/ai6b4b/canonical_comparison.json`](../benchmarks/ai6b4b/canonical_comparison.json),
using unchanged expectations from
[`benchmarks/ai5f/canonical_hashes.json`](../benchmarks/ai5f/canonical_hashes.json).

## Reproduction

Keep a baseline executable built from the baseline commit before rebuilding
the working tree. Use the private T03 Project and Stem Request paths supplied
by the operator; the files are read-only. From the repository root:

```sh
nix develop -c cargo build --release -p functone-cli --locked
nix develop -c python3 benchmarks/ai6b4a/compare_lifetimes.py \
  --baseline /path/to/3fc869a/functone \
  --candidate target/release/functone \
  --t03-project /path/to/T03/raindrop_afterimage.json \
  --t03-stems /path/to/T03/stems_request.json \
  --output /tmp/ai6b4b-results.json --runs 3 \
  --task AI6b.4b --comparison "Graph Mix borrowed payload candidate"
```

Use `--only T03_six_roots --runs 7` for the follow-up. The harness creates
synthetic projects and stores rendered files in a temporary directory; do not
place T03 source files or generated audio in the Engine Repository.

## Verification

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed, including 361 DSP unit tests and
  existing CLI graph, Resource, Cache, Stem and canonical-render integration
  coverage.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- Native Release build — passed; candidate Binary hash above.
- AI5f baseline and candidate 4 WAV + 5 Stem checks — passed; Manifest checked
  between both binaries under the same request.
- `cargo test -p functone-cli --features render-profiling --locked` — passed.
- `wasm32-unknown-unknown` workspace check and WASM Release build — passed.
- WASI Release and debug smoke builds with Wasmtime — passed.
- `nix flake check` — passed; 1 local check action executed. Excluded systems:
  `aarch64-darwin`, `aarch64-linux`, `x86_64-darwin`.
- `nix build .#functone --no-link` — passed.
- Formatting, benchmark-script smoke, JSON/hash consistency, relative Markdown
  links, and staged-diff checks — passed.
- No CI run was initiated; these checks were run locally for this candidate.

## Remaining work

AI6b.4b addresses only Graph Mix's per-input payload copy. It does not change
the Mix Matrix conversion path, the cumulative Resource plan, Cache lifetime,
or AI6b.4a's last-consumer behavior. Native authoring Profiles, simultaneous
live-audio limits, Freeze, and Persistent Render Cache remain separate future
decisions; AI5d remains Deferred. AI6b.4 as a whole remains in progress.
