# AI5f — Iterative Workflow Verification

Status: **Complete** for the current bounded Early CLI workflow. AI5 is
complete for that scope. AI5d Persistent Render Cache remains Deferred and
unimplemented; AI6 was not started.

## Scope and method

Baseline: `5ae47cf0e9c4edb0d9b8e6073d63c0f0cbe605b4` (`main`, initially equal
to local `origin/main`, clean). This milestone added no Production code. The
Native Release harness `benchmarks/ai5f/run_workflows.py` reuses the AI5c
fixture builder and per-child `wait4` measurement, and writes only compact
JSON to the requested output path. Every candidate Project, WAV, Stem,
Manifest and Analysis Report is created below a temporary directory and is
removed after the run. The harness was run with the normal Release binary and
the opt-in profiling Release binary for the GM percussion spot check.

Re-run from the repository root after building the ordinary CLI and, if
desired, the profiling CLI:

```sh
nix develop -c cargo build --release -p functone-cli
nix develop -c env CARGO_TARGET_DIR=/tmp/functone-profiled cargo build \
  --release -p functone-cli --features render-profiling
nix develop -c python3 benchmarks/ai5f/run_workflows.py \
  --binary target/release/functone \
  --profiled-binary /tmp/functone-profiled/release/functone \
  --output /tmp/ai5f-results.json
```

The second binary must actually have been built with the profiling feature;
use a separate `CARGO_TARGET_DIR` when building it so the ordinary binary is
preserved. A Native Release canonical render/hash pass is available with:

```sh
nix develop -c python3 benchmarks/ai5a/run.py \
  --binary target/release/functone \
  --output /tmp/ai5f-canonical-hashes.json \
  --runs 1 --warmups 0 --workloads W02-W08
```

The AI5f workflow pass is a functional integration run, not a repeated
benchmark: no warm-up or repeated trials were performed. Timings below are
single-process observations from this host. Linux `fork`/`wait4` records each
child's wall, user/system CPU and Peak RSS independently. OS page cache was
left in its normal state. The overall 19.65 seconds is the sum of 61 CLI
processes and includes the 192-second Project's Full Renders; it excludes
human and LLM decision time. The maximum child Peak RSS was 517,348 KiB.
Do not treat this as an across-machine guarantee or a stable median.

Environment: x86_64 Linux, kernel 6.18.67, 24 logical/affinity CPUs, host
memory 62.7 GiB (51.7 GiB available at start), no cgroup memory cap reported,
Rust and Cargo 1.85.1, Native Release, ordinary system page cache. Binary SHA-256:
`0b8e5cb8d67ef96aa5582b0fd1d8ade1874fcbb4be91dae8dbf742dabb0d35dd`.
Project workloads used the `large` profile where applicable. Measurement
metadata and individual process records are in
[`../benchmarks/ai5f/results.json`](../benchmarks/ai5f/results.json); final
canonical render regression is in
[`../benchmarks/ai5f/canonical_hashes.json`](../benchmarks/ai5f/canonical_hashes.json).

## F1–F8 results

### F1 — iterative Gain adjustment

Used `examples/early_cli/sine_gain_project.json`, mono PCM24 at 48 kHz,
48,000 frames, full-file WAV-domain analysis with Loudness and True Peak. This
fixture's signal path is linear and has no compressor, limiter or other
nonlinear effect. Two managed temporary Project edits changed final Gain from
0.5 to 0.7 and then 0.9. The source Project was restored and re-rendered to
its original hash.

| Gain | Peak dBFS | RMS dBFS | Integrated LUFS | True Peak dBTP | WAV SHA-256 |
|---:|---:|---:|---:|---:|---|
| 0.5 | -7.958801 | -10.969100 | -11.652172 | -7.951458 | `4d42c245…` |
| 0.7 | -5.036240 | -8.046539 | -8.729611 | -5.028897 | `5e2760f6…` |
| 0.9 | -2.853350 | -5.863650 | -6.546722 | -2.846007 | `bc99faaa…` |

Measured changes were +2.92256 dB for 0.5→0.7 and +2.18289 dB for 0.7→0.9
(using the Peak dB values); theoretical linear Gain changes are
`20 log10(0.7/0.5)` = +2.92256 dB and `20 log10(0.9/0.7)` = +2.18289 dB.
The small second-step difference reflects PCM quantization/measurement
rounding; RMS and LUFS also rose approximately with gain. Peak stayed below
0 dBFS and no PCM rail count was reported. Decision: accept as a successful
linear-level experiment only; it says nothing about musical quality or
behavior through nonlinear processing.

### F2 — Note amplitude and pitch iteration

