# AI5e — Bounded WAV Range Decode

## Result

AI5e is complete for the requested bounded WAV range-decode scope. A ranged
analysis now validates the complete input WAV, applies the unchanged
`analysis_channel_frames` ceiling to the selected frame interval, and decodes
only those PCM frames into Q4.28. A request without `--range` still analyzes
and decodes the complete WAV and remains subject to the same 16,000,000
channel-frame ceiling. The 64 MiB whole-file input cap and SHA-256 over the
entire WAV byte sequence remain unchanged.

AI5d Persistent Render Cache is formally deferred and remains unimplemented.
AI5f and AI5 as a whole remain incomplete. The previous incremental-render,
stateful DSP checkpoint, Sequence persistence, Full-to-Range cache reuse,
Streaming Analysis, and non-GM source-reuse ideas remain future candidates.

## Starting state and scope

- Requested baseline: `41c7489f972f8a04740a3438f55971addccf0348`.
- Start: branch `main`, HEAD and local `origin/main` at the requested baseline,
  clean worktree, no pre-existing user changes or untracked files.
- Implementation changes only WAV analysis decode and tests; no new dependency,
  Project format, CLI option, or Resource limit was added.
- The parser continues to inspect the entire RIFF structure and PCM format
  before range resolution. A small parser hardening also rejects a `block_align`
  inconsistent with channel count and sample width, as explicitly covered by
  the requested malformed-WAV validation.

## Decode and resource contract

`functone_core::decode_wav_range(bytes, start..end)` is the new Core API.
`decode_wav` remains available and delegates to the shared range decoder over
`0..total_frames`. Both use the same RIFF parser, format validation, PCM16/PCM24
conversion, and planar Q4.28 output path. The decoder derives the data start
from parsed chunks, and computes byte offsets from frame stride, channel, and
sample width with checked arithmetic. It does not assume a 44-byte WAV header.
Only selected samples are converted; it does not materialize a whole-file
Q4.28 buffer before cropping.

The analyzer order is: enforce the whole-file byte cap; inspect and validate
the full WAV and channel cap; resolve the requested range against original
WAV frames; check selected frames times channel count against the existing
16,000,000 channel-frame cap; retain all existing analysis-specific
preflights; decode the requested frames; analyze; hash the complete input
bytes; serialize the report. Range boundaries are half-open and continue to
use the existing frame conversion rules. Overflow, range bounds, integer
conversion, byte offsets, and slices are checked.

Thus an otherwise valid range can now be accepted even when the entire WAV
exceeds the analysis channel-frame limit. Full analysis remains rejected at
the old limit. `wav_input_bytes` remains 64 MiB for full and ranged requests;
the whole input is still read into memory and fully hashed. This is bounded
decode, not streaming input or partial file I/O.

## Coordinates and compatibility

The decoded analysis buffer is local to the selection, but reports retain
WAV-local coordinates. Original total frames, range start/end/count and
seconds retain their previous meanings. Absolute peak frames, silence-region
bounds, time-domain window bounds and peaks, spectral coverage/flux/temporal
frame positions, and loudness temporal/max-window end positions are mapped
back to the original WAV frame origin. Counts, durations, powers, frequencies,
window lengths, and other relative quantities are not offset. No Node-local
mapping is invented by plain WAV analysis; Stem Analysis keeps its existing
WAV-local to Node-local mapping separately.

Range-local filter initialization, FFT coverage/padding, and loudness window
behavior remain those of the existing analyzer: selected audio is treated as
the analysis input, without samples outside the selection. Tests compare the
partial path to the prior full-decode/reference path for Time-domain,
Spectral (including features and temporal rows), Loudness, and True Peak, with
frame positions translated to the same WAV-local coordinates. Existing
PCM16/PCM24 and Stem Manifest SHA-256, size, format, rate, channel, frame, and
whole-file validation paths remain in place.

## Verification and fixtures

Core tests compare partial decode to slicing a full Q4.28 decode for PCM16 and
PCM24, mono and stereo, complete/leading/middle/trailing/one-frame selections,
different channel values, zero, and representable extrema. They also cover
odd-sized padded chunks before `fmt`/`data`, range validation, malformed
structure outside the selected samples, and invalid block alignment.

CLI tests cover a report-equivalence reference path, absolute frame mapping,
3- and 5-minute late ranges with composite analysis, full-analysis rejection
above the unchanged limit, the exact/over 16,000,000 channel-frame boundary,
and the 10-minute whole-file byte-cap rejection.

Long-WAV results (48 kHz, stereo PCM16, deterministic AI5c fixture generator):

| Input | Full analysis | Late 4-second range |
|---|---|---|
| 1 minute, 2,880,000 frames | accepted | accepted |
| 3 minutes, 8,640,000 frames | rejected: 17,280,000 > 16,000,000 channel frames | accepted: 192,000 frames / 384,000 channel frames; WAV frames 8,448,000..8,640,000 |
| 5 minutes, 14,400,000 frames | rejected: 28,800,000 > 16,000,000 channel frames | accepted: 192,000 frames / 384,000 channel frames; WAV frames 14,208,000..14,400,000 |
| 10 minutes, 28,800,000 frames | rejected by 64 MiB `wav_input_bytes` cap | rejected by the same whole-file cap |

