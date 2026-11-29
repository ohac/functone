# Open questions (do not resolve silently)

Before/within M1 implementation:
- For a future WAV import CLI, behavior when an externally requested sample rate differs from the WAV rate. Core decode retains the file rate and does not resample.
- Browser-based WASM execution and browser compatibility testing.

Resolved by the approved M1 specification: Q4.28 scale, PCM endpoints,
ties-to-even rounding, saturation, planar buffer invariants, frame coordinate
types and half-open ranges, PCM16/24 conversion, and sine input validation.

Before graph/project milestones:
- Module input/output types, parameters, port IDs, frame ranges and tail handling; noncausal dependencies; DAG restrictions.
- Project serialization (JSON/TOML/etc.), versioning and canonical hashing.
- Cache environment fingerprint, exact compatibility contract, tolerance metrics and freeze lifecycle.
- Sequencer format, arbitrary tuning and MIDI interchange.
- External process/WASM plugin protocols and security boundaries.
- License copyright holder and year; trademark review; final tagline. GitHub
  and crates.io name availability for functone have been checked.

M0 may propose toolchain/CI/dependency choices, documenting rationale. Do not block infrastructure on later DSP questions. If an M0 choice affects public API or later numeric semantics, defer it.