Inspected the Jazz 32-bar fixture, selected `piano_a` Note `a-c1-0-1`, and
used Semantic Edit v1 with SHA-256 preconditions and dry-run to halve its
amplitude, then transpose it by one semitone. Each candidate was validated,
Preview-rendered as PCM24, and analyzed over the same WAV-local 0–2 s interval
with a 100 ms time-domain window. The source Project was untouched. Restoring
the original fixture produced the canonical Jazz WAV hash. Candidate previews
changed; edits are limited to the selected authored Note Definition, while
audible effects outside a nominal interval are not generally guaranteed to
remain identical when tails/history are involved.

### F3 — GM Percussion iteration

Rendered the repeated-kick percussion example, semantically scaled the
`kick` Note amplitude to 0.6, and managed-JSON changed one GM drum Note number
from 36 to 38 because Edit Request v1 has no percussion pitch action. Both
edits validated and changed the WAV; restoring the initial generation
conditions reproduced the original WAV hash. Profiling Release observed 8 GM
Percussion requests, 4 hits, 4 misses/generations/insertions, and 36,000
reused channel frames. It retained 4 entries with 144,000 logical payload
bytes. The four unique requests were generated, not all Notes; this is
profiling instrumentation and not ordinary Release timing. The normal render
children took about 13–15 ms each and 14–15 MiB Peak RSS on this tiny fixture.

### F4 — Shared Sequence detach

The existing deterministic integration test
`sequence_clone_and_instance_detach_preserve_rendered_audio` passed. It covers
detaching an Instance and preserving rendered audio before the detached
Sequence is edited; the fixture and assertions are recorded in AI4d. No
duplicate production or fixture test was added. Command:
`nix develop -c cargo test -p functone-cli --test project_edit sequence_clone_and_instance_detach_preserve_rendered_audio --locked`.

### F5 — five Node Taps and Timeline mapping

Rendered piano, bass, drums, balance and room in one request, analyzed the
Manifest in PCM WAV domain with spectral features, Loudness and True Peak,
changed the `balance` matrix coefficient in a temporary Project from 0.7 to
0.65, then repeated the same render and analysis. Both analyses used the same
options/domain. The original five hashes matched the AI4c.2 baselines; only
`balance` and downstream `room` changed, while piano, bass and drums stayed
identical. This is fixture evidence about propagation through this graph, not
a general dependency guarantee.

Full 5-Stem render took 1.345 s / 118,324 KiB Peak RSS; PCM analysis took
1.151 s / 29,356 KiB. The edited pass took 1.342 s / 118,224 KiB and 1.153 s
/ 28,736 KiB respectively. These are single functional-pass timings.

For the required mapping, a Node-local Exact Range 8–12 s Stem had
`start_frame=384000`, `end_frame=576000`, `origin_frame=0`, and 192,000 output
frames at 48 kHz. Its WAV-local analysis range 1–3 s selected frames
48,000–144,000; the Analysis Manifest mapped this separately to Node-local
432,000–528,000 (9–11 s). Decoded selection length was 96,000 frames (2 s).
Peak and window positions in the detailed Analysis Report remained WAV-local;
the mapping was separate. The full source WAV SHA-256 matched the manifest.
AI5e's direct full-decode-reference tests establish numerical equivalence for
the bounded decoder; the integration harness verified the public manifest and
coordinate relationship.

### F6 — 192-second Project and local analysis

Generated the deterministic AI5c S3 composition (48 kHz stereo, 9,216,000
frames, 2,496 expanded Notes) and used `large`. Validation and Full Render
succeeded. The PCM16 Full WAV hash is recorded in raw results. Full Analysis
was rejected at 18,432,000 channel frames against the unchanged 16,000,000
limit. `188s:192s` selected 192,000 frames / 384,000 channel frames and
succeeded with the same full-WAV hash validation. Full Render used about
2.165 s and 517,348 KiB Peak RSS; late Range Composite Analysis used 0.081 s
and 44,332 KiB. This Range result does not represent whole-file Integrated
Loudness.

The selected 4-second PCM slice of the Full WAV was byte-identical to the
Exact Range WAV before and after a managed temporary final-Gain 0.9 edit. The
edit changed the Full hash and the late segment was re-analyzed. Preview took
0.302 s / 21,408 KiB before edit and 0.304 s / 21,188 KiB after edit; Exact
used about 2.241 s / 516,196 KiB before edit and 2.373 s / 517,316 KiB after.
The edit added a downstream Gain node by managed JSON because the Semantic
Edit surface has no Graph Gain action. No source fixture was modified.

### F7 — Full / Exact / Preview with effect history

Used `examples/early_cli/mp2b_delay_reverb_project.json`. The Full slice was
byte-identical to Exact Range 1–3 s; Preview was different for this fixture.
Full/Exact/Preview took about 41/42/41 ms and 14.3/15.2/15.2 MiB Peak RSS.
This result illustrates the effect-history distinction for this fixture only;
it does not assert Preview always differs or Exact is always faster.

### F8 — Resource and validation recovery

