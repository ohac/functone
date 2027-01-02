# CY7c.5a Stateful Audio Probe

This standalone `wasm32-unknown-unknown` Guest is a deterministic one-sample
feedback delay used to validate ABI v2 Audio Input delivery. It uses the
portable API records and SDK `FeedbackDelay` fixed-point reference rule.
Input and output are mono planar Q4.28 i32. A Reset Event clears DSP state at
its sample offset; Reset Export also resets the frame clock.

Build the reproducible local Bundle with `./plugins/cy7c5a-audio-probe/build.sh`.
The generated module has no WASI or Host imports. The checked-in bundle is a
small test fixture and can be validated with `functone project plugin verify`
or `validate_bundle_v3` through the Production Host API.

For an output `x[n]`, the Guest computes
`sat_i32(input[n] + trunc_zero(previous_output / 2))`, then stores that output
as the next state. The input path is exact Q4.28 integer arithmetic. No
floating point conversion, resampling, or external resource is used.