A 3-minute stereo PCM24 sparse WAV (51,840,044 bytes) also accepts its final
four-second range. A 4-minute stereo PCM24 file (69,120,044 bytes) is rejected
by `wav_input_bytes`, including for a valid in-range request.

The 3-minute request reports `source.total_frames = 8,640,000`; range
coordinates are original-file coordinates. The full WAV SHA-256 is reported.
The 5-minute late range likewise succeeds while the full request remains
resource-rejected.

## Performance measurements

The reproducible harness and raw trials are in [`benchmarks/ai5e`](../benchmarks/ai5e/README.md).
Baseline binaries were built from an isolated source archive of the baseline
commit; no reset or checkout of the user worktree was used. Baseline plain
Release CLI SHA-256: `2f45ac08c59157b2120108f35714193e1ae3f23984c96d127fb008840fb568ad`.
AI5e plain Release CLI SHA-256:
`be7bf567b1f516fb9d89c3b49f811f9725ba37f6ed5a625b58b8fd42d871e5e2`.
The separately recorded profiling binaries are identified in
`profile_results.json`. Rust/Cargo 1.85.1, Linux 6.18.67 x86_64, Ryzen 9 5900X,
24 available/affined CPUs; one warm-up and five measured child processes.
OS page cache was left in its normal state; these are not cold-I/O tests.

| Workload | Baseline median | AI5e median | Peak RSS baseline → AI5e | Result |
|---|---:|---:|---:|---|
| 1-minute full composite | 0.4367 s | 0.4377 s | about 39–40 MiB → about 39–40 MiB | effectively unchanged |
| 1-minute final 4-second composite | 0.06814 s | 0.04294 s | 40,504 KiB → 19,548 KiB | ~36.9% lower wall time; ~20 MiB lower median peak RSS |
| 3-minute full | rejected | rejected | not comparable | unchanged resource protection |
| 3-minute final 4-second composite | rejected | 0.0752 s | not comparable | newly accepted |
| 5-minute full | rejected | rejected | not comparable | unchanged resource protection |
| 5-minute final 4-second composite | rejected | 0.1069 s | not comparable | newly accepted |
| 10-minute final 4-second request | rejected | rejected | not comparable | unchanged 64 MiB input-byte cap |

Profiled Release measurements separate file read, RIFF inspection, decode,
analysis, whole-file SHA-256 and report serialization. For a 1-minute late
range, decode fell from about 23.8 ms (whole decoded WAV) to about 1.5 ms
(192,000 selected stereo frames); file read was about 9.5–9.9 ms and full
input hashing about 5.6 ms. The selected Q4.28 payload is 1,536,000 bytes
(384,000 channel samples × 4 bytes), excluding Vec overhead and analyzer
working memory. The 3-/5-minute profile records similar selected decode time,
while full-file read/hash still scale with file size. 5-minute accepted
analysis used about 64.5 MiB peak RSS, which includes the retained 57.6 MB WAV
bytes; this feature does not make peak memory independent of input file size.

Full-file benchmark time did not materially change. The late 4-second range
shows the expected decode/RSS reduction. Performance variation is from a
single local machine with normal OS caching and is not a cold-storage claim.

## Render compatibility

The AI5a Release harness re-rendered all reference outputs. All hashes matched:

| Artifact | SHA-256 |
|---|---|
| Jazz 32-bar | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` |
| Frequency of Blue full | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |
| Frequency of Blue preview 8s:12s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` |
| piano stem | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` |
| bass stem | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` |
| drums stem | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` |
| balance stem | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` |
| room stem | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |

## Validation record

Completed before this record was finalized:

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed, including the
  PCM24 long-range case and all core/CLI integration and doc tests.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo test --workspace --locked --features render-profiling`
  — passed.
- Profiling-enabled strict workspace Clippy — passed.
- Native plain and profiled Release builds — passed.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace-relevant cargo checks
  — passed.
- WASM Release build — passed.
- WASI Release `wasm-smoke` build and `wasmtime run` — passed (exit 0).
- `nix build .#functone` — passed.
- `nix flake check` — exit 0; it evaluated the package, app, check, and dev
  shell outputs, then reported **0 runnable flake check actions**. Package
  build was run separately.
- AI5e benchmark harness and AI5a render/hash regression harness — passed.
- `git diff --check` — passed before staging; staged diff check is performed
  before commit.

## Roadmap and limitations

- AI5a Performance Baseline — Complete.
- AI5b In-process Efficiency — Complete.
- AI5c Scaling & Cache Decision — Complete.
- AI5d Persistent Render Cache — Deferred / not implemented; not required for
  AI5 completion. Reconsider only if repeated real workflows show meaningful
  cost that in-process reuse and bounded range analysis do not address, with
  identity, invalidation, integrity and storage costs measured first.
- AI5e Bounded WAV Range Decode — Complete for this scope.
- AI5f Iterative Workflow Verification — Pending; AI5 remains incomplete.

Input bytes and whole-file SHA-256 still scale with the complete file. No
streaming reader, partial file I/O, mmap, analysis algorithm changes, or
resource-limit increases were introduced. Existing report fields and method
versions remain unchanged.
