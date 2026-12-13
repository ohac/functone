# AI4b.3 — Loudness and True Peak Completion

## Scope and implementation

AI4b.3 adds opt-in loudness and sample-interpolated peak measurement to the
standalone WAV analyzer. AI4b.1, AI4b.2 and AI4b.3 are complete; AI4c, AI4d and
AI4 overall remain incomplete. No render/DSP output or Project format was
changed. The CLI enables the optional `functone-analysis/loudness` feature;
Matching Pursuit remains disabled in the CLI feature set.

The implementation pins `ebur128` 0.1.11, MIT licensed, with default features
disabled and its C API/FFI feature off. It is a pure-Rust meter and compiled
for Native, `wasm32-unknown-unknown`, and `wasm32-wasip1`. The Analysis Core
accepts decoded planar Q4.28 audio and has no file or JSON handling. The CLI
owns bounded WAV reading, selection, reports and Diagnostics. Input WAV data
is converted in bounded 100 ms chunks without a second full-audio buffer.

The method references [ITU-R BS.1770-5 (November 2023)](https://www.itu.int/rec/R-REC-BS.1770-5-202311-I/en),
Annex 1 for K-weighting/loudness and Annex 2 guidance for True Peak, and
[EBU Tech 3341 Version 4 (November 2023)](https://tech.ebu.ch/publications/tech3341/)
for EBU Mode timing. These documents define the method references; this
implementation has not completed the EBU test set and does not claim formal
BS.1770 or EBU Mode conformance or certification. In particular, full EBU Mode
also covers Loudness Range, which is outside this feature.

## CLI and report

```sh
functone analyze mix.wav --loudness --json
functone analyze mix.wav --true-peak --json
functone analyze mix.wav --loudness --true-peak --json
functone analyze mix.wav --loudness --loudness-step 1s --json
functone analyze mix.wav --range 8s:12s --loudness --true-peak --json
```

The options are independent. `--loudness-step` requires `--loudness`; it takes
seconds or integer frames and must resolve to a positive multiple of the
100 ms grid. Loudness/True Peak are only computed when requested. Existing
Analysis Report v1 output is unchanged when these options are absent. Requested
reports add `loudness` and/or `true_peak`; failure reports include a null
section for each requested measurement and retain the existing nonzero exit
status and JSON-only stdout contract.

The Analysis Core supports 44.1, 48, 88.2 and 96 kHz. Loudness accepts only
mono and stereo; channel weights are one and stereo powers are summed, not
averaged. True Peak inspects up to the existing 64-channel reader limit,
channel by channel. No unknown multichannel layout is guessed and no sample
rate conversion is performed. Measurements use decoded PCM16/PCM24 normalized
to 1.0 = 0 dBFS. A selected half-open Range is an independent signal: filter
state begins at zero and no sample outside the Range is supplied. A partial
WAV-range measurement may therefore differ from the same frames measured as
part of the complete WAV.

## Loudness method

`ebur128` supplies K-weighting coefficients for each supported Sample Rate.
Its filter state is kept continuous over the selected Range and across all
measurement windows. The implementation requests Integrated and Short-term
meter modes and obtains Momentary values on the same internal 100 ms grid.
Momentary uses complete 400 ms windows; Short-term uses complete 3 s windows;
neither is gated. The reported maxima are grid-sampled maxima, positioned at
the exclusive WAV-local end frame; ties keep the earliest position. A window
shorter than its required length is not padded or substituted.

Integrated uses 400 ms blocks at 100 ms hop, -70 LUFS absolute gate and -10 LU
relative gate, with the meter's BS.1770-style K-weighted channel-power sum and
-0.691 offset. Incomplete final blocks are discarded. The report includes
complete block count, relative threshold and final passing-block count. The
selected meter API does not expose the count passing only the absolute gate;
that value is reported as null with an explanatory status rather than
inferred. Integrated status distinguishes insufficient duration from
complete blocks that produce no finite gated result. Temporal records are
emitted only at complete requested output-step endpoints; output-step changes
do not change integrated, momentary or short-term summaries.

The meter's integrated history starts with capacity for at most 5,000 blocks;
the existing 16,000,000 decoded channel-frame limit permits at most about
3,630 complete 100 ms hops at the supported rates, so it does not grow past
that initial capacity. Temporal loudness output is limited to 4,096 records
and is checked before decoded audio analysis. True Peak work is estimated as
`frames * channels * oversampling_factor * 12`, with a ceiling of
1,000,000,000 units. This is a bounded-work proxy, not an instruction or
memory count. Existing WAV limits remain 64 MiB, 64 channels, and 16,000,000
decoded channel-frames. Requests are rejected rather than silently reducing
rate, channels, accuracy or output density.

## True Peak method

The dependency provides an implementation-specific 48-tap polyphase FIR
estimate. It uses 4x oversampling at 44.1/48 kHz and 2x at 88.2/96 kHz. Its
interpolation coefficients and arithmetic are `f32`; filter initialization,
edge treatment and flushing are library-defined. The report identifies the
crate/version, factor and method limitations. The result is maxed with the
exact decoded sample peak so it cannot under-report that peak. Amplitude dB is
`20 * log10(amplitude)`; zero is null. Peak position is not exposed and is
reported unavailable. An estimated value over 0 dBTP does not prove that a
DAC or earlier processing stage clipped. True Peak is an estimate, not a
mathematical maximum guarantee.

## Verification

Core tests cover known 1 kHz tones and gain behavior, stereo duplication's
approximately 3.0103 LU increase, silence versus insufficient duration,
exact 3 s and 400 ms measurement boundaries, output-step invariance, range
locality, channel-specific True Peak, signed-minimum magnitude, and an
intersample overshoot. CLI integration verifies opt-in compatibility,
Report sections, temporal option errors, valid JSON, and input-file
immutability. The complete workspace test suite and Clippy pass. The new
Analysis feature compiles for `wasm32-unknown-unknown`; a Release WASI smoke
build ran the new loudness and True Peak calculations under Wasmtime.

FFmpeg 9.0.2 `ebur128=peak=true` was used as a separate CLI cross-check on the
Frequency of Blue PCM24 render. Integrated loudness rounded to -28.7 LUFS in
both tools, the relative threshold rounded to -38.8 LUFS in both, and overall
True Peak rounded to -14.8 dB in both. This is a useful comparison, not a
normative test-set result. The EBU listing describes an 87.4 MiB ZIP of 70
licensed audio files, and the provided browser link to the archive was
inaccessible to the research tool. The archive was not downloaded or added to
the repository; its detailed test IDs and tolerances therefore remain
unverified.

Four release PCM24 renders retained their established hashes:

| Project / WAV | Frames | SHA-256 | Render time |
|---|---:|---|---:|
| 32-bar Jazz (`large` profile) | 3,072,000 | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | 10.762 s |
| Afterglow | 1,562,034 | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | 3.741 s |
| Frequency of Blue | 1,536,000 | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | 1.316 s |
| Frequency preview 8–12 s | 192,000 | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | 0.174 s |

The Jazz fixture was rendered with its established `large` profile; no Resource
limit changed. Loudness/True Peak measurements from one Release CLI run per
file are:

| WAV | Sample Peak dBFS | RMS dBFS | Integrated LUFS | Max Momentary LUFS (end frame) | Max Short-term LUFS (end frame) | True Peak dBTP | TP − Sample Peak dB |
|---|---:|---:|---:|---:|---:|---:|---:|
| 32-bar Jazz | -20.913 | -36.257 | -34.280 | -31.411 (1,363,200) | -33.678 (1,440,000) | -20.818 | 0.095 |
| Afterglow | -18.598 | -36.622 | -34.343 | -29.892 (604,800) | -33.708 (1,022,400) | -18.357 | 0.240 |
| Frequency of Blue | -14.762 | -30.652 | -28.670 | -24.265 (499,200) | -27.238 (1,296,000) | -14.752 | 0.010 |
| Frequency Preview 8–12 s (standalone WAV) | -15.228 | -29.670 | -27.937 | -24.265 (115,200) | -27.271 (144,000) | -15.221 | 0.007 |

For Frequency of Blue, Full WAV Range `8s:12s` gave -27.93694 LUFS and
-15.00171 dBTP; analyzing the separately rendered Preview WAV gave -27.93694
LUFS and -15.22054 dBTP. The preview is a distinct rendered signal and its
frame origin is local to that four-second WAV. The near-equal integrated
values do not imply waveform equality.

Release CLI analysis observations for Frequency of Blue include process
startup and WAV read/decode, exclude Nix launcher startup, and are single-run
measurements (not benchmarks):

| Request | JSON bytes | Wall time |
|---|---:|---:|
| Loudness + True Peak, no temporal records | 6,356 | 0.20 s |
| Same with 1 s temporal step | 11,228 | 0.20 s |
| Range 8–12 s with 100 ms step (`4800f`) | 11,283 | 0.05 s |
| Four-second Preview WAV, Loudness + True Peak | 5,139 | 0.02 s |

Peak RSS was not measured. No WAV, large report, EBU test-set file, or external
tool dependency was added to the repository.

## Changes and deferred work

The `functone-analysis` optional feature and CLI/WASI dependencies were
extended; the default feature contract and Matching Pursuit CLI exclusion
remain unchanged. CLI help, capabilities, README, Architecture, Decisions,
Early CLI, AI Quickstart, AI Workflow, song-repository AGENTS example,
Roadmap and Open Questions were updated. No new DSP Operation, Project field,
render behavior, or Resource Profile was added.

Known limits: no LRA, no Surround/Atmos layout, no absolute-gate pass count,
no estimated peak position, no streaming WAV reader, and no EBU test-set
execution. The dependency's True Peak uses `f32` interpolation, and independent
platform-specific measurement tolerance was not established for every
supported Sample Rate. Full standards conformance and certification are not
claimed.

AI4b.3 and AI4b overall are complete as implementation milestones. AI4c.1
remains the next planned milestone: observing DAG Audio Outputs, with clear
Pre-effect/Post-effect/Node Tap/Solo Render/Mix Contribution semantics. AI4c,
AI4d and AI4 overall remain incomplete. H.3g.8b.2 Step 3 remains unstarted;
F-H3G8A-01 remains Open; H.3g, H.3 and M5.1 remain incomplete.
