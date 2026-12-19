# AI7b — Six-root measurement and bounded split

Status: **measurement only; AI7b remains in progress**. This follow-up used
the same T03-derived 195.159-second Project, six-root request, Native Release
CLI, and `native_authoring` Profile as the initial AI7b probe. No Production
code, Resource limit, WAV contract, or Cache contract changed.

## Conditions and evidence

- Source checkout: `451dfe6c0b7888df5f4cd1dd73aab80a8749c313`.
- CLI: Functone `0.1.0`, binary SHA-256
  `d0408ee029f3a28648df852f637995bfcfb669af8ffb426e8187eb5a89f9df26`.
- Host: same NixOS x86_64 host and fixture conditions as
  [`AI7B_LONGFORM_STEMS.md`](AI7B_LONGFORM_STEMS.md).
- Profile/format: `native_authoring`, PCM24, 48 kHz. Each standalone root and
  each group was run once as an independent child process; these are targeted
  functional measurements, not repeated performance estimates.
- The project, request, and output WAVs remain outside the Engine Repository.
  The re-runnable harness and sanitized result summary are
  [`benchmarks/ai7b/run_split_stem_probe.py`](../benchmarks/ai7b/run_split_stem_probe.py)
  and [`benchmarks/ai7b/split_measurement.json`](../benchmarks/ai7b/split_measurement.json).

## Runtime extents and first crossing

The runtime extent is the selected `PositionedAudio` buffer's frame count and
channel count, collected by the Stem render path before PCM WAV encoding. The
public manifest's `native_frames` and `channels` matched those values, and the
PCM24 WAV header independently matched both. Thus the WAV frame counts below
are a cross-check, not the source of the runtime resource calculation. Every
root begins at frame zero; the manifest end frame equals its native frame
count and `output_frames` for this no-range request.

| Request order | Stem / Node | Runtime frames × channels | Root channel-frames | Cumulative channel-frames | PCM24 WAV bytes |
|---:|---|---:|---:|---:|---:|
| 1 | `epiano` / `epiano_hpf` | 9,151,648 × 2 | 18,303,296 | 18,303,296 | 54,909,932 |
| 2 | `pad` / `pad_lpf` | 9,151,648 × 2 | 18,303,296 | 36,606,592 | 54,909,932 |
| 3 | `bell` / `bell_delay` | 9,247,648 × 2 | 18,495,296 | 55,101,888 | 55,485,932 |
| 4 | `bass` / `bass_lpf` | 9,151,648 × 2 | 18,303,296 | **73,405,184** | 54,909,932 |
| 5 | `perc` / `perc_delay` | 9,151,648 × 2 | 18,303,296 | 91,708,480 | 54,909,932 |
| 6 | `final_master` / `master_limiter` | 9,367,648 × 2 | 18,735,296 | 110,443,776 | 56,205,932 |

The fixed `selected_root_channel_frames` cap is 64,000,000. Roots 1–3 were
successfully rendered as a request (55,101,888). Requesting Roots 1–4 returned
the expected error with `used=73,405,184`, `limit=64,000,000`; Root 4 is the
first crossing. The diagnostic was produced after rendering the crossing
root, consistent with the existing implementation order. No output directory
was published for the rejected request.

## Two-request output

The successful split retained original ordering:

| Group | Roots | Selected channel-frames | WAV payload bytes | Directory bytes including manifest | Wall | User + system CPU | Child Peak RSS |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 | `epiano`, `pad`, `bell` | 55,101,888 | 165,305,796 | 165,309,614 | 19.278 s | 18.074 + 1.095 s | 754,372 KiB |
| 2 | `bass`, `perc`, `final_master` | 55,341,888 | 166,025,796 | 166,029,632 | 24.689 s | 23.299 + 1.261 s | 1,577,984 KiB |
| Serial total | all six | 110,443,776 across two requests | 331,331,592 | 331,339,246 | **43.967 s** | 41.373 + 2.356 s | Not additive; max observed 1,577,984 KiB |

For all six roots, each grouped WAV matched its standalone output by byte size,
SHA-256, PCM format, 48 kHz sample rate, channel count, frame count, and
manifest timeline (`start_frame`, `end_frame`, `native_frames`, and
`output_frames`). This verifies both group requests and the three-root prefix
under the existing cap. It does not establish that all six outputs can be
combined under current limits: the sum of their PCM24 WAV files alone is
331,331,592 bytes, above the independent 268,435,456-byte WAV-output cap.
That later cap was not reached by the original request because the
channel-frame cap rejects first.

The second group's 1,577,984 KiB child Peak RSS is a single observation and is
high compared with the initial Full Render's repeated ~826 MiB median. It is
not evidence of a specific allocation, nor does splitting guarantee lower
peak memory. Keep the measured time and RSS as one-run observations; repeat
under controlled, alternating runs before making a performance claim.

## Can Stem output size be known before rendering?

For the currently exercised full PCM16/PCM24 Stem path, the exact WAV byte
count is derivable once a root's exact frame and channel dimensions are known:

```text
bytes_per_sample = 2 for PCM16, 3 for PCM24
wav_bytes = 44 + frames * channels * bytes_per_sample
```

`functone_core::encode_wav` uses a 44-byte PCM RIFF header and checked
arithmetic for data length, RIFF length, alignment, and byte rate. Here the
dimensions are nonnegative, start at zero, and unchanged by output formatting;
the harness confirmed all six planned/runtime dimensions against manifest and
WAV headers. The current composition preflight builds a per-node dimensions
map in `preflight_composition_graph_dimensions`, but returns only the final
output dimensions and aggregate intermediate count. The Stem renderer then
checks `selected_root_channel_frames` after each `runtime.render` in
`render_project_outputs`; it does not use a preflighted sum for the requested
roots. This is why early refusal appears implementable for the supported
composition subset by retaining or returning the exact per-root dimensions
and checking the requested sum before rendering. This measurement does not
implement that change or prove it for every accepted Project path.

The calculation must remain checked and follow exactly the same Root selection,
range, channel, and frame semantics as the eventual WAV. A general early
decision also needs to preserve distinctions between the fixed selected-root
channel-frame cap, total WAV payload cap, stem-count cap, and any later analysis
limits. WAV payload size is statically knowable for the PCM encoder; manifest
size and total directory bytes are not represented by the WAV formula and are
written after artifacts. A future one-shot attempt would also need evidence
for aggregation across every root, range output, supported graph node type,
header constraints, overflow/error parity, and manifest/report bytes.

## Practical assessment

- Splitting into the first three roots and remaining three roots works for
  this exact 195-second fixture and preserves all six individual WAVs.
- The two group WAV payload sums exceed the per-request 256 MiB cap only when
  considered together; each request stays under its own cap. Splitting is
  therefore operationally useful with separate output directories, but
  requires two full evaluations and about 44 seconds observed here.
- The second group's high single-run RSS makes a general resource-safety or
  memory-benefit claim premature. Output retention across multiple roots and
  graph evaluation are possible contributors; this run cannot isolate them.
- Exact root dimensions already exist during preflight for the supported
  composition subset, so pre-render rejection can be investigated without
  changing any limit. A production change should first prove parity with
  runtime values and diagnostics, including ranges and failure ordering.
- A single six-output request would exceed both current aggregate Stem caps
  from the measured dimensions/PCM output sizes. A limit increase or another
  output delivery architecture is not justified by this measurement alone.

AI7b remains **In progress**. The next step should decide whether to prioritize
pre-render refusal (to avoid wasted work) or investigate memory behavior of
successful split groups. Do not infer that splitting makes long multi-Stem
rendering fit a particular machine.
