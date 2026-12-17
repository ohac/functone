# AI6b.2 — Voice Envelope Consistency

Status: **Complete** for the current Early CLI scope. AI6b.2a investigation,
AI6b.2b implementation, and AI6b.2c integration verification are complete.
AI6b.3 and later AI6b work remain not started; AI6b and AI6 remain in
progress.

## Integration scope and compatibility

AI6b.2c used derived copies of three previously submitted Projects. Their
original files were not edited. Eleven derived Projects (four T01 conditions,
four T02 conditions, and three T03 conditions) passed `validate --profile
large`, rendered successfully, and produced the same SHA-256 on a second
render. Each P0 WAV matched the previously recorded submitted-WAV hash under
the AI6b.2b Release Binary.

The variants added only the requested paired Attack/Release values to the
selected Renderer and its Voice Graph declarations. No Production Rust code,
Project Format, CLI, DSP operation, preset, or Resource limit changed in this
stage. The current Native Release Binary was built from the unchanged Production sources with Rust/Cargo 1.85.1 and has SHA-256
`088142edc8f673cd1698b13a3b59f691f6bf52fbdb05b7b959c58feef53af522`. The 11 derived render variants were re-rendered under this binary; T01/T02/T03 original-submission outputs and both revision submissions matched their recorded WAV hashes. The nine AI5f canonical WAV/Stem outputs were also checked against `benchmarks/ai5f/canonical_hashes.json` and all matched.
Detailed per-trial Projects, WAVs, reports, Timeline data, and listening clips
are kept in the private investigation area, outside this repository.

Across the comparisons, expanded Note counts and logical output extents stayed
constant. Planned Voice graph work increased with the selected Release lengths;
the largest tested derived Project used 25,001,076 cumulative Voice graph
node frames and remained under its existing `large` limit. Renderer output
and intermediate work were governed by the existing composition/effect graph
extents in these cases. Detailed per-trial plans and measurements remain in
the private Trial Kit.

These are preflight work estimates, not heap sizes or measured RSS. Note
counts, logical outputs, and intermediate work in these projects were not
inflated by the new Envelope settings; planned Voice graph work increased by
the Release extent. T03 remains below its existing `large` intermediate-frame
limit. No limits were raised.

## Audio and Node Tap observations

Node Tap outputs were generated from the same full-render conditions. In T02,
the five non-target renderer taps (`keys`, `bass`, `guitar`, `alto`, and
`vibes`) were byte-identical across P0–P3; the `kit` Tap changed. In T01, the
non-target renderer tap remained identical while the selected part Tap and
the resulting master changed. In T03, the changed percussion signal propagated
through the selected Compressor, Filter, Delay, mix, Reverb, and final Tap.
These Taps retain Node Tap semantics; they are not Solo Renders or additive
mix stems.

Full-file PCM analysis recorded Peak, RMS, Integrated Loudness, and estimated
True Peak for all 11 mixes and the relevant part/effect Taps. The private
report preserves those values and SHA-256s. Gate-boundary adjacent-sample
measurements over a complete mixed renderer were not monotonic across all
conditions: source-prefix changes and overlapping voices affect the summed
boundary. They are exploratory measurements (including a 0.05 amplitude
threshold), not a universal click test. No human listening was performed for
this verification; the comparison clips are for later listening.

## Cache, Envelope independence, and range checks

A regression fixture exercises three Renderer/Note conditions that resolve
the same GM Percussion source extent of 16,801 frames:

- Gate 12,000, Attack 12, Release 4,800.
- Gate 16,000, Attack 12, Release 800.
- Gate 12,000, Attack 240, Release 4,800.

The feature-enabled integration test observed one generated raw source and two
percussion cache hits while the three Node Taps remained different, confirming
that raw Source sharing does not share the per-Renderer Envelope result. The
existing source-key tests continue to cover exact generation inputs and
`Arc` identity.

Exact Range checks now cover a range beginning after Gate, a range containing
the Release endpoint, and full-render-crop sample equality. Preview remains a
smoke test only; no new Preview/Full identity guarantee is introduced. A
preflight limit-boundary test accepts exactly 74,248 cumulative Voice graph
node frames and rejects 74,247 for the eight-Note Attack 12 / Release 280
fixture. Validation does not render audio or bypass the configured limit.

## Public Example

[`gm_percussion_envelope.json`](../examples/authoring/gm_percussion_envelope.json)
is a self-contained two-bar, 48 kHz, 120 BPM GM Percussion Project with Kick,
Snare, Closed Hi-Hat, and Crash, explicit paired Envelope values, and no
external assets. It validates on the default Standard profile and renders
96,000 frames of mono PCM24. Two repeated Release renders matched at SHA-256
`96a52fc124717aa3cf16e271b95db844d22f2e9b3fbfe29ec3c5a1e7c1d9b6e6`.
Measured values were sample peak −5.681 dBFS, RMS −22.612 dBFS, Integrated
Loudness −22.390 LUFS, and estimated True Peak −5.394 dBTP. These measurements
describe the Example only and are not loudness targets.

Automated integration tests verify the public Example, its repeated render,
all 47 GM Percussion presets, source-cache sharing with independent Envelopes,
Envelope-free behavior, range extraction, and exact Resource-limit boundary.

## Finding disposition and remaining limits

- F-AI6A-009: resolved for the explicitly paired Envelope on a Gate-following
  GM Percussion source; literal and unrelated frame mismatches remain errors.
- F-AI6A-003: mitigated by an explicit authoring option and current guidance.
  Envelope-free waveform cuts are not automatically removed or marked fixed.
- F-AI6A-013: per-Note Release Override remains deferred; Envelope is
  Renderer-wide.
- F-AI6A-015 and other Resource findings remain for AI6b.3 investigation.

The 47-preset source-extent survey remains applicable: longer generated frame
counts do not preserve every preset's shorter-source prefix. This implementation
uses the actual requested extent for source generation and cache identity; it
does not alter synthesis, PRNG behavior, or establish cross-length prefix
identity. One-shot/natural release behavior, forced fades, automatic Envelope,
Resource Profile changes, and Persistent Render Cache are not part of this
milestone.
