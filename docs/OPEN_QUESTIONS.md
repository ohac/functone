# Open questions (do not resolve silently)

Before/within M1 implementation:
- For a future WAV import CLI, behavior when an externally requested sample rate differs from the WAV rate. Core decode retains the file rate and does not resample.
- Browser-based WASM execution and browser compatibility testing.

Resolved by the approved M1 specification: Q4.28 scale, PCM endpoints,
ties-to-even rounding, saturation, planar buffer invariants, frame coordinate
types and half-open ranges, PCM16/24 conversion, and sine input validation.

Before project milestones:
- Project serialization (JSON/TOML/etc.).
- Cross-process Pure compatibility fingerprints and persistent cache policy.
- A project-wide tolerance policy for future approximate metrics beyond the
  module-specific Pure comparison rules already documented for M3/M4.4/M4.5.
- External process/WASM plugin protocols and security boundaries.
- License copyright holder and year; trademark review; final tagline. GitHub
  and crates.io name availability for functone have been checked.

Resolved for M4.1: Control value forms and range behavior, curve validation
and interpolation, scalar control port meanings, oscillator phase units and
frequency-change behavior, FM/PM definitions, additive accumulation policy,
and seeded white-noise algorithm and sample mapping. See DECISIONS.md and
ARCHITECTURE.md.

Resolved for M4.2: rational beat positions with quarter note as one beat;
piecewise-constant rational-BPM tempo maps with base tempo before the first
change; beat-zero/frame-zero alignment; checked cumulative segment conversion
and final nearest-even frame rounding; period-ratio tunings with repeating
within-period ratios; direct-Hz pitches; note/gate duration rules; polyphonic
note plans converted one way to positioned rendered voices and Mix Matrix
summation. See DECISIONS.md and ARCHITECTURE.md.

Resolved for M4.3: sampler source/output range and position semantics,
explicit sample-rate handling, per-frame playback-rate/amplitude controls,
Nearest Neighbor/Linear interpolation and quantization, One Shot/Forward/Ping
Pong loop endpoints and short-loop behavior, Pure classification, and
sequencer playback-rate derivation. See DECISIONS.md and ARCHITECTURE.md.

Resolved for M4.4: RBJ Biquad equations and parameter ranges; coefficient
updates with continuous per-channel state; linked peak detection; dBFS
threshold, hard/soft knee, frame-count attack/release smoothing; inclusive
absolute-frame sidechain lookahead; Sample Peak ceiling guard; Pure
classification and render-local state. See DECISIONS.md and ARCHITECTURE.md.

Resolved for M4.5: Analysis port and tagged data kinds; absolute-range
intersection semantics; Exact integer peak/waveform summaries versus Pure
floating statistics; FFT/STFT windows, scaling, window positions and resource
limits; signal-level noise-floor/dynamic-range heuristics; Mono/Stereo-only
loudness with explicit mapping, integrated/momentary/short-term/LRA semantics,
and True Peak reported as not measured; explicit Analysis-to-Control; mixed
multi-output graph values; and Exact explicit peak normalization. See
DECISIONS.md, ARCHITECTURE.md, DSP_M4_5.md, and MIDI_M4_6.md. MIDI conversion
to M4.2 rational sequence types is resolved; remaining M4.6 exclusions are
listed in MIDI_M4_6.md.

M0 may propose toolchain/CI/dependency choices, documenting rationale. Do not block infrastructure on later DSP questions. If an M0 choice affects public API or later numeric semantics, defer it.
