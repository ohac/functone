# Reproducibility

- Exact: bit-identical PCM under a specified compatibility contract.
- Pure: deterministic given declared inputs and implementation/environment; numerical differences across environments may be tolerated under an explicit verification policy.
- Impure: may depend on hidden external state or nondeterminism. VST3 harnesses belong here by policy.

M1 sine generation uses floating-point trigonometry and is classified Pure:
it is deterministic for declared inputs, while cross-environment bit identity
is not promised. Integer Q4.28 operations follow the specified rounding and
saturation rules, but are not labeled Exact absent compatibility testing.

M2 defines `Exact < Pure < Impure` by decreasing reproducibility (the join is
the least reproducible classification). Every graph node has an intrinsic
classification; effective classification is the least reproducible value
among the node and all dependencies of the requested output. Fixed PCM
`Source`, Gain, Reverse, and Mix Matrix are Exact. Sine generation is Pure. A
Source with a non-fixed or externally generated origin carries an explicit
classification, including Impure. Nodes outside a requested output's
dependency subgraph do not affect its classification. Hashes, cache, diff,
and Freeze remain deferred to M3.

These are module/output classifications, not proof of correctness. Integer storage does not guarantee Exact: overflow, rounding, operation order, conversion and floating intermediates matter. Existing immutable PCM can serve as Exact input under a specified lossless decoding contract. A frozen Impure result is a fixed asset, not a retroactive proof that the generator is Exact.

Proposed propagation: downstream result inherits weakest relevant upstream or local classification (Exact > Pure > Impure); freezing creates a new immutable input boundary.

Future verification: file hashes, canonical PCM hashes including shape/rate, peak and RMS error, null-test audio. Compare aligned buffers and reject incompatible dimensions/rates unless an explicit conversion is requested. Approximate equality is not a cache identity. Widen subtraction and accumulation to avoid overflow. Normalization and tolerance policy remain open.

Future cache keys include declared inputs, module implementation/config, seed where relevant, sample rate, format and compatible execution environment. Impure result reuse requires an explicit policy; no hidden cache hits presented as reproducibility proof.
