# AI7b — Six-root measurement and bounded split

Status: **AI7b complete**. This follow-up uses exact Composition Preflight
dimensions to reject over-cap multi-root requests before Runtime rendering on
the supported non-range path. It used the same T03-derived 195.159-second
Project, six-root request, Native Release CLI, and `native_authoring` Profile.
Resource limits, WAV contract, and Cache contract are unchanged.

## Conditions and evidence

- Source checkout: `451dfe6c0b7888df5f4cd1dd73aab80a8749c313`.
- CLI: Functone `0.1.0`, binary SHA-256
  `d0408ee029f3a28648df852f637995bfcfb669af8ffb426e8187eb5a89f9df26`.
- Host: same NixOS x86_64 host and fixture conditions as
  [`AI7B_LONGFORM_STEMS.md`](AI7B_LONGFORM_STEMS.md).
- Profile/format: `native_authoring`, PCM24, 48 kHz. Each standalone root and
  each group was run once as an independent child process; these are targeted
  functional measurements, not repeated performance estimates.
- Updated candidate CLI: Functone `0.1.0`, binary SHA-256
  `4c6aa29c3702ec82ae0b088b7c496c4e823fb60eec3d2eece245fe7c9e10e6b6`, built
  from changes on baseline `f1adbf7bc7954c9e23786acc8adddccddbb57613`.
- The project, request, and output WAVs remain outside the Engine Repository.
  The re-runnable harness is
  [`run_split_stem_probe.py`](../benchmarks/ai7b/run_split_stem_probe.py).
  Sanitized baseline and candidate summaries are
  [`split_measurement.json`](../benchmarks/ai7b/split_measurement.json) and
  [`early_rejection_measurement.json`](../benchmarks/ai7b/early_rejection_measurement.json).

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
first crossing. On the baseline implementation, the diagnostic was produced
after rendering the crossing root. The updated candidate reports the same
crossing from Preflight before Runtime rendering and publishes no output
directory.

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

## Early aggregate rejection

`PreflightSummary` now retains per-node audio dimensions from
`preflight_composition_graph_dimensions`. The CLI uses them only for multi-root
requests where every selected Root is in that exact map, starts at frame zero,
and no Range was requested. It sums dimensions in request order with checked
arithmetic and returns the existing diagnostic at the first crossing.
Repeated selections are counted repeatedly, matching the Runtime loop. After
successful rendering, Runtime dimensions are compared with the plan and the
existing Runtime aggregate limit check remains in place. Generic Graph paths,
unknown or nonzero-origin extents, and ranged requests keep the Runtime-time
check. The CLI still validates the request, project/profile, full Sequence
Composition preflight, and every selected Root's existence before this gate;
Runtime lowering and signal evaluation are skipped only when the proven
aggregate already exceeds the cap.

| Case | Baseline measurement | Updated candidate | Artifact result |
|---|---:|---:|---|
| First 3 Roots | 19.278 s, 754,372 KiB | 19.268 s, 755,500 KiB | Success; WAV bytes and Manifest timeline match standalone output |
| First 4 Roots | 18.461 s, 826,512 KiB (one run) | 0.00937 s, 14,580 KiB (one run) | None |
| All 6 Roots | 18.294 s median [18.256, 18.344], 852,976 KiB median [852,968, 853,368] (3 runs) | 0.00916 s, 14,580 KiB (one run) | None |
| Roots 4–6 split group | 24.689 s, 1,577,984 KiB | 24.926 s, 1,577,716 KiB | Success; WAV bytes and Manifest timeline match standalone output |

Both 4- and 6-root candidate requests report
`selected_root_channel_frames requires 73405184 (limit 64000000)` and publish
no output directory. The baseline six-root request spent about 18.3 seconds
before refusing; the updated request refused in about 9 ms. This compares a
single candidate run against the previous three-run baseline, not a matched
repeated benchmark. Group timings and RSS are also one-run observations; they
show no material runtime change in these measured groups but do not establish
generalized performance.

Unit tests cover first crossing in order, duplicate selections, overflow, and
fallback for extents that are not exact frame-zero outputs. The long-form
harness checks 3/4/6-root behavior, absence of rejected artifacts, and output
equality.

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
WAV headers. The composition preflight builds a per-node dimensions map in
`preflight_composition_graph_dimensions`. The updated Stem path retains that
map and uses it for the requested-root sum only under the exact-extent
conditions described above. Runtime dimensions are checked against the plan
after successful rendering, and the Runtime cap remains authoritative for
fallback paths.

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
- Exact root dimensions are reused for pre-render rejection on the supported
  non-range Sequence Composition path. This is intentionally not generalized
  to all accepted Graph or Range paths.
- A single six-output request would exceed both current aggregate Stem caps
  from the measured dimensions/PCM output sizes. A limit increase or another
  output delivery architecture is not justified by this measurement alone.

AI7b is **Complete** for the measured Early CLI scope. The first over-cap Root
is rejected from exact Preflight dimensions, with the Runtime check retained
as a guard and fallback. Limits are unchanged. The high observed split-group
RSS remains a constraint; this result does not establish that long multi-Stem
rendering fits a particular machine.
