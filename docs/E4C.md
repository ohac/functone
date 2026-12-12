# E4c — Project setup, preset preview, and WAV feedback

E4c completes the user facing Early CLI workflow while retaining the bounded
Project Format v1 reader and existing Runtime. It does not complete M5.1,
Project Format v1 as a whole, H.3, or any paused H-stage work.

## Quick Start

```sh
mkdir my-song
cd my-song
functone init
functone validate
functone render
functone info --stats --json
functone presets preview gm:027
```

`init` creates `./functone.json` with exclusive create semantics and refuses
to replace an existing file. The default `minimal` template is a four-note C
major Sine melody at 48 kHz. The optional templates are:

| Template | Contents |
|---|---|
| `minimal` (default) | Four note C major Sine melody |
| `piano` | Same short melody through the existing GM program 001 Acoustic Grand Piano |
| `jazz` | Existing 16-bar P0 Jazz Demo Project |

All templates use the existing Project v1 Reader and `main` / `audio` output.
Resource Profile defaults to `standard`. The Jazz template can be rendered with
`functone render --profile large` where its aggregate render exceeds standard.

## Preset Preview

```sh
functone presets preview gm:027
functone presets preview gm:025 -o nylon.wav --format pcm16
functone presets preview drum:038
functone presets preview source:karplus_nylon
functone presets preview effect:reverb_small_room
```

Preview reuses Project Reader, Sequence planning, Voice Graph lowering, typed
GM/source preset dispatch and existing render safety limits. Default output
names are safely formed from catalog IDs (`gm-027.wav`, `drum-038.wav`,
`source-karplus_nylon.wav`). Preview defaults to 48 kHz, C4, velocity 0.6,
12,000 frames (0.25 seconds), mono PCM24, and standard Resource Profile.
`-o`, `--format pcm16|pcm24`, `--profile standard|large`, and the existing
bounded `--limit KEY=VALUE` overrides are supported. Preview output is
published only after successful validation/rendering.

Preview supports all 128 GM instruments, all 47 GM percussion entries, all 13
typed source presets, and all 10 effect presets (198 presets total). Effect
Preview uses an in-project 440 Hz, 0.6-amplitude Sine for 12,000 frames,
processed through the selected Effect Preset. The Vocoder uses ordered
110 Hz modulator then 440 Hz carrier Sines, both 12,000 frames and mono.
Effects use their existing Runtime channel and output-length behavior; Preview
does not append extra tail frames. Preset-specific internal parameter
overrides are not supported. As with D3, replay is promised within the same
source revision and environment, not across preset implementation revisions.

## WAV Export

Render defaults to PCM24 and keeps the existing filename convention. Select
PCM16 or PCM24 at export time without changing Project JSON:

```sh
functone render
functone render --format pcm16 -o demo-16.wav
functone render --format pcm24
```

Both forms use the existing Q4.28-to-PCM encoder, including its round-to-even
and saturation behavior. No dither, normalization, or limiter is added.
Output publication uses a temporary sibling file and rename after rendering.

## WAV Statistics

`functone info [FILE] --stats [--json]` reports sample rate, channels, frame
count, duration, PCM bit depth, per-channel sample peak and RMS, peak/RMS dBFS,
full-scale sample count, total zero sample count, and frames where every
channel is zero, plus the stereo L/R correlation coefficient when defined.
Omitting FILE uses `functone.wav`. `info FILE --json` without `--stats` retains
its previous JSON fields.

For PCM16 and PCM24 the decoder maps integer samples into the common Q4.28
internal representation. Linear amplitude is `abs(Q4.28) / 2^28`; RMS is the
square root of the mean squared normalized samples. Peak dBFS and RMS dBFS are
`20 log10(linear)`. A zero linear value is represented as JSON `null` dBFS.
The positive maximum is below 1 by one PCM quantization step, while the
negative minimum has magnitude exactly 1; both encoded endpoints count as
full-scale samples. This count describes samples at a digital endpoint; it is
not an internal DSP clipping counter. Digital zero means an integer sample of
zero, and an all-channel zero frame means every channel sample in that frame
is zero. Neither implies perceptual silence. True Peak is not measured.

