# Decisions and design direction

## M4.6 — Standard MIDI File interoperability

- MIDI is an interchange boundary in `functone-seq`, not an internal pitch or
  time model. SMF Format 0/1 with PPQ is supported; Format 2, SMPTE and device
  I/O are excluded.
- Absolute ticks map exactly to normalized rational beats. Tempo uses the
  rational `60_000_000 / microseconds_per_quarter` BPM and defaults to 120.
  Conflicts at a shared tick resolve by ascending track and event order, with
  the last event taking effect.
- Import preserves track/channel/note provenance. Repeated same-pitch Note On
  events pair FIFO within each track/channel. Velocity maps to velocity/127;
  Note Off velocity is preserved as provenance, not used as amplitude.
- Default import pitch mapping is 12-TET A4=440Hz. Export is strict by
  default for pitch and tick positions; explicit approximation reports
  semitone cents error, velocity error, tempo quantization and PPQ timing
  error. Note Off precedes Note On at a shared tick; zero-length notes fail.
- Unsupported events are counted and located in diagnostics. MIDI cannot
  preserve render tails, arbitrary control signals, or Note Duration
  separately from Gate Duration. Precise byte and malformed-data rules live
  in `MIDI_M4_6.md`.

## Confirmed
- Rust implementation; MIT license intended.
- Offline-only rendering, no realtime processing requirements. Recording uses a separate tool.
- Project-wide fixed sample rate (e.g. 48 kHz); core positions use integer sample frames. Seconds and musical time are outside core. Explicit resampling modules.
- Internal samples: i32; planar (channel-separated) layout.
- Reproducibility levels named Exact, Pure, Impure. External VST3 processing is Impure.
- Git for project state; Git LFS for large source audio and frozen assets.
- The project name is **functone**. The user confirmed the name after checking
  GitHub and crates.io for existing projects with the same name.
- Internal samples use signed Q4.28 in `i32`, with ±1.0 represented as
  ±268435456. This preserves substantial DSP headroom while defining a
  predictable PCM reference level. Arithmetic uses ties-to-even rounding and
  saturation; the detailed contract is in `NUMERIC_FORMAT.md`.
- Audio buffers are planar with positive channel counts, equal channel lengths,
  and permit zero frames. Timeline positions are signed sample frames and are
  separate from buffer storage.
- M1 WAV scope is integer PCM16/PCM24. Core converts WAV byte slices and PCM;
  only the native CLI performs filesystem I/O. There is no implicit channel
  mapping, normalization, dithering, or resampling.
- M1 sine generation accepts arbitrary finite frequency in Hz, Q4.28
  amplitude, frame count, sample rate, and phase in cycles. Floating point
  sine output is classified Pure.
- M2 uses a DAG with typed ports; only Audio ports are implemented. Output
  fan-out is allowed and an input has at most one connection. Graph evaluation
  is demand-driven, topological, sequential, and evaluates each needed node
  once. Cycles, caching, parallelism and partial evaluation are excluded.
- M2 Mix uses an explicit row-major Q4.28 matrix, ordered by input port then
  channel, with i128 accumulation and one final ties-to-even quantization and
  saturation. The output spans the union of nonempty input ranges; all-empty
  inputs produce an empty buffer at frame zero.
- M2 classification propagates the weakest dependency/local classification;
  Gain, Reverse, Shift and Mix are Exact under the specified integer contract.
- Reproducibility ordering is Exact, Pure, Impure from strongest to weakest.
  Nodes expose intrinsic and effective values; effective values aggregate only
  dependencies of the requested output. Fixed PCM sources default to Exact;
  generated sources take an explicit classification. Sine nodes are Pure.
- M3 uses SHA-256 via RustCrypto `sha2`, with separate domain-separated
  Content Hash, Positioned Hash, and Render Key encodings. Canonical audio
  bytes encode sample rate, channels, frames, then planar little-endian Q4.28.
- Pure cache entries are scoped to the current process and include a runtime
  compatibility identifier; Impure computations are never skipped. Exact
  computations may consume any already-rendered input by its content hash.
- Audio diff reports exact integer statistics; RMS is in Q4.28 units using
  f64 square root, while integer differences/counts remain authoritative.
  Null audio uses A-B and saturates only when materialized as AudioBuffer.
