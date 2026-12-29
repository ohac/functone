# CY7c.6c — Project v2 Stereo Stateful Output

CY7c.6c.1 added layout-aware Stereo processing in the Production Host, 6c.2
connected Manifest-negotiated Stereo buffers through the Project v2 audio DAG,
and 6c.3 exposed Stereo processing through public render outputs.

## Final contract

- Instrument roots and Audio Graph roots resolve Mono or Stereo exclusively
  from verified Manifest ports. Audio edges require exact layout and sample
  format agreement. Mixed-layout roots fail before Guest Create.
- Root order is retained from Project JSON. Each channel is accumulated in i64
  independently and saturated once to i32. No gain normalization or channel
  conversion is performed.
- The existing `AudioBuffer` and WAV encoder publish PCM16/PCM24 Mono or Stereo.
- Full, Repeat, Node Output, Stem, and Exact Range share the Project v2
  scheduler. Node Output uses only its dependency closure. Stem targets receive
  independent Guest state and may mix Mono and Stereo files in one operation.
- Exact Range reconstructs state from frame zero and captures the selected
  half-open interval.
- Project Validate performs Manifest, port, graph, resource, and output-size
  checks without Guest DSP. Fuel and Memory limits are unchanged. Channel-frame
  accounting is distinct from timeline-frame accounting.

## Verification

The 6c.3 record documents synthetic tests for Stereo Instruments, Effects,
Resonators, effect chains, fan-out, two- and three-root mixes, mixed Mono/Stereo
Stems, block-size invariance, Manifest clamping, Exact Range, WAV channel
headers, diagnostics, and saturation. It also records the combined regression
results and any platform limits for this change.

## Remaining limitations

Standalone ABI v2 Instrument Test remains Mono-only. Project v1 remains
unchanged. Audio fan-in, external audio input, sidechain, multiple ports,
automatic tail extension, and implicit Mono/Stereo conversion remain
unsupported. CY7c.6c is complete; CY7c.6c does not authorize work on later
roadmap milestones.