Observed Full Analysis fail with `analysis_resource_limit_exceeded`, then a
bounded late Range succeeded. Invalid analysis interval returned
`analysis_invalid_range`; invalid FFT size returned
`analysis_invalid_fft_size`; a modified selected Stem WAV was rejected with
`stems_analysis_failed` due to a Manifest SHA-256 mismatch. AI5c/AI5e retain
the separate existing coverage for 10-minute WAV input-byte rejection and
longer Project Preflight rejection. A Range is a narrower valid measurement,
not a substitute for whole-file loudness.

## Workflow timing summary

The harness made 61 child CLI calls in one sequential workflow. Typical
examples from that one pass:

| Workflow part | Wall time | Peak RSS | Comment |
|---|---:|---:|---|
| Jazz Full Render | 1.063 s | 180,608 KiB | Normal Release, PCM24 |
| Jazz Preview | 0.367–0.391 s | 20,864–21,440 KiB | 4-second checks |
| Jazz targeted Analysis | 0.011 s | 14,328–14,456 KiB | Same 0–2 s WAV range |
| Five-Stem render | 1.345 s | 118,324 KiB | One shared multi-output call |
| Five-Stem analysis | 1.151 s | 29,356 KiB | PCM WAV composite options |
| 192 s Full Render | 2.165 s | 517,348 KiB | `large`, PCM16 |
| 192 s late Range Analysis | 0.081 s | 44,332 KiB | 188–192 s |
| 192 s Exact Range Render | 2.241 s | 516,196 KiB | Full evaluation then crop |
| 192 s Preview | 0.302 s | 21,408 KiB | Effect history differs by contract |

The test pass is not a repeated benchmark. For comparable prior measurements,
AI5b.3 recorded Jazz 32-bar Full Render at 10.492→1.126 s and RSS
246,084→180,916 KiB as render-local GM Source reuse reduced actual source
generation from 832 to 48. AI5e recorded a one-minute late four-second
composite analysis at 67.7→44.0 ms and about 40→19.5 MiB RSS after bounded
Range decode. These are prior milestone measurements, not new AI5f samples.

## Canonical hashes

The final ordinary Release regression pass rendered each item once (no warmup)
and every hash matched its existing baseline. All five Stem hashes also
matched both the Manifest and actual files:

| Artifact | Result |
|---|---|
| Jazz 32-bar WAV | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` match |
| Afterglow WAV | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` match |
| Frequency of Blue WAV | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` match |
| Frequency of Blue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` match |
| piano / bass / drums / balance / room | all five AI4c.2 reference hashes match |

Raw trial hashes and commands are in `benchmarks/ai5f/canonical_hashes.json`.

## Final verification

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed, including the
  WAV range-decode, Stem/timeline, editing, rendering, and analysis suites.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo test -p functone-cli --features render-profiling --locked`
  and profiling-feature strict Clippy — passed.
- Native ordinary Release and separate profiling Release builds — passed.
- `python3 -m py_compile benchmarks/ai5f/run_workflows.py` and the 61-command
  workflow harness — passed. Four expected rejection commands are Resource or
  invalid-input recovery cases; the other commands succeeded.
- Existing shared-Sequence regression test — passed.
- Current ordinary Release canonical render regression — all four WAV and all
  five Stem hashes matched; Manifest hashes matched the generated files.
- `wasm32-unknown-unknown` / `wasm32-wasip1` checks and WASM Release build —
  passed.
- WASI Release `wasm-smoke` build and Wasmtime run — passed (exit 0).
- `nix build .#functone --no-link` — passed.
- `nix flake check` — passed evaluation, but reported **0 runnable flake check
  actions**. The package build above was run separately.
- `git diff --check` and staged diff check — passed.

No Production code or dependency changed. Resource ceilings, audio contracts,
and persisted AI5a–AI5e records were not altered.

## AI5 status and remaining limits

AI5a–AI5f are complete for the current Early CLI scope. AI5d Persistent Render
Cache remains Deferred / not implemented and is not an AI5 completion gate.
There is no cross-process Render Cache, persistent Analysis Cache, Sequence
Cache, Streaming Render/Analysis, WAV partial file I/O, Stateful DSP
checkpointing, or Resource Profile redesign. Long Full Render can have high
memory use; Range analysis still reads, validates and hashes the whole WAV and
retains the 64 MiB input limit. Internal Q4.28 Loudness/True Peak and formal
EBU test-set conformity remain unsupported/unverified. Independent-AI authoring
trials and listening evaluation were not run; do not claim an audition.

AI6 can evaluate independent AI authoring/delivery and human listening trials
if desired. AI5d should be reconsidered only after a measured workflow shows
that cross-process recomputation is sufficiently costly to offset identity,
invalidation, compatibility, corruption-recovery and storage complexity.
H.3g.8b.2 Step 3 remains Not started, F-H3G8A-01 remains Open, and H.3g, H.3
and M5.1 remain incomplete/deferred.