- Freeze copies rendered Q4.28 PCM into an Exact Source without mutating the
  graph. Persistent storage remains deferred to M5.

## M0 bootstrap decisions
- Workspace and package version start at `0.1.0`; Rust 1.85.1 is pinned because
  it is the first stable release supporting edition 2024. Workspace crates use
  edition 2024 and declare Rust 1.85 as their minimum. No third-party Cargo
  dependencies are needed for the skeleton.
- `rust-toolchain.toml`, Nix dev shell, and CI all target Rust 1.85.1; the
  Nix shell obtains that toolchain through rust-overlay and includes rustfmt,
  Clippy, `wasm32-unknown-unknown`, Git and Git LFS.
- M0 portable crate smoke tests verify expected Cargo package metadata. M1
  replaces them with behavior tests for the confirmed sample, buffer, PCM,
  frame, and sine contracts.
- The MIT license uses conspicuous `[YEAR]` and `[COPYRIGHT HOLDER]`
  placeholders; replace them before release.
- Nixpkgs tracks `nixpkgs-unstable` to match the NixOS host; its revision and
  the rust-overlay revision are recorded in the generated `flake.lock`.
- M0 WASM checks compile and link the portable crates for
  `wasm32-unknown-unknown`; they do not execute the artifact in a browser or
  another WASM runtime.

## Design direction
- Arbitrary channel counts in core; initially stereo-focused UI.
- Native runtime and portable WASM subset; CLI/CUI, WebUI, API, MCP share a model.
- Render automatically after changes; playback consumes rendered audio. Cache unchanged results. Recording stays separate.
- Core does not understand notes, tuning, microtones, MIDI, beats, tempo, meter or grid. Sequencers convert musical descriptions into module inputs; independent or shared tempo maps are possible.
- Support noncausal operations, lookahead, reverse sound and whole-input processing; no fixed realtime block size required.
- Built-in sine/additive synthesis, FM, sampler, EQ, compressor, mix, gain, reverse. Larger instruments and VST3 through external harnesses.
- Treat bus/send/return as ordinary routing, branching and mixing rather than special core entities.

## Proposed, not yet final
- Tagline “Beyond real time.” and descriptor “An offline audio rendering
  engine.” remain proposed; the project name functone is confirmed.
- DAG-only graph initially; feedback internal to a module.
- Signed frame positions and unsigned frame counts; exact ranges and negative-frame handling pending.
- Mix matrix for arbitrary channel mapping; explicit channel conversion.
- Freeze Impure results into immutable audio assets; no automatic rerun of frozen nodes.
- Initial crate layout and milestone criteria in accompanying documents.

## M4.1 — basic sources, envelopes, and control signals
- M4 is delivered in sub-milestones. M4.1 contains basic sources, envelopes,
  and control signals only; musical time, tuning, sequencers, samplers,
  filters/dynamics, analysis data types, and MIDI remain in M4.2–M4.6.
- Control is a distinct graph value type from Audio. M4.1 supports scalar
  finite `f64` controls in constant, point-curve, and sampled forms. Graph port
  contracts specify meaning and units; Audio/Control connections are rejected
  instead of implicitly converted.
- Applying a Control to Audio is an explicit `ControlGain` processing node;
  it samples at the positioned audio frame, preserves the audio shape and
  position, and quantizes each product once to Q4.28. Additive, FM, and PM
  graph nodes accept explicit Control inputs for amplitude envelopes.
- Frequency controls are in Hz. Amplitude controls are linear multipliers
  where `1.0` is the +1.0 Q4.28 / 0 dBFS reference; values are not restricted
  to [0, 1]. FM modulation is dimensionless and scales deviation in Hz; PM
  modulation is dimensionless and scales phase depth in cycles.
- Constants span every frame. A point curve holds its endpoint values beyond
  its first/last point; each point selects Step or Linear interpolation toward
  the next point. Curves require at least one point, finite values, and
  strictly increasing frame positions. Sampled controls have an explicit
  signed start frame and return zero outside their stored half-open range.
