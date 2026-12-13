# AI4b.2 Completion — Spectral Features and Temporal Spectrum

## Scope

AI4b.2 extends the existing standalone WAV `analyze` command. It remains
read-only and accepts the same bounded PCM16/PCM24 WAV inputs as AI4a. The
`spectral` analysis-crate feature performs the new calculations without file
I/O or JSON serialization. Analysis Report v1 and the AI4b.1 spectral fields
remain in place; `features` and `temporal` appear only when requested.

## CLI

```sh
functone analyze mix.wav --spectral --spectral-features --json
functone analyze mix.wav --spectral --spectral-window 1s --json
functone analyze mix.wav --spectral --spectral-window 48000f --spectral-detail detailed --json
functone analyze mix.wav --range 8s:12s --spectral --spectral-window 0.1s --json
```

`--spectral-features` returns overall and channel features. `--spectral-window`
also requests the overall features and adds a temporal report; its default
detail is `compact`. `--spectral-detail detailed` adds channel values. The
detail option without a temporal window and all spectral-specific options
without `--spectral` are rejected. Time-domain `--window` and spectral
`--spectral-window` are independent. FFT size and Hop remain independent of
both interval lengths.

## Feature and Flux Contract

Spectral Feature Method Version 1 uses the average linear one-sided bin-Power
spectrum over the selected Range, not an average of per-window Feature
values. Centroid is Power weighted in Hz; bandwidth is the Power-weighted
population standard deviation in Hz. Rolloff 85/95 is the first bin center
where cumulative Power reaches the named fraction, without interpolation.
Flatness is geometric-mean bin Power divided by arithmetic-mean bin Power,
computed in log space. DC and Nyquist are included. An all-zero or undefined
spectrum returns null Features; a positive total with any exact zero bin has
flatness 0. Numerical flatness is clamped to [0,1] to absorb only floating
roundoff after its mathematically bounded ratio.

Flux Method Version 1 is `normalized_power_total_variation`:

```text
q[t,k] = P[t,k] / sum(P[t,:])
flux[t] = 0.5 * sum(abs(q[t,k] - q[t-1,k]))
```

The combined Flux compares consecutive FFT windows after averaging their
channel Power spectra; it is not the average of per-channel Flux. A transition
with a zero-power side is undefined and counted, never skipped. The first
window has no transition. A maximum tie selects its first transition. Its
position is the center frame of the later FFT window, defined as
`observed_start + floor(observed_frame_count / 2)`. Flux is not onset
detection.

## Temporal Contract

Temporal Spectrum Method Version 1 partitions the selected WAV-local
half-open frame range into non-overlapping intervals. Each existing FFT window
is assigned to the interval containing the center of its observed sample
range. Padding is excluded from the center. FFT windows are not split or
recomputed, so their coverage may cross interval boundaries. Per-interval
coverage is the hull of assigned observed sample ranges; null coverage and
null measurements mean no FFT window was assigned. Use `--range` when the
sample selection itself must be strict. WAV frame positions are not mapped to
Project or Preview source time.

Interval Features are computed from the interval's linear mean Power
spectrum. Flux transitions are assigned to the later window's center
interval, and transition history continues across interval boundaries.
Compact reports have one shared `columns` definition and numeric/null rows;
Detailed reports use objects and include channel results. Common measurements
are unchanged by detail mode. Temporal bin arrays and interval Peaks are not
included. Empty intervals are represented with `fft_window_count: 0`, null
coverage/total/features, and fixed-band measurements marked unavailable.

## Resource Limits

Existing AI4a/AI4b.1 limits remain unchanged: WAV input 64 MiB, up to 64
channels, 16,000,000 decoded channel frames, 16,384 FFT windows, an FFT work
proxy of 250,000,000, and 65,536 explicitly returned overall/channel bin
values. AI4b.2 adds at most 4,096 temporal intervals, 32,768 detailed
overall/channel interval records, and 262,144 conservative numeric cells.
Compact records use 48 estimated cells per row. Detailed records use 48
estimated cells for each overall/channel record. These checked estimates
bound report size, not exact allocator usage. Temporal bin-summary work has a
separate 250,000,000-unit proxy:
`min(interval_count, fft_window_count) * output_record_count * bin_count * 16`
estimated bin passes. The active interval count is an upper bound because
windows can share an interval. This proxy bounds repeated band/feature scans;
it is not an instruction count or memory measurement. The AI4b.1 FFT work
proxy does not count per-window Flux or all summary arithmetic; their
bin-linear work is bounded relative to the FFT `N*log2(N)` estimate, while
temporal summary scans use this separate limit.
Requests exceeding a limit fail before FFT work rather than coarsening the
interval, changing FFT settings, dropping channels, or truncating rows.

## Validation

