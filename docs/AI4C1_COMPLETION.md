# AI4c.1 Completion — DAG Node Output Render

## Scope and implementation

AI4c.1 is complete for the bounded Early CLI subset. The render command can
write one existing top-level Audio Node Output to PCM16 or PCM24 WAV. Selection
uses the Project Graph ID, Node ID, and Output Port ID; it never publishes
Runtime numeric IDs or adds an Output definition to the Project.

```sh
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --json
functone render examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --port audio -o piano-node.wav --stats --json
functone render examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --port audio --range 8s:12s -o piano-node-range.wav --json
functone analyze piano-node.wav --spectral --spectral-features --loudness --true-peak --json
```

The implementation reuses the Early CLI Project readers, lowering, Preflight,
`AudioGraph` root evaluation, existing Q4.28 `PositionedAudio`, and PCM WAV
encoder. `AudioGraph::render` evaluates the selected root with its required
upstream Audio, Control, and Sidechain inputs. It does not disable dependencies
or bypass shared nodes. Downstream nodes are not included. This is observation
of a signal in the original DAG, not Solo Render, Source Separation, or a
Mix Contribution estimate.

For Sequence compositions, the current bounded path prepares the configured
Sequence and Sample source buffers, lowers the composition and evaluates the
requested Audio root. Its Preflight retains the full composition resource
accounting, including intermediate work not needed by that particular root.
This avoids under-reporting resources while the Early CLI still prepares all
configured source buffers. A primitive-only Graph uses the existing Graph
lowering and accounts the graph's intermediate buffers.

Supported observation points are top-level Primitive Audio nodes, Sequence
Renderer Audio nodes, Sample Renderer Audio nodes, and composed Audio nodes
such as Mix/Effect nodes where the existing Early CLI Reader supports them.
The current Audio output port ID is `audio`. Non-Audio/unknown ports, unknown
Graph or Node IDs, and unsupported Graph Instance nodes fail explicitly.
Voice Graph internal per-note taps and Sequence Occurrence-specific taps are
not supported. Preview is rejected for Node Output; Full and Exact Range are
supported. Exact Range renders the Node's full signal and crops the requested
half-open frame interval after checking the Node's own extent. No Range
clamping, resampling, channel conversion, normalization, or padding occurs.
Supported Node outputs have frame-zero time origin; a nonzero origin is
rejected rather than shifted implicitly.

The selected Node keeps its sample rate, channel count, and native length.
`--stats` describes the quantized WAV. `node_output.internal_sample_peak`
describes the actual emitted range in normalized Q4.28 units. The
`pcm_out_of_range_count` counts samples whose ties-to-even conversion to the
selected PCM integer format exceeds its signed rail before the existing
encoder clamps. It is distinct from WAV Full-scale Count and says nothing
about clipping or saturation earlier in the DSP graph. Internal Q4.28 has
headroom beyond PCM16/PCM24; the WAV alone cannot recover over-range internal
values.

## Render report

The existing Render Report Version 1 is retained. Successful Node Output
reports identify `selection.kind: node_output`, `graph_id`, `node_id`,
`port_id`, and the selected Resource Profile. `node_output` contains the
Node kind, a primitive Operation ID when applicable (null for Renderer
definitions without an Operation ID), sample rate, channels, native and emitted Frame
range, known frame-zero origin, internal peak, and PCM out-of-range count.
`output`, optional encoded-WAV statistics, Resource Usage Summary, elapsed
time, and SHA-256 describe the published WAV. Timing covers the CLI render
command from argument processing through optional statistics; it excludes
process/Nix launcher startup. Failures return status `failed` and null output
metadata. Validation, Range, Resource, and Output-path failures happen before
atomic publication, preserving any prior destination.

Representative abbreviated report fields (values depend on the selected
Node/format):

```json
{
  "render_report_version": 1,
  "status": "success",
  "selection": {
    "kind": "node_output",
    "graph_id": "main",
    "node_id": "room",
    "port_id": "audio",
    "resource_profile": "standard"
  },
  "node_output": {
    "node_kind": "primitive",
    "operation_id": "reverb",
    "sample_rate": 48000,
    "channels": 2,
    "native_frames": 1536000,
    "start_frame": 0,
    "end_frame": 1536000,
    "time_origin_frame": 0,
    "time_origin_known": true,
    "internal_sample_peak": 0.1827647537,
    "pcm_out_of_range_count": 0
  },
  "output": {
    "frames": 1536000,
    "encoding": "PCM24",
    "sha256": "e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6"
  }
}
```