- Constants, Step-only curves, and sampled controls preserve Exact input bits.
  Linear curve interpolation uses `f64` and is Pure. Control hashes use a
  versioned domain and canonical little-endian `f64::to_bits` encoding, and
  participate in typed graph evaluation and render keys.
- Existing fixed sine and CLI forms remain compatible. Oscillator phase is
  measured in cycles at frame zero, where zero phase starts at zero and a
  quarter cycle starts at positive peak. Per-frame frequency is sampled at
  that frame; phase advances by its frequency divided by sample rate after
  producing that frame. Sine, controlled sine, additive, FM, and PM are Pure.
- FM changes instantaneous frequency and integrates it into phase. PM adds
  a control-scaled phase offset in cycles to carrier phase. Additive synthesis
  sums component values in `f64` and performs one final Q4.28 quantization,
  without normalization.
- Seeded white noise uses SplitMix64 with an explicit `u64` seed and maps each
  generated word's upper 32 bits directly to signed Q4.28 `i32` raw samples.
  The algorithm and mapping are fixed and tested across Native/WASI; noise is
  Exact. OS entropy and wall-clock state are not consulted.

## M4.2 — musical time, tuning, and sequencing
- Musical concepts live in a new portable `functone-seq` crate depending on
  core/DSP; `functone-core` continues to expose only integer sample-frame
  coordinates. One quarter note is one beat. Beat positions and durations
  are normalized signed rational values, permitting negative positions and
  non-PPQ subdivisions without quantizing the sequence model.
- Tempo is a positive rational BPM. A tempo map has a positive sample rate,
  base tempo, and strictly ordered piecewise-constant changes at arbitrary
  rational beats. The base tempo applies before the first change; each change
  applies from its beat onward. Beat zero maps exactly to frame zero. Frame
  conversion integrates crossed segments as exact rational arithmetic,
  rounds the final absolute position once to nearest-even, and converts a
  duration by subtracting independently converted start/end positions.
  Tempo ramps and MIDI PPQ conversion remain excluded (M4.6 owns MIDI).
- Tuning maps signed scale degrees using a reference frequency/degree, an
  ascending list of positive within-period ratios beginning at 1.0, and a
  finite period ratio greater than 1. Ratios are not restricted to octave
  scales or 12 divisions. Equal divisions are generated from the supplied
  period ratio. Direct frequency-in-Hz events remain available. Floating
  frequency calculation is Pure and rejects non-finite/non-positive inputs
  and results.
- A note event has an absolute beat start, positive note duration, positive
  gate duration no longer than note duration, either a scale degree or direct
  Hz pitch, and finite linear amplitude. Sequences permit arbitrary
  polyphony. Planning converts start, note end, and gate end independently
  to absolute frames. A per-note renderer receives this plan and returns
  positioned relative audio; its actual buffer extent is the render duration
  and may include pre-onset audio or release tails after gate/note end. The
  sequencer shifts voices onto the timeline and sums them through the existing
  Mix Matrix. Scheduled scale-degree pitches are Pure due to floating tuning;
  direct-Hz pitch planning is Exact. `RenderedVoice` declares the renderer's
  classification and `RenderedSequence` propagates the weakest classification
  across the voice and tuning dependencies. Empty output is Exact. The model
  has no voice stealing, realtime scheduling, or MIDI note numbering.

## M4.3 — sampler
- A sampler is an ordinary offline DSP operation over an in-memory
  `AudioBuffer`; a graph node can consume any `PositionedAudio` output,
  including audio rendered by another DSP. File access and WAV decoding stay
  outside DSP. The source's timeline start is not its local sample coordinate:
  sampler ranges index the source buffer from frame zero, while output
  placement has a separate timeline start.
- Sampler configuration specifies a half-open source range, initial local
  source position, output start and frame count, source and output sample
  rates, interpolation, and loop mode. Sample-rate conversion is explicit in
  the sampler: source frames per output frame are `playback_rate *
  source_rate / output_rate`; playback rate 1.0 preserves playback speed
  while the explicit rate ratio accounts for differing sample rates.
- Playback rate and linear amplitude are `ControlSignal`s evaluated at each
  absolute output frame. Playback rate may be positive, zero, or negative;
  the source read head starts at the configured local position, reads before
  advancing, then advances by that frame's rate. Amplitude is a linear
  multiplier with 1.0 as unity. Output retains source channel count.