Verified with synthetic core tests for Feature formulae and zero cases, Flux
boundaries, temporal center assignment and cross-boundary coverage, unchanged
FFT results, compact/detailed equality, temporal resource limits, and CLI
option validation. The CLI was also run through a strict Python JSON parser
for time-domain-only, AI4b.1 spectrum, Features, compact/detailed temporal,
range-temporal, all-bin, and preview-WAV reports.

The four reference PCM24 renders matched their recorded SHA-256 values:

| WAV | SHA-256 | Frames | FFT windows (4096/2048) |
|---|---|---:|---:|
| 32-bar Jazz, `large` profile | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | 3,072,000 | 1,499 |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | 1,562,034 | 761 |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | 1,536,000 | 749 |
| Frequency of Blue Preview 8s:12s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | 192,000 | 92 |

Measurements below are single-run CLI observations in the local debug binary;
elapsed time includes process startup and WAV read/decode, not Nix startup.
They are not benchmark claims. Flatness and Flux characterize the analyzed
PCM; they do not establish sound quality.

| Frequency of Blue request | JSON bytes | seconds | FFT windows / intervals | Centroid Hz | Bandwidth Hz | Rolloff 85/95 Hz | Flatness | Flux mean / max |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Time-domain only | 3,770 | 1.306 | — | — | — | — | — | — |
| `--spectral` | 14,122 | 3.206 | 749 / — | — | — | — | — | — |
| `--spectral-features` | 15,935 | 3.336 | 749 / — | 555.843 | 1,891.909 | 621.094 / 832.031 | 0.022075 | 0.277393 / 0.969132 |
| 1 s compact | 29,880 | 3.395 | 749 / 32 (32 measured) | 555.843 | 1,891.909 | 621.094 / 832.031 | 0.022075 | 0.277393 / 0.969132 |
| 1 s detailed | 252,236 | 3.467 | 749 / 32 (32 measured) | 555.843 | 1,891.909 | 621.094 / 832.031 | 0.022075 | 0.277393 / 0.969132 |
| 8–12 s, 100 ms compact | 31,530 | 0.939 | 92 / 40 (40 measured) | 517.090 | 1,704.385 | 691.406 / 832.031 | 0.017658 | 0.236491 / 0.923402 |
| 1 s, FFT 16384/8192 | 30,093 | 4.094 | 186 / 32 (32 measured) | 553.279 | 1,882.727 | 624.023 / 829.102 | 0.019270 | 0.562504 / 0.987092 |
| `--spectrum-bins` | 93,455 | 3.205 | 749 / — | — | — | — | — | — |
| Preview WAV standalone | 14,724 | 0.418 | 92 / — | 517.103 | 1,704.431 | 691.406 / 832.031 | 0.017659 | 0.236499 / 0.923371 |

Frequency of Blue's overall total Power was 0.0008602419. Its default FFT
band Power and ratio were:

| Band | Power | Ratio |
|---|---:|---:|
| below_20hz | 0.0000684441 | 0.0795638347 |
| sub_bass | 0.0000269820 | 0.0313656086 |
| bass | 0.0003363575 | 0.3910033264 |
| low_mid | 0.0001865984 | 0.2169138516 |
| mid | 0.0002260209 | 0.2627411315 |
| upper_mid | 0.0000013096 | 0.0015223574 |
| presence | 0.0000010235 | 0.0011897258 |
| brilliance | 0.0000109128 | 0.0126857804 |
| above_20khz | 0.0000025931 | 0.0030143835 |

Band coverage at this 48 kHz sample rate is bounded by the 24 kHz Nyquist
frequency. Ratios sum to one within floating-point output precision.

The 8–12 second selection uses 192,000 frames and resolves to 40 temporal
intervals at 100 ms. It contains 92 overlapping FFT windows. A standalone
four-second Preview WAV also contains 92 FFT windows, but uses WAV-local frame
zero and is a separate analysis from selecting 8–12 seconds in the Full WAV.
The 1-second summaries cover all 32 intervals; the 100 ms selection has FFT
windows assigned to all 40 intervals. All-bin output is only requested when
needed. The Temporal Method also reports summary-work estimates: 1,049,088
for 1 s compact, 3,147,264 detailed, 1,311,360 for 8–12 s at 100 ms, and
4,194,816 for FFT 16384. The jump from compact to detailed report size is
mainly the per-channel records, not additional FFT transforms.

## Scope and Follow-up

AI4b.2 is complete. AI4b.3 Loudness/True Peak, AI4c DAG-output/Stems work,
AI4d analysis-driven editing and AI5/AI6 remain planned. Streaming/partial WAV
reads and compacting the AI4a report remain follow-up topics. M5.1 remains
deferred: H.3g.8b.2 Step 3 is unstarted, F-H3G8A-01 is Open, and H.3g, H.3,
and M5.1 are incomplete.
