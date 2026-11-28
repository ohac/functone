# Open questions (do not resolve silently)

Before/within M1 implementation:
- CLI syntax and amplitude argument representation (decimal amplitude versus raw Q4.28 integer).
- For future WAV import CLI behavior, what action to take when an externally requested sample rate differs from the WAV rate. Core decode retains the file rate and does not resample.
- WASM runtime test harness and the execution environment available in CI.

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