- Nearest Neighbor chooses an integer source frame with nearest-even ties.
  Linear interpolation blends adjacent Q4.28 values in `f64`, multiplies by
  amplitude, then quantizes and saturates once to Q4.28 using the existing
  nearest-even rule. It does not normalize or reduce internal headroom.
  One Shot returns silence for each out-of-range interpolation tap; linear
  interpolation at a range edge therefore blends with silence. Neither mode
  is band-limited, so playback that skips source frames may alias.
- Forward Loop and Ping Pong Loop use non-empty half-open subranges contained
  within the source range. Loop mapping applies from the initial position.
  Forward mapping wraps modulo range length; Ping Pong reflects over sample
  endpoints without duplicating the turnaround endpoint (period
  `2 * (length - 1)`). A one-frame loop holds its sample; an empty loop is
  invalid. Linear interpolation at Forward Loop's end wraps its second tap to
  the loop start; Ping Pong interpolation follows the reflected coordinate.
  One Shot has no loop range. Crossfade and gate-based loop release are out.
- The sampler is Pure because fractional read-head accumulation and
  interpolation use floating point. Nearest Neighbor at equal source/output
  rates and constant playback rate 1.0 preserves each Q4.28 source bit exactly
  in output; this tested subcase does not upgrade the general node
  classification. Render Keys include all sampler configuration; audio and
  both controls are ordered graph inputs and contribute their hashes. Sampler
  nodes use the existing Pure same-process/environment cache policy.
- In `functone-seq`, target Hz divided by the sample's declared reference Hz
  supplies a note's playback-rate multiplier. Musical pitch resolution stays
  in sequencing; sampler DSP remains frame/rate based. Per-note rendering
  retains independent positioned voices and explicit mixing.

## M4.4 — EQ, filters, compressor, and limiter
- Biquad uses the RBJ Audio EQ Cookbook equations and direct-form I state
  (`y=b0*x+b1*x1+b2*x2-a1*y1-a2*y2`). Coefficients are normalized by `a0`;
  Low Pass, High Pass, constant-peak Band Pass, Notch, Peaking EQ, Low Shelf,
  High Shelf, and All Pass are supported. Frequency is Hz, Q dimensionless
  (unused by shelves), gain and levels are dB relative to normalized Q4.28
  amplitude 1.0 (dBFS), and shelf slope S is in `(0,1]`. Frequency is strictly
  between zero and Nyquist; Q must be positive for Q-based modes.
- Biquad controls are sampled at each absolute input frame. Coefficients are
  recomputed only when relevant sampled parameter bits change. Per-channel
  input/output delay state begins at zero for each render and persists across
  coefficient changes; updates do not reset history. Non-finite parameters,
  coefficients, state, or output fail the render. Filters quantize/saturate
  once per output sample and preserve position and channel count. They are
  Pure because they use f64.
- Compressor uses linked peak detection: the maximum absolute normalized
  amplitude over detector channels, converted by `20*log10(peak)`; zero maps
  to negative infinity and requests unity gain. Lookahead L examines absolute
  frames `[t,t+L]`, inclusive, with silence outside the detector range. It
  affects gain timing, never output position or length. External sidechain
  channels need not match main channels; channels are reduced to one linked
  detector value and aligned by absolute frame position.
- Hard knee follows the threshold/ratio static law. Soft knee uses quadratic
  dB interpolation over a specified knee width. Attack/release are frame
  counts and use a one-pole gain smoother with `alpha=exp(-1/N)` for nonzero N;
  attack applies when gain decreases and release when gain increases. Initial
  gain is unity. Threshold and makeup gain are Control inputs sampled at the
  main frame. One linked gain is applied to all main channels, preserving
  stereo image.
- Sample Peak Limiter uses the same linked peak and inclusive forward
  lookahead. Gain reduction is immediate; recovery toward unity uses the
  release one-pole. No real-time delay is added and main placement is
  unchanged. After Q4.28 quantization, a boundary guard limits raw samples to
  the greatest representable integer not exceeding the ceiling. This is not
  True Peak limiting and gives no inter-sample guarantee.