Statistics reuse the existing PCM16/24 WAV decoder and reject malformed,
truncated, or unsupported WAV files. The decoder currently materializes the
decoded planar buffer, so stats memory use follows the existing full-buffer
decoder rather than a streaming analyzer. Stats decode once and reuse that
buffer for metadata and aggregation. WAV render itself remains offline
and in-memory under the existing resource profile; these profiles are not
memory guarantees.

## Early CLI status after E4

The pinned Nix CLI rendered the 16-bar P0 Jazz Demo at 48 kHz to 1,536,000
stereo frames in PCM24. E4c measured channel peaks of -20.9128/-22.2448 dBFS
and channel RMS values of -35.9144/-36.6299 dBFS, matching the earlier manual
P0 readings (-20.913/-22.245 and -35.914/-36.630) within rounding. It found
zero full-scale samples, 13 zero samples across channels, and no frames where
both channels were zero. A second Nix render had the same SHA-256. The 32-bar
fixture also rendered with `large` and reported 3,072,000 stereo frames;
statistics completed at 48 kHz PCM24 with no all-channel zero frames. A
96-bar candidate passed `large` preflight, but the offline render was stopped
after it remained in progress for over eight minutes; its WAV statistics are
unverified. The E4c record identifies the pinned Nix CLI, but does not identify
the host or capture an exact render duration. The user later reported that a
heavy background process had been running at the time, which may explain the
slow run; its load and impact were not measured, so this remains a possible
confounder rather than an established cause. The E4b record reports a
successful 96-bar render but does not record its host, runtime/build mode, or
elapsed render time (the record is present by commit
`bff3107d4b417d719cc493fbc9a978e9e1715b29`, committed 2026-12-12). The two
results therefore are not directly comparable. No performance regression is
established; the difference remains uninvestigated.

### Stereo L/R correlation

With `info --stats`, the JSON field `lr_correlation_coefficient` reports the
centered Pearson correlation of decoded left and right PCM samples:

`sum((L - mean(L)) * (R - mean(R))) / sqrt(sum((L - mean(L))^2) * sum((R - mean(R))^2))`.

The calculation uses all frames and normalizes decoded Q4.28 values to linear
amplitude before accumulation; the common scale cancels from the coefficient.
Roundoff is clamped to [-1, 1]. The value is JSON `null` for mono, fewer than
two frames, or when either channel has zero variance (including silence and
constant-valued channels). It describes sample correlation, not perceived
stereo width or a measure of clipping. The field is only added to stats output;
legacy `info FILE --json` output is unchanged.

CLI integration checks cover in-phase (+1), anti-phase (-1), uncorrelated (0),
zero-variance, silent, and mono WAV inputs.

| Surface | Available |
|---|---|
| Runtime | M0–M4.6 DSP, sequence, sampler, dynamics, analysis, MIDI APIs and D1–D3 preset catalog |
| Project | Bounded v1 Graph/Sequence subset; Sine, Gain, Mix, HarmonicStack, selected GM/source/effect operations |
| CLI | init, validate, render, project info, WAV info/stats, preset list/info/preview, limits; PCM16/24 export |
| Portable | Existing portable core, DSP, sequence, math, project and WASM adapter compilation; no Project CLI or browser renderer |
| Deferred | Full Project Reader/Writer/Schema, arbitrary Operation coverage, preset overrides, streaming render, GUI |

H.3g.8b.2 Step 3 remains paused and F-H3G8A-01 remains Open. Neither is
resolved by E4. H.3, M5.1 as a whole, and full Project Format completion are
not claimed. Future roadmap candidates include richer effect audition
patterns and tail controls, more Project operations, streaming or bounded-memory export, and
broader Project validation; no next milestone implementation is part of E4c.
