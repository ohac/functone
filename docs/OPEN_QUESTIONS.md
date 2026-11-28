# Open questions (do not resolve silently)

Before M1:
- i32 sample interpretation: normalized signed PCM/Q31 or another convention? Full-scale endpoints, conversion rules, clipping, saturation vs errors, rounding, wider accumulators and headroom. Can DSP use f64 internally with explicit quantization at node boundaries? How to handle NaN/Inf? Integer buffer format is confirmed; these policies are not.
- Frame types, negative origin, checked arithmetic, bounds and empty buffers.
- Initial WAV import/export formats and conversion, channel order, sample-rate mismatch handling.
- Buffer ownership, memory layout implementation and memory limits; planar is confirmed.

Before graph/project milestones:
- Module input/output types, parameters, port IDs, frame ranges and tail handling; noncausal dependencies; DAG restrictions.
- Project serialization (JSON/TOML/etc.), versioning and canonical hashing.
- Cache environment fingerprint, exact compatibility contract, tolerance metrics and freeze lifecycle.
- Sequencer format, arbitrary tuning and MIDI interchange.
- External process/WASM plugin protocols and security boundaries.
- License copyright holder and year; trademark review; final tagline. GitHub
  and crates.io name availability for functone have been checked.

M0 may propose toolchain/CI/dependency choices, documenting rationale. Do not block infrastructure on later DSP questions. If an M0 choice affects public API or later numeric semantics, defer it.