- Biquad, compressor, and limiter are Pure. State is local to each render, not
  carried between requests. Processing parameters and ordered input/control
  hashes enter existing Render Keys; Pure cache reuse follows the same-process
  runtime-identity policy. Gate/Expander, Linear Phase EQ, oversampling,
  multiband processing, and True Peak limiting remain out of scope.
  Normative coefficient and level equations are in `DSP_M4_4.md`.

## M4.5 — analysis modules and additional data types

- Analysis is a tagged immutable render value with a dedicated typed port.
  Known output kinds are Peaks, Levels, Waveform, Spectrum, Spectrogram,
  NoiseFloor, DynamicRange, Loudness, and PeakNormalization. Subtype mismatch
  is rejected at connection time. Values are shared by `Arc`, hashable as
  render inputs, cacheable using existing keys, and may be explicitly mapped
  to Control. No generic tensor or text-log result is introduced.
- Graph operations return a vector of port values; legacy single-output
  operations replicate their one result where requested. Peak normalization
  is a concrete two-output operation (Audio plus an exact rational-gain
  record), proving mixed typed outputs. The whole node output bundle is cached
  and computed once.
- Exact peak and waveform summaries use widened integer/raw-Q4.28 values.
  Floating point RMS/DC/dBFS results are separate Pure analysis results. Empty
  intersections contain unavailable values; nonempty silence is represented
  with zero levels or tagged negative infinity. A first-in-time tie rule is
  used for peak frames. Full-scale excess, Q4.28 endpoint occurrence, and
  prior arithmetic clipping are distinct concepts.
- Spectrum/STFT use RustFFT f64, arbitrary sizes from 2 through 65,536,
  Rectangular or periodic Hann windows, one-sided linear amplitudes with
  coherent-gain correction, and exact odd/even Nyquist scaling. STFT starts
  windows at the requested absolute range start, advances by positive hop,
  zero-pads final windows, and never reads outside the requested range.
  Checked caps are 65,536 windows, 64 channels, and 4,194,304 output f64
  values. Allocations beyond limits fail explicitly.
- Noise floor and dynamic range are per-channel block amplitude-distribution
  estimates: nearest-rank 10th/95th percentiles of absolute linear samples in
  one-second blocks. They are descriptive heuristics, not calibrated noise
  measurements, not a scalar whole-program loudness range, and can mislead on
  short or nonstationary material.
- Loudness requires explicit Mono or Stereo layout; no channel-layout guessing
  or surround weighting is implied. K-weighted energy follows ITU-R BS.1770-5
  with `-0.691 + 10 log10(weighted energy)`; Momentary is 400 ms, Short-term
  3 s, each updated at 10 Hz. Integrated uses 400 ms blocks / 75% overlap,
  −70 LUFS absolute and −10 LU relative gating. Loudness Range uses 3 s
  windows at 10 Hz, −70 LUFS absolute and −20 LU relative gates, and the
  10th-to-95th percentile spread, with a separate stability flag that remains
  false for scopes shorter than 60 seconds. True Peak remains an explicit NotMeasured
  field. This is an implementation of the summarized algorithm, not a claim
  of full EBU R128 compliance.
- Peak normalization is explicit, global across channels, and Exact: each
  sample is scaled by an integer rational to a positive Q4.28 target with
  nearest-even rounding and saturation. Empty and silent audio are unchanged.
  It preserves placement/shape and is never implicit.
- FFT/STFT and floating point statistics/loudness/noise analyses are Pure.
  RustFFT 6.4 is pinned through Cargo.lock (crate version 6.4.1, dual MIT or
  Apache-2.0); it is the only added direct dependency and supplies the FFT
  implementation. Its dependency tree is limited to FFT/numeric support
  crates. No architecture-specific SIMD feature is activated;
  existing Pure cache identity remains process-local and no cross-process
  portability is asserted. Integer analysis and normalization are Exact.
- Loudness equations summarize ITU-R BS.1770-5 and EBU Tech 3341 v4 / Tech
  3342 v4 (Nov 2023); document links and implementation caveats are in
  `DSP_M4_5.md`.
