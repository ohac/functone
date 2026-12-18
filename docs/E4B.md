# E4b — configurable render budgets

E4b makes the Early CLI's execution budgets explicit without adding resource
settings to Project Format v1. The `standard` profile is the default and
retains the E4a limits. The `large` profile supports longer arrangements.
Profiles and overrides affect acceptance only: they do not change a successful
render's audio, its Render Key, or Project meaning. They are not a promise of a
particular memory footprint; frame-work totals are not bytes or RSS.

## Profiles

| Configurable budget | Unit | standard | large | Absolute CLI ceiling |
|---|---:|---:|---:|---:|
| `expanded_notes` | notes | 1,024 | 8,192 | 32,768 |
| `output_frames` | frames | 8,000,000 | 32,000,000 | 48,000,000 |
| `renderer_output_frames_sum` | frames | 16,000,000 | 128,000,000 | 256,000,000 |
| `cumulative_voice_graph_node_frames` | node_frames | 16,000,000 | 128,000,000 | 256,000,000 |
| `intermediate_channel_frames` | channel_frames | 16,000,000 | 128,000,000 | 128,000,000 |
| `harmonic_stack_partial_frames` | partial_frames | 32,000,000 | 256,000,000 | 512,000,000 |
| `maximum_gate_polyphony` | voices | 64 | 128 | 256 |

AI6b.4c adds an explicit Native-only `native_authoring` profile. It inherits
all `large` values except `intermediate_channel_frames`, which is 512,000,000;
the per-profile override ceiling for that resource is also 512,000,000. Its
other six values and override ceilings are the same as `large`. This additive
profile does not alter the `standard` / `large` values above or change the
default.

The override ceilings are implementation safety ceilings, not memory
guarantees. The CLI also reports fixed limits, including bounded JSON input,
depth and token sizes, Graph Node/connection counts, Sequence expansion depth,
and Mix dimensions. These limits cannot be overridden. Parser syntax and
Resource validation continue to reject malformed input, cycles, invalid DSP
parameters and integer overflow under either profile.

## Commands

```sh
functone limits
functone limits --profile large --json
functone limits --profile large --limit output_frames=48000000 --json

functone validate song.json --profile large --json
functone render song.json --profile large -o song.wav
functone project validate song.json --profile large --limit expanded_notes=12000
functone project render song.json --profile large --limit output_frames=48000000
```

The profiles are `standard` and `large` on every target; Native builds also
offer the explicit `native_authoring` profile. WASI and WASM do not offer it
and reject it if requested. Omission means `standard` on all targets.
Repeated `--limit KEY=VALUE` entries override the selected profile and each
resource key can be supplied once. Values are nonnegative decimal `u64`
integers and must be at or below their per-resource implementation ceiling.
Unknown keys, fixed limits, duplicate keys, malformed numbers and values over
the ceiling are errors. Validate, selected Project Info and Render receive the
same effective limits. Validation still performs no DSP rendering.

JSON reports include `resource_profile`, effective `resource_limits`,
resource estimates, and whether each estimate exceeds its configured budget.
On failure, the structured diagnostic identifies the first known exceeded
resource, its required amount and its effective limit. Work counters such as
channel-frames and node-frames do not represent allocated memory. A passing
preflight cannot guarantee that operating-system allocation or runtime DSP
execution will succeed.

## 32-bar Jazz Demo

`examples/early_cli/jazz_demo_32bars_project.json` reuses the 16-bar P0
arrangement sequences twice through Sequence Instances. At 48 kHz and 120 BPM
the logical output is 3,072,000 frames (64 seconds), stereo. Its preflight
counts 832 expanded renderer-notes, 18,432,000 renderer output frames,
23,500,800 voice-graph node-frames, and 30,720,000 intermediate channel-frames.
The first standard-profile failure is the cumulative voice node-frame budget;
`large` accepts it. The resulting WAV is an offline PCM24 Stereo render. This
Profile does not make long rendering streaming or out-of-core.

An additional 96-bar verification Project was generated temporarily from the
same reusable arrangement (six repeats of each 16-bar sequence), not added to
the repository. At 120 BPM it rendered to 9,216,000 Stereo frames (192
seconds). Its preflight used 2,496 expanded renderer-notes, 55,296,000
renderer output frames, 70,502,400 voice-graph node-frames, and 92,160,000
intermediate channel-frames. The large-profile render completed and the WAV
header matched the preflight's 48 kHz, two-channel extent.

Allocation Verification and F-H3G8A-01 remain open/deferred; no allocation or
RSS guarantee is inferred from these budgets. E4c adds `functone init` without
changing these profiles. Streaming, chunk rendering and more profiles remain
out of scope except for the measured, explicit Native authoring budget above.
Its calibration admitted a T03-derived project with about 195 seconds of actual
output and a 320-second repetitive Jazz fixture; different structures may hit
other unchanged limits first. See [`AI6B4C_NATIVE_AUTHORING_PROFILE.md`](AI6B4C_NATIVE_AUTHORING_PROFILE.md)
for the full plans, measurements and limits.
