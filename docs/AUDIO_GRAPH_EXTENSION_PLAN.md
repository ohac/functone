# Project v2 Audio Graph Extension Plan

## Current contract

Project v2 negotiates channel shape from the validated Manifest. Audio is
planar signed Q4.28, connections require exact channel count/layout/sample
format, and there is no implicit upmix/downmix. One-input Effect/Resonator
nodes are supported; fan-out is supported, but fan-in is not. Root mixing is
deterministic in Project order, uses wide accumulation and one final
saturation. Full, Node, Stem, and Exact Range reconstruct state from frame 0.
The Project's declared render extent remains authoritative; Plugin tails do
not extend it automatically.

## Proposed sequence

| Stage | Capability | Main decisions / checks | Dependency |
|---|---|---|---|
| AG1a — Explicit channel nodes | Mono-to-Stereo and Stereo-to-Mono conversion as explicit graph nodes | Define matrix coefficients, exact Q4.28 rounding, saturation point, headroom and L/R order. No automatic conversion. Test exact range and every render target. | CY7c complete |
| AG1b — Gain and Pan nodes | Deterministic gain for Mono/Stereo and explicit Pan | Define fixed parameter representation and range. Decide mono pan law (linear vs constant-power); Stereo balance semantics must not collapse channels. Avoid hidden normalization. | AG1a design; may be implemented separately if no shared schema changes |
| AG1c — Explicit Mix node | Ordered multi-input Mono or Stereo fan-in | Inputs must share exact shape. Stable input order, wide accumulation, one final saturation; checked resource accounting for live input buffers. | AG1a; AG1b optional |
| AG1d — Stereo Master Effect examples | Route a Mix node through an ordinary Stereo Effect before output | Keep “master” a graph convention, not special DSP semantics. Confirm one Process per source block and correct tails. | AG1c and ABI v2 Stereo |
| AG1e — External PCM source | Read-only explicit audio source node | Resolve through an authorized, hash-checked local data binding; channel/rate/frame extent and explicit resampling policy. | PD1/PD2; no implicit rate conversion |
| AG1f — Latency and Tail | Query/use Plugin latency, finite/infinite tail, and render extent rules | Define compensation, Exact Range pre-roll/state reconstruction, tail cap, choke behavior and project-end policy. Never infer an unbounded render length. | Scheduler and graph resource review; can be designed earlier but integrate after stable nodes |

AG1a/AG1b can be designed in parallel. AG1c depends on explicit shape and
mix numeric rules. AG1d depends on Mix. AG1e depends on PD2's content identity
and resolver. AG1f is orthogonal in design but affects all render paths and
should be integrated only after node/extent contracts are settled.

## Numeric and graph invariants

- No implicit channel conversion or hidden gain.
- Preserve planar Q4.28 through graph processing; conversion to PCM occurs at
  output encoding only.
- Define every rounding, saturation, and accumulation boundary before coding.
- Stable order is part of Mix identity; JSON map iteration must not choose it.
- Use checked arithmetic for channel-frames, edge buffers, capture buffers,
  and all Project preflight estimates.
- Validate type/port shape, cycles, duplicate connections, and resource budget
  before Guest DSP calls.
- Every new node must preserve Full/Repeat, Node, Stem and Exact Range
  correspondence, including state reconstruction from frame zero.
- Never automatically add a Plugin tail to the Project extent without an
  explicit bounded policy.

The external PCM source is the only item in this sequence that depends on
Plugin static-data binding. All proposed graph operations should remain
usable with synthetic Guests and require no Host interpretation of
Plugin-specific data.
