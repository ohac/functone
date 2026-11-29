# Architecture

## MIDI boundary (M4.6)

`functone-seq::midi` parses and generates SMF byte slices and returns
sequence-domain values with track/channel provenance and structured
diagnostics. Filesystem access remains at the caller. MIDI tracks remain
separate sequence tracks, and tempo maps to the existing rational `TempoMap`.
Import does not render or select an instrument. Export reports losses and
uses deterministic event ordering. Core remains free of MIDI concepts.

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
  functone-seq/
docs/
.github/workflows/ci.yml
```

- core: portable audio types, graph and render interfaces (future).
- dsp: portable built-in processing (future); depends on core.
- cli: native binary named functone; depends on core/dsp as needed.
- wasm: thin bindings layer; depends on portable crates; no browser UI yet.
- seq: portable musical time, tuning, and note sequencing; depends on core/DSP
  and does not add music-specific types to core.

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

## Basic sound sources and controls (M4.1)

The graph carries distinct `Audio` and scalar `Control` values. Control values
are finite `f64` and may be constant, a frame-positioned point curve, or an
explicitly positioned sample sequence. Constants apply at every frame;
curves hold endpoint values outside their point range; sampled controls return
zero outside their half-open stored range. Curves must be nonempty, finite,
and strictly ordered. Step and Linear segments are supported. A Linear segment
interpolates in `f64` and is Pure; constants, Step segments, and sampled
values are Exact. Audio and Control ports are never implicitly converted.

M4.1 adds controlled sine generation, additive sine components, scalar-control
FM and PM, and seeded white noise. Oscillator phase is measured in cycles at
frame zero. It emits `sin(2π phase)` and advances after each frame by that
frame's instantaneous frequency divided by sample rate, preserving continuity
under frequency modulation. FM changes instantaneous frequency before
integration; PM adds a control-scaled phase offset in cycles. Additive output
is summed without normalization and quantized once per frame. Noise uses fixed
SplitMix64 and explicit seeds, with no ambient entropy. Floating-point
oscillators and interpolation are Pure; seeded integer noise and raw control
data are Exact. M4.1 does not introduce musical time, note naming, MIDI,
samplers, analysis, or filters.

`ControlGain` is an explicit Audio × Control node that evaluates controls at
the positioned audio frames, preserves the audio range and shape, and
quantizes each output sample once. Additive, FM, and PM graph nodes accept
Control input ports for amplitude envelopes; their other controls represent
frequency or dimensionless modulation according to the operation contract.
Frequency controls are Hz. Amplitude controls are linear multipliers with
`1.0` as the +1.0 Q4.28 / 0 dBFS reference; values may exceed [0, 1]. FM
modulation is dimensionless and scales frequency deviation in Hz. PM
modulation is dimensionless and scales phase depth in cycles.

## Musical time and sequencing (M4.2)

`functone-seq` owns rational beat positions/durations, rational BPM tempo maps,
arbitrary-ratio tunings, and note events. A beat is a quarter note. Tempo maps
are piecewise constant; their base tempo applies before their first change and
each change applies from its beat onward. Beat zero corresponds to frame zero.
Conversion integrates all crossed tempo segments in checked rational
arithmetic and rounds only the final absolute frame position to nearest-even.
Note/gate frame lengths are differences between independently converted
absolute endpoints. Tempo ramps and PPQ are not part of M4.2.

Tunings map signed degrees through a repeating ratio list under any finite
period ratio greater than one. They can generate equal divisions but do not
special-case 12-TET or assume an octave. Arbitrary positive Hz pitches are
also accepted. Frequency calculation uses floating point and is Pure.

Note sequences allow polyphony. Each event carries start beat, note duration,
gate duration, pitch (scale degree or Hz), and linear amplitude. Planning
resolves each absolute boundary separately. A voice-render callback receives
the planned frame positions and produces audio relative to note onset; its
buffer may extend before onset or past gate end to include attack/release.
The sequencer shifts and combines these voices with the existing explicit Mix
Matrix. A `RenderedVoice` supplies its intrinsic classification; the
`RenderedSequence` result propagates the weakest class from its renderers and
pitch/tuning resolution. Degree lookup is Pure, direct-Hz planning and
integer-time mapping are Exact. No MIDI, realtime voice limits, or event-loop
scheduling is added.

## Sampler (M4.3)

The sampler is a DSP transform over an in-memory `AudioBuffer`; a typed Audio
graph input may provide a `PositionedAudio` from a fixed source or another
DSP. The source timeline position is ignored for local sample indexing. A
validated half-open source range and an initial local position define the
read region; output start and length independently define timeline placement.
Output channel count is inherited from the source.

Source and output sample rates are explicit. For each output frame the read
head advances by `playback_rate * source_rate / output_rate` source frames.
Playback rate is a per-frame Control value: 1 preserves speed, 0 holds the
current location, positive values move forward, and negative values move
backward. The read occurs before advancing; controls are sampled at the
absolute output frame. This is explicit sample-rate conversion inside the
sampler, with no implicit graph conversion.

Nearest Neighbor chooses the nearest source frame with ties-to-even. Linear
interpolation uses adjacent raw Q4.28 samples, treats missing One Shot taps as
silence, applies linear amplitude, and quantizes/saturates once per output
sample using the Q4.28 ties-to-even rule. The operation does not normalize.
Neither method applies an anti-alias filter; playback that skips source frames
can alias.

One Shot reads only the source range and yields silence outside it. Forward
Loop and Ping Pong Loop map positions into an explicitly nested, non-empty
half-open range. Forward Loop wraps modulo its frame length and wraps the
linear interpolation tap at the end. Ping Pong reflects without repeating
turnaround endpoints; a one-frame loop holds its only sample. Empty loop
ranges are rejected. Initial positions are mapped into the chosen loop. No
crossfade or gate-triggered release behavior is implemented. Fractional
read-head accumulation makes sampler nodes Pure; same-rate, 1.0 playback with
Nearest Neighbor is nevertheless bit-exact and covered by a shared vector.

`functone-seq` can drive a sampler per note: target Hz divided by the
recorded reference Hz sets the playback-rate multiplier. Note/tuning resolution
stays outside DSP. Examples decode optional WAV input in the native example
program only; neither core nor DSP accesses files.

## Filters, EQ, dynamics (M4.4)

Biquad filters use RBJ Audio EQ Cookbook coefficient equations, normalized by
`a0`, and direct-form I difference equations. Frequency controls are Hz and
are sampled at each absolute input frame; Q, gain dB and shelf slope are
sampled likewise where applicable. Constant parameters reuse coefficients;
changed parameters replace coefficients while preserving each channel's two
input and two output history samples. Every render starts histories at zero.
Invalid parameters, non-finite coefficients, or a non-finite state/output fail
the render. Each output sample is converted from f64 once through Q4.28
nearest-even rounding and saturation.

Supported modes are Low Pass, High Pass, constant-peak Band Pass, Notch,
Peaking EQ, Low Shelf, High Shelf, and All Pass. Frequency is strictly
between zero and Nyquist; Q is positive for Q-based modes (shelves do not use
Q), and shelf slope is in `(0,1]`.
Peaking/shelf gain is dB relative to normalized amplitude 1.0. Cascading
ordinary Biquad graph nodes builds multi-band EQ.

Compressor detector level is the maximum absolute normalized amplitude across
detector channels. It maps to dBFS using `20*log10(level)`; silence is negative
infinity and yields unity gain. A lookahead L examines inclusive absolute
frames `[t,t+L]`; missing detector frames are zero. The same detector drives
every main channel. External sidechain channel count is independent and its
range aligns by absolute frames. Lookahead is analysis only: main output
position, channel count, and frame count are unchanged.

Hard knee follows the threshold/ratio static curve. Soft knee quadratically
blends uncompressed and compressed dB regions. Gain reduction uses a linear
gain-domain one-pole smoother. For attack or release N frames its coefficient
is `exp(-1/N)`; N=0 applies the new gain immediately. Initial gain is unity.
Threshold and makeup gain are per-frame Controls in dBFS/dB. Linked gain is
common across main channels, preserving stereo balance.

Sample Peak Limiter uses forward peak lookahead, immediate gain reduction,
and a release one-pole toward unity. Ceiling is dBFS. A final raw-Q4.28 guard
ensures quantization does not exceed the requested sample peak. There is no
artificial output delay. Sample Peak limiting checks stored samples only; it
does not detect reconstructed inter-sample peaks as a True Peak limiter would.
Filters, compressor and limiter are Pure, with fresh local state for every
render. No automatic normalization or tail extension occurs; callers
explicitly pad input when they need more filter decay frames.

Exact coefficient tables and compressor/limiter equations are specified in
[DSP_M4_4.md](DSP_M4_4.md).

## Analysis modules and data (M4.5)

Analysis is a first-class, immutable, tagged graph value on a dedicated
`Analysis(kind)` port, alongside Audio and Control. Port kinds distinguish
Peaks, Levels, Waveform, Spectrum, Spectrogram, NoiseFloor, DynamicRange,
Loudness, and PeakNormalization; incompatible subtype connections fail
validation. Results use shared `Arc` storage for large arrays. Analysis nodes
may be requested as graph outputs, have inputs and dependencies, and
participate in hash/cache/reproducibility propagation. Conversion to Control
is always explicit. Nodes can emit a bundle of typed values; peak
normalization emits Audio and its structured rational gain record.

Analysis scope is an optional absolute half-open frame range intersected with
the actual PositionedAudio range. No out-of-range silence is included.
Integer peak data and waveform min/max are Exact; level statistics, FFT/STFT,
noise/dynamic estimates and loudness use f64 and are Pure. See
[DSP_M4_5.md](DSP_M4_5.md) for the range, units, algorithms, output layouts,
resource limits and loudness caveats.

M4.5 FFT/STFT use RustFFT in f64, reusable per-request plans/windows and
checked resource bounds. Loudness requires explicit Mono or Stereo layout;
True Peak is tagged NotMeasured. No image generation, generic tensors,
surround guessing, filesystem access, persistent cache or M4.6 MIDI behavior
is introduced.
