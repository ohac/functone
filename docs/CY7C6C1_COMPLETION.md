# CY7c.6c.1 — Production Host Stereo Stateful Processing

Status: **Complete** for the direct ABI v2 Production Host API. Project v2,
standalone CLI rendering, graph mixing, Node Output, Stem, and Exact Range are
still Mono. CY7c.6c.2 and CY7c.6c.3 remain planned.

## Host API and negotiation

Added public `AudioChannelLayoutV2::{Mono,Stereo}` and layout-aware methods on
the existing `PluginRuntime`:

- `instantiate_instrument_v2_with_layout`
- `instantiate_instrument_v2_with_layout_and_budget_key`
- `instantiate_audio_v2_with_layout`
- `instantiate_audio_v2_with_layout_and_budget_key`

Existing methods remain source-compatible and always request Mono. Layout
selection is checked against the Bundle Manifest before Guest Create. An
Instrument requires zero inputs and one output matching the selected layout.
An Effect or Resonator requires one input and one output, both matching the
selection. Only `(1, mono)` and `(2, stereo_lr)` with planar Q4.28 i32 LE are
accepted. No upmix, downmix, channel-count conversion, multi-port, or in-place
mode is provided. One Store/Guest Instance processes both channels and retains
state across Process calls.

Create receives the selected channel count and existing numeric layout code.
The 24-byte Buffer Descriptor and every ABI record remain unchanged. Each
audio allocation is contiguous planar data (all left frames then all right
frames); byte length is checked as `frames * channels * 4`. Host input is
copied to separate Guest Memory. Input and output spans are checked for
overflow, alignment, bounds, and overlap. Guest-returned descriptors must
exactly match the Host contract and pass frame/channel byte-size validation.
The input sample slice remains unchanged after Guest execution.

`PluginExecutionDiagnostics` adds `processed_channel_frames` as an additive
field. `processed_frames` remains the audio timeline frame count, so Fuel per
frame uses time frames for both Mono and Stereo. Channel-frames are the
checked sum of `frames * channel_count`. Existing Fuel policy, Memory limits,
histogram, Store separation, and Poison-on-failure behavior are reused.

## Synthetic Host tests

Four Wasmtime Host tests use an in-test synthetic ABI v2 Guest with no external
assets:

- Stereo Instrument negotiation, planar left/right values, persistent frame
  clock, Reset, and equal Host output for Process partitions 256/512/1024/2048/
  4096.
- Stereo Effect cross-channel arithmetic with distinct known left/right input;
  output order and exact expected samples are checked, and the Host input is
  unchanged.
- Mono API against Stereo Manifest and mismatched Effect ports are rejected
  before Guest Create. Stereo malformed input length is rejected.
- Detailed diagnostics on/off produces identical Stereo PCM and total Guest
  Fuel. For three Stereo frames, diagnostics report 3 timeline frames and 6
  channel-frames.

The stereo WAT Guest verifies the Create channel count/layout values. The
existing Host tests continue to cover Mono stateful Process, audio input,
Memory bounds/grow, Fuel exhaustion, traps, output descriptor failures,
destroy failures, and v1 behavior through the same shared runtime path.

No Stereo WAV was needed for this Host-only milestone. A Project or CLI render
does not yet instantiate Stereo, and no external Piano, Cymbalium, or SF2
Bundle was used.

## Limits and handoff

All ABI v1 and ABI v2 Binary Contract encodings are unchanged. This milestone
only makes the existing ABI's two-channel fields usable by the direct
Production Host API. Project Format v1/v2 semantics, render/mix paths, and the
ABI v2 Standalone CLI remain Mono. CY7c.6c.2 must implement Project graph
channel negotiation; CY7c.6c.3 must implement Stereo mixing and Full/Node/Stem/
Exact Range consistency. Neither stage is included here.
