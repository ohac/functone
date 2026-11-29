# Architecture

## M0 workspace (proposed)

```text
Cargo.toml
Cargo.lock
rust-toolchain.toml
flake.nix
flake.lock
AGENTS.md
README.md
crates/
  functone-core/
  functone-dsp/
  functone-cli/
  functone-wasm/
docs/
.github/workflows/ci.yml
```

- core: portable audio types, graph and render interfaces (future).
- dsp: portable built-in processing (future); depends on core.
- cli: native binary named functone; depends on core/dsp as needed.
- wasm: thin bindings layer; depends on portable crates; no browser UI yet.

M0 creates only minimal compiling skeletons. Do not implement speculative interfaces or DSP. A simple version command and smoke tests are sufficient. WASM crate may use cdylib/rlib; introduce wasm-bindgen only if a minimal binding smoke test needs it, not a JS framework.

## Later separation (not required in M0)
- functone-seq: note representation, tuning, tempo, MIDI import/export.
- functone-project: versioned project model, validation and serialization, portable.
- functone-runtime: native filesystem/cache/process scheduling and render orchestration.
- functone-harness: external process protocol, VST3 adapter integration.
- functone-server: HTTP API and UI serving.
- functone-mcp: adapter over shared application operations.
- web/: UI; possible separate static browser-only app using WASM.

Portable dependency direction: DSP/seq/project -> core as needed; native runtime and WASM adapter consume portable libraries, never vice versa. Keep Git, LFS, filesystem, system clocks and process management outside portable crates. Do not require no_std; std is acceptable where supported on WASM.

## Audio model (M1)

Storage is signed i32 Q4.28 per sample, planar; conceptual indexing
`audio[channel][frame]`. Channels have equal frame counts; buffers require at
least one channel and allow zero frames. Their storage is private and channel
access uses slices. DSP intermediates may use wider integers or f64.

`FramePosition` is signed i64 and `FrameCount` is unsigned u64. Ranges are
half-open. A `PositionedAudio` pairs a position with a buffer; out-of-range
timeline reads return silence through a distinct API. Arithmetic and host-size
conversions are checked. Sample rate is explicit metadata; no implicit
resampling or channel conversion occurs.

PCM byte conversion is portable core functionality; file access belongs to
the native CLI. M1 supports PCM16/PCM24 RIFF WAV only. Sine generation is a
whole-buffer portable DSP operation and does not introduce a render graph or
fixed realtime block size.

See [numeric format](NUMERIC_FORMAT.md) for the Q4.28 contract.

## Rendering graph (M2)

The graph is a DAG with typed input/output ports; M2 implements Audio ports
only. Audio values are `PositionedAudio`; channel count is a runtime property,
separate from port count. Nodes have zero or more inputs and one or more
outputs. Outputs may fan out; each input accepts at most one connection.
Multiple inputs are combined explicitly by a Mix node. Validation rejects
unknown nodes/ports, type mismatches, missing required inputs, duplicate input
connections, and cycles. Rendering follows topological order and evaluates
only dependencies of requested output ports, once each, sequentially.

Mix uses a row-major Q4.28 coefficient matrix: rows are output channels and
columns follow input-port order, then channel order within each input. Products
accumulate in i128 and quantize/saturate once per output sample. The default
time range is the minimum contiguous range covering nonempty inputs; empty
inputs do not expand it. When all inputs are empty the output is empty at frame
position zero. Out-of-range input samples are silence.

## Reproducibility utilities (M3)

Core exposes streaming SHA-256 Content/Positioned hashes, shape-checked Audio
Diff statistics, A-B null buffers, and in-memory PCM Freeze. The DSP layer
builds versioned Render Keys and owns cache policy/storage. Its first storage
is process-local memory; portable core remains free of filesystem, network,
clock, and entropy dependencies. Pure cache entries include runtime identity;
Impure nodes are evaluated every request. M3 does not persist cache entries.

Module protocol will support generation, transformation, multiple inputs/outputs and analysis. Do not commit to trait signatures, serialized project format, cache layout or buffering strategy in M0.
