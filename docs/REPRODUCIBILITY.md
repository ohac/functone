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

M3 uses SHA-256 with versioned domain separation for Content Hash, Positioned
Hash, and Render Key. Content hashes include sample rate and shape with
canonical planar little-endian Q4.28 bytes. Pure memory-cache reuse is limited
to the current process and includes a runtime compatibility identifier.
Impure processing is never skipped; its already-produced PCM can still feed
an Exact downstream operation by content hash. Freeze creates an Exact
in-memory PCM source while retaining the original graph unchanged.

Proposed propagation: downstream result inherits weakest relevant upstream or local classification (Exact > Pure > Impure); freezing creates a new immutable input boundary.

Future verification: file hashes, canonical PCM hashes including shape/rate, peak and RMS error, null-test audio. Compare aligned buffers and reject incompatible dimensions/rates unless an explicit conversion is requested. Approximate equality is not a cache identity. Widen subtraction and accumulation to avoid overflow. Normalization and tolerance policy remain open.

Future cache keys include declared inputs, module implementation/config, seed where relevant, sample rate, format and compatible execution environment. Impure result reuse requires an explicit policy; no hidden cache hits presented as reproducibility proof.

M4.1 classifies sine, controlled sine, additive, FM, and PM as Pure because
they use floating-point trigonometry and/or interpolation. Constant controls,
Step-only curves, sampled controls, and fixed PCM sources are Exact data
representations. Linear envelope segments are Pure because their `f64`
interpolation is not promised bit-identical across execution environments.
Seeded white noise is Exact: SplitMix64 and conversion of its upper 32 bits to
signed Q4.28 samples are fixed integer operations. Control hashes use
canonical variant tags, lengths, signed frame positions, and little-endian
`f64` bit patterns; the hash affects Render Keys while reproducibility remains
independently propagated.

M4.2 rational beat/BPM arithmetic and absolute tempo-map frame conversion use
checked integer operations and nearest-even final frame rounding. Their
mapping is Exact when it succeeds. Tuning frequency calculation uses
floating-point ratios/powers and is Pure. A sequenced render inherits its
voice renderer's audio classification; integer frame bookkeeping does not
upgrade a Pure sound source to Exact.

M4.3 sampling is Pure because its read-head position and linear interpolation
use floating point. The output key includes the source audio hash, source and
output sample rates, local range/start position, output placement/length,
interpolation and loop configuration; ordered playback-rate and amplitude
Control hashes are graph inputs. Pure cache reuse follows the existing
same-process runtime-identity policy. At equal rates with constant 1.0 speed,
Nearest Neighbor reads integer source positions and preserves PCM bits exactly;
this verified special case does not change the sampler's general Pure class.
The sampler is not band-limited, so faster playback may alias.

M4.4 Biquad filters, compressor, and Sample Peak Limiter use f64 equations
and state and are classified Pure. Each independent render starts from the
documented zero/unit state; cache hits cannot inherit state from a prior
request. Render Keys include coefficient-affecting Controls, timing/topology
parameters, ordered main/sidechain audio hashes, and sample rate. Numerical
response tests use documented tolerances; tolerances never merge cache
identities. Native/WASI bit identity is not promised for these operations.

M4.5 integer peak summaries, waveform min/max reduction, exact Q4.28 peak
normalization, and canonical analysis-result hashing use fixed integer/byte
rules and are Exact. Floating level statistics, RustFFT spectrum/STFT,
noise-floor/dynamic-range estimates, and BS.1770-style loudness use f64 and
are Pure. RustFFT does not have architecture-specific SIMD explicitly enabled
by functone. Pure results are cached only within the process using the
existing runtime-identity field; identical values are not promised across
processes, CPU architectures, or WASM engines. Floating tolerance tests never
define cache-key equality. Tagged silence/negative-infinity and unavailable
measurements are representation states, not finite Control values. Peak
normalization operates on raw integer ratios and nearest-even rounding, so it
remains Exact rather than inheriting a floating implementation.