The report preserves existing Resource fields and render exit behavior. The
selected signal remains the original DAG node signal: summing Node outputs
does not in general reconstruct the final mix because downstream and shared
effects, nonlinear processing, fixed-point quantization, saturation, and PCM
conversion affect that relationship.

## Verification

CLI integration tests compare a Sine Node Output byte-for-byte with its Graph
Output, compare Exact Range against a PCM frame slice of the Full WAV, check
pre/post Gain and PCM over-range reporting, and verify that an invalid
non-Audio port leaves an existing destination untouched. They also exercise a
Sequence Renderer, Effect, and external Sidechain; the selected Compressor
output matches the same node exposed as the Graph Output, confirming its
upstream Sidechain remains connected.

Frequency of Blue was inspected and rendered at the `piano`, `bass`, `drums`,
`balance`, and `room` Audio outputs. It has three renderer nodes, followed by
Mix and Reverb. The `room:audio` Node Output matched the established full
Project WAV byte-for-byte. The following Debug CLI one-run render observations
include Project reading/Preflight and are not benchmarks:

| Node | Frames / channels | SHA-256 | Render time |
|---|---:|---|---:|
| piano | 1,536,000 / 2 | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | 8.806 s |
| bass | 1,536,000 / 2 | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | 8.374 s |
| drums | 1,536,000 / 2 | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | 8.348 s |
| balance | 1,536,000 / 2 | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | 12.147 s |
| room | 1,536,000 / 2 | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | 13.939 s |

The existing analysis CLI successfully analyzed all five emitted WAVs with
Spectral Features, Loudness, and True Peak enabled:

| Node | Peak dBFS | Integrated LUFS | True Peak dBTP | Below-20-Hz band power | JSON bytes |
|---|---:|---:|---:|---:|---:|
| piano | -11.280 | -24.577 | -11.274 | 0.00015476 | 27,067 |
| bass | -25.933 | -36.702 | -25.926 | 0.0000000077 | 36,166 |
| drums | -6.464 | -22.633 | -6.464 | 0.0000054003 | 36,971 |
| balance | -13.290 | -27.248 | -13.281 | 0.00007516 | 19,676 |
| room | -14.762 | -28.670 | -14.752 | 0.00006844 | 18,522 |

Each Node report uses the same Frequency of Blue Full composition Preflight:
456 expanded notes / 1,024, 1,536,000 selected-node output frames / 8,000,000,
4,608,000 renderer output frames / 16,000,000, 15,849,600 cumulative voice
graph node frames / 16,000,000, 15,360,000 intermediate channel frames /
16,000,000, and maximum gate polyphony 12 / 64. The resource values are
composition-plan values; they are not a measurement of the selected Node's
standalone memory use.

These measurements are signal observations, not claims about audible quality
or proof that any one node causes a perceived issue. The below-20-Hz band can
include DC and FFT-window effects; isolating a cause requires examining the
source and effect path. No listening assessment was performed.

The four established full-render regressions are:

| WAV | Expected SHA-256 | Result |
|---|---|---|
| 32-bar Jazz, `large` profile | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | match |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | match |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | match |
| Frequency of Blue Preview 8–12 s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | match |

The test suite also covers pre-existing Render, Range, resource, Discovery,
Inspection, Timeline, Analysis and Editing paths. Only AI4c.1 is complete;
AI4c.2/AI4c.3, AI4d and AI4 as a whole remain planned. M5.1 and Allocation
Verification remain deferred. AI4c.2 should define multi-output shared-work
behavior and distinguish Node Tap, pre/post-effect output, Solo Render, and
Mix Contribution before promising Stem alignment or additive reconstruction.

Final verification commands passed:

- `nix develop -c cargo fmt --all -- --check`
- `nix develop -c cargo test --workspace --locked`
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
- `nix develop -c cargo check --target wasm32-unknown-unknown -p functone-cli --locked`
- `nix develop -c cargo check --target wasm32-wasip1 -p functone-cli --locked`
- WASI Release smoke build and `nix develop -c wasmtime run
  target/wasm32-wasip1/release/wasm-smoke.wasm`
- `nix build .#functone`
- `git diff --check`

`nix flake check` completed successfully and evaluated the package and check
derivations, but reported **zero runnable flake checks**. Its success is not
counted as an executed test. The WASI smoke harness also evaluated an Audio
Graph root with its upstream Source/Gain dependency and asserted the returned
buffer and frame origin.
