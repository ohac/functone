# Primitive Operation Catalog — M5.1

This document defines the original Project-facing catalog for twenty
primitive operations, plus the Early CLI `harmonic_stack` integration below. It records the Project contract and its
correspondence to the current `functone-dsp` runtime. It is a design document,
not an implemented Rust catalog, JSON Schema, or serializer. Project Operation
IDs and named ports are stable format identifiers; Rust variants, numeric
runtime ports, Render Key module IDs/versions, and Project-to-Runtime lowering
are separate layers.

AI1a added a bounded, typed descriptor table in the Early CLI crate for the
then-supported 19 Operations. MP7 milestones have since expanded the Early CLI
reader and its descriptor table. The table powers `operations list`
and the new nested descriptor in `operations info --json`; it is not the
unified Project/Runtime Catalog proposed below. Reader, Preflight and lowering
remain the authority for actual acceptance. Tests run every descriptor example
through Early CLI Preflight to detect example drift. The descriptor is useful
discovery metadata, not a complete validation schema.

The future Rust catalog is the intended source of truth. JSON catalogs, JSON
Schema, editor metadata, validation and documentation should be generated from
it or checked against it, rather than maintained as independent specifications.
Runtime-specific checks and lowering may remain typed Rust code. Concrete
catalog types, registration, CLI/API and schema generation are deferred to H
and M5.2. The Project Schema design uses Draft 2020-12 and is planned as the
self-contained generated `schemas/project-v1.schema.json`; its policy and
validation boundary are specified in PROJECT_FORMAT.md. Neither a Schema nor
its generator is implemented. This document does not change DSP algorithms,
reproducibility, Render Keys, caching, or runtime port ordering.

## Shared rules

- The Project Model owns the shared `ParameterType` and `BuiltinType`
  vocabulary. The Rust Operation Catalog is intended to reuse those types;
  the Model does not depend on the Catalog, and the Catalog does not define a
  duplicate Parameter Type system. H.3c.1 implements the Model type vocabulary
  and exact built-in names; Catalog definitions and validation remain later
  work.
- H.3c.2a adds Project-owned value types for `time_range`, `sampler_range`,
  `sampler_loop`, `sine_partial`, and `compressor_knee`. These are data
  containers that reuse the Project `Rational`, `FiniteF64`, and typed IDs;
  they do not import or alter Runtime DSP types and do not enforce Catalog
  constraints. Fixed operation defaults remain Catalog/Reader responsibilities.
- H.3c.2b adds Project-owned Control Definition variants, coordinate-typed
  Curves, finite Control points and Step/Linear tags. The types retain data and
  do not implement `control_source` lowering, Runtime signal evaluation, or
  Catalog validation.
- H.3c.2c adds Project-owned `BuiltinValue` and `TypedLiteral` values.
  `TypedLiteral::matches_type` checks structural Parameter Type compatibility
  only; ranges, operation constraints, reference resolution and runtime
  representability remain separate. The Catalog reuses the Model types.
- H.3c.2d adds `LiteralValue::{Typed, Raw}` as a Model storage union. Raw is
  permitted only at specified unresolved literal locations; it does not
  permit unknown Operations, Binding kinds, Parameter Types, or known-type
  mismatches to bypass structural errors. Resolution is non-destructive.
  Reader and saveability rules remain H.5/H.6 work; the Catalog does not
  interpret Raw JSON objects as nested operations or bindings.
- H.3c.3 implements Project-owned `PortType` and `AnalysisKind`, independent
  from Runtime signal enums. The catalog's operation-specific Analysis
  choices and condition-dependent Port definitions remain Catalog data;
  `AnalysisKind::ALL` is not a universal choice list for every operation.
  Connected Ports require exact type equality, including the Analysis subtype.
- H.3c.4a adds `NodeOutputRef` for the `node`/`port` ID pair of a
  `node_output` Signal Binding. Resolution uses the containing Graph context
  supplied by the use site; no Graph ID is duplicated in the reference.
  Binding variants and resolution remain outside the Catalog's Model dependency.
- H.3c.4b adds the shared `StaticBinding` vocabulary (`literal`, `parameter`,
  `note_field`) and the closed, typed `NoteField` names. Catalog and use-site
  context still determine which forms are allowed. A Note Field may be used
  directly only in Sequence Renderer Voice arguments; `frequency_hz` and
  `amplitude` are also allowed inside a Constant Signal Binding for a Voice
  input because that binding expects `f64`. The Model does not resolve
  Parameter references or compute Note attributes.
- H.3c.4c adds the Model `SignalBinding` forms `node_output`, `graph_input`,
  `constant`, and `note_gate`. Constant and Note Gate supply Control signals;
  expected Port types and context admissibility remain resolved from Catalog
  and use-site data, not stored in the binding value.
- H.3c.5a implements Graph Parameter inclusive numeric `min`/`max` support
  and exact same-variant Model numeric comparison. Operation-specific ranges,
  defaults and shape constraints remain Catalog responsibilities; the Model
  does not make Operation Parameter Definitions share Graph constraints.
- H.3c.5b implements the Graph-owned `ParameterDefinition` Model value. It
  does not define an Operation Parameter structure: Catalog defaults,
  constraints, literal-only selectors, conditional parameters, and
  cross-parameter rules remain Catalog-owned and are designed in H.4.
- The initial Project catalog contains exactly the twenty operations in the
  summary table. `sequence_renderer` is a separate Node kind; `asset_sampler`
  is included as a Project operation that lowers through existing runtime
  source/sampler functionality rather than a new DSP algorithm.
- Project sample rate comes from `settings.sample_rate` and is injected into
  runtime operations that need it. It is not repeated as a node parameter.
- Project `f64` values remain human-readable finite numbers. A value mapped to
  runtime `Sample` is converted explicitly with existing Q4.28 ties-to-even
  quantization. Since `Sample::from_f64` saturates, Project validation must
  reject a quantized result outside the representable i32 range instead of
  silently inheriting that saturation. Runtime arithmetic saturation remains
  unchanged.
- A fixed catalog default is materialized in canonical Project output as an
  explicit literal or Constant Signal Binding. A dependent default remains
  omitted and is resolved during Runtime construction. Invalid explicit values
  never fall back to defaults.
- Parameter types match exactly under the existing Static Binding rules.
  Project-to-Runtime conversion below is an explicit lowering step, not an
  implicit Parameter conversion.
- Input/output tables give Project IDs and zero-based Runtime `PortId`
  mappings. JSON map ordering does not determine port numbering. Ordered
  variadic input arrays retain their order. Analysis subtype is part of a
  runtime port's type.
- The reproducibility class shown is intrinsic. Effective reproducibility
  still depends on input signals and existing DSP rules.
- Constraints stated here reflect runtime validation where it exists.
  Structural checks, sample-rate/range checks, parameter combinations, signal
  content, arithmetic failures and resource limits are separate validation
  stages; JSON Schema alone cannot implement all of them.
- Catalog-required Parameters/Ports, operation value ranges, semantic shape
  constraints (including cardinality/arity after the required JSON value shape
  is satisfied), Matrix dimensions and condition-dependent interface
  mismatches are semantic validation. If their Project representation is
  structurally known, retain and save them; reject only the dependent Runtime
  lowering/render. A known Primitive Input encoded with the wrong required
  JSON shape (single Binding object versus Binding array) is structural, as
  are unknown Parameter or Port names and malformed/forbidden Binding forms.
  See the validation and savability contract in PROJECT_FORMAT.md.

## Initial operations

| Project Operation ID | Category | Runtime correspondence | Intrinsic reproducibility |
| --- | --- | --- | --- |
| `audio_source` | Source | Project Asset resolution → `AudioOp::Source` / `SourceWithReproducibility` | Resolved-source/decode provenance |
| `control_source` | Source | `AudioOp::ControlSource` | Control Definition-dependent: Exact or Pure |
| `noise` | Source | `AudioOp::Noise` / seeded `white_noise` | Exact |
| `sine` | Synthesis | `AudioOp::Sine` / `SineSpec` | Pure |
| `oscillator` | Synthesis | `AudioOp::Oscillator` / `OscillatorSpec` | Pure |
| `harmonic_stack` | Synthesis | `AudioOp::HarmonicStack` / `HarmonicStackSpec` | Pure |
| `controlled_sine` | Synthesis | `AudioOp::ControlledSine` / `ControlledSineSpec` | Pure |
| `additive` | Synthesis | `AudioOp::Additive` / `AdditiveSpec` | Pure |
| `fm` | Synthesis | `AudioOp::Fm` / `FmSpec` | Pure |
| `pm` | Synthesis | `AudioOp::Pm` / `PmSpec` | Pure |
| `sampler` | Synthesis | `AudioOp::Sampler` / `SamplerSpec` | Pure |
| `asset_sampler` | Synthesis | Project lowering → resolved source + `AudioOp::Sampler` | Sampler Pure; source provenance propagates |
| `gain` | Processing | `AudioOp::Gain(Sample)` | Exact |
| `control_gain` | Processing | `AudioOp::ControlGain` | Pure |
| `reverse` | Processing | `AudioOp::Reverse` | Exact |
| `mix_matrix` | Processing | `AudioOp::Mix { matrix }` | Exact |
| `biquad` | Processing | `AudioOp::Biquad(BiquadSpec)` | Pure |
| `compressor` | Processing | `AudioOp::Compressor(CompressorSpec)` | Pure |
| `limiter` | Processing | `AudioOp::Limiter(LimiterSpec)` | Pure |
| `delay` | Processing | `AudioOp::Delay(DelaySpec)` | Pure |
| `modulated_delay` | Processing | `AudioOp::ModulatedDelay(ModulatedDelaySpec)` | Pure |
| `stereo_chorus` | Processing | `AudioOp::StereoChorus(StereoChorusSpec)` | Pure |
| `tremolo` | Processing | `AudioOp::Tremolo(TremoloSpec)` | Pure |
| `wah` | Processing | `AudioOp::Wah(WahSpec)` | Pure |
| `auto_wah` | Processing | `AudioOp::AutoWah(AutoWahSpec)` | Pure |
| `lfo_wah` | Processing | `AudioOp::LfoWah(LfoWahSpec)` | Pure |
| `waveshaper` | Processing | `AudioOp::Waveshaper(WaveshaperSpec)` | Pure |
| `distortion` | Processing | `AudioOp::Distortion(DistortionSpec)` | Pure |
| `auto_pan` | Processing | `AudioOp::AutoPan(AutoPanSpec)` | Pure |

The effect preset catalog includes fixed modulation starting settings
`modulated_delay_chorus`, `modulated_delay_vibrato`,
`modulated_delay_flanger`, `stereo_chorus_subtle`, `stereo_chorus_deep`,
`tremolo_classic`, and `auto_pan_slow`. Query their fixed parameter values and
channel contract with `functone presets info effect:<id> --json`; use the
corresponding explicit operation when a parameter must be edited. See the
[modulation recipe examples](../examples/authoring/instrument_effect_recipes/modulation/)
for downstream effect chains.
| `reverb` | Processing | `AudioOp::Reverb(ReverbSpec)` | Pure |
| `fdn_reverb` | Processing | `AudioOp::FdnReverb(FdnReverbSpec)` | Pure |
| `stereo_fdn_reverb` | Processing | `AudioOp::StereoFdnReverb(StereoFdnReverbSpec)` | Pure |
| `audio_pad` | Processing | `AudioOp::AudioPad { tail_frames }` | Exact |
| `analyze` | Analysis | `AudioOp::Analyze(AnalysisNodeSpec)` | Peaks/Waveform Exact; other kinds Pure |
| `analysis_to_control` | Analysis | `AudioOp::AnalysisToControl` | Pure |
| `peak_normalize` | Analysis | `AudioOp::PeakNormalize { target_peak }` | Exact |

Categories are descriptive only. Rust type names are correspondence notes, not
Project IDs. Render Key modules use separate identities (for example
`dsp.sine`, `analysis.node.v1`, `dsp.noise.white.splitmix64.v1`) and are not
serialized in Project JSON.

## Operation contracts

“Fixed default” means canonical saving emits the value; “derived” means
omission is preserved and resolution uses the input or another setting. `—`
means no such port. All operation outputs map to Runtime output 0 except
`peak_normalize`.

### Sources and synthesis

#### `audio_source`

See [Asset Definition and audio source](PROJECT_FORMAT.md#asset_ref-and-audio_source).

| Parameter | Project type | Default | Lowering |
| --- | --- | --- | --- |
| `asset` | `asset_ref` | required | Resolve and verify/decode Audio Asset outside DSP |
| `placement` | `time_position` | frame 0, fixed | Place first sample; no time stretch |

No inputs. `audio` is Audio, Runtime output 0. Lower resolved positioned
Project-rate audio to the in-memory source operation. A sample-rate mismatch
is an error; there is no implicit resampling. Source/decode provenance is
retained.

The narrower MP2d Early CLI path adds a `sample_renderer` Graph source Node
that selects a Sequence containing `samples` events. It resolves Project-
relative PCM16/PCM24 WAV Assets and passes decoded buffers through the
existing one-shot `SamplerSpec` and Mix behavior at one-to-one rate. See
[MP2d one-shot Sequence placements](PROJECT_FORMAT.md#mp2d-early-cli-one-shot-sequence-placements).
This does not expose general `audio_source` or `asset_sampler` in the Early
CLI and does not change their catalog contracts.

#### `control_source`

| Parameter | Project type | Default | Lowering |
| --- | --- | --- | --- |
| `definition` | `builtin/control_definition` | required | Build existing `ControlSignal` |

No inputs. `control` is Control, Runtime output 0. Constant and Samples are
Exact. Curve classification follows its interpolation points (Step-only
Exact, Linear Pure, subject to existing final-point semantics). Time
conversion and frame-collision errors follow the Control Definition rules.
Inline Constant Signal Binding remains a distinct Project form.

#### `noise`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `seed` | `u64` decimal string | required | `u64` |
| `frames` | `frame_count` | required | `FrameCount` |

No inputs. `audio` is Audio, Runtime output 0. Emits mono audio at frame 0;
sample rate is not used by current white-noise generation. The generator is
explicitly seeded SplitMix64 and Exact. No seed is generated from note, node
or instance identity.

#### `sine`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `frequency_hz` | `f64` | required | `f64`; finite, `0 <= f < sample_rate / 2` |
| `amplitude` | `f64` | `1.0`, fixed | `Sample` via checked Q4.28 quantization |
| `frames` | `frame_count` | required | `FrameCount` |
| `phase_cycles` | `f64` | `0.0`, fixed | `f64`; finite |

No inputs. `audio` is Audio, Runtime output 0, mono at frame 0. `SineSpec`
stores amplitude as `Sample`; frequency and phase remain `f64`; sample rate is
injected. Intrinsic class is Pure.

#### `oscillator` (MP2c Early CLI subset)

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `waveform` | enum | required | `triangle`, `square`, `sawtooth`, or `pulse`; literal only |
| `frequency_hz` | `f64` | required | finite, positive, below Nyquist, and representable by the Q32.32-Hz phase step |
| `amplitude` | `f64` | `1.0` | checked Q4.28 `Sample`; signed range follows `Sample` |
| `frames` | `frame_count` | required | Early CLI output-frame/resource limit |
| `phase_cycles` | `f64` | `0.0` | finite initial phase in cycles; reduced modulo one cycle |
| `duty_cycle` | `f64` | `0.5` for `pulse` | pulse only; finite `(0,1)` value whose Q0.32 threshold is strictly inside `(0,1)` |

No inputs. Output `audio` is mono at frame zero and uses the Project sample
rate. Waveform phase zero starts Triangle at `-amplitude`, Square/Pulse at
`+amplitude`, and Sawtooth at `-amplitude`. Triangle reaches its positive peak
at half a cycle; Square and 50% Pulse are identical. Pulse is positive while
phase is below the duty threshold and negative for the rest of the cycle.
Waveforms are bipolar and use the existing saturating Q4.28 sample multiply.
An integer `u64` phase accumulator advances once per frame. Frequency is first
rounded to Q32.32 Hz with ties-to-even, then converted to a phase increment
with integer ties-to-even division by sample rate. Initial phase and Pulse
duty are quantized to Q0.64 and Q0.32 respectively. `oscillator` is Pure
because frequency/phase conversion starts from `f64`; the phase loop itself
uses deterministic integer arithmetic. These are band-unlimited discontinuous
waves: no band-limiting or anti-alias correction is applied, so upper
harmonics can alias below Nyquist. The existing `sine` operation is unchanged.

Early CLI lowering permits NoteField/Graph Parameter bindings only for
`frequency_hz`, `amplitude`, and `frames`; `waveform`, `phase_cycles`, and
`duty_cycle` must be literals. The per-Note Voice form uses the normal
`frequency_hz`, `amplitude`, and `frames` bindings and may therefore follow
different pitches and amplitudes in one Sequence. The existing seeded `noise`
Source is also accepted by the bounded Early CLI with required decimal-string
`seed` and `frames`; it reuses the Runtime SplitMix64 generator and remains
Exact. All lengths remain subject to the selected Resource Profile and fixed
Early CLI safety limits.

#### `harmonic_stack` (Early CLI subset)

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `frequency_hz` | `f64` | required | finite fundamental in `(0, sample_rate / 2)` |
| `partials` | `u32` | required | literal only; Early CLI range `1..=64` |
| `rolloff` | `f64` | required | finite and nonnegative; partial amplitude is `amplitude / n^rolloff` |
| `decay_rate_per_second` | `f64` | required | finite and nonnegative; partial `n` decays at `rate * n` |
| `amplitude` | `f64` | required | checked Q4.28 `Sample` |
| `phase_cycles` | `f64` | required | finite initial phase in cycles |
| `frames` | `frame_count` | required | Early CLI limit 8,000,000 frames |

No inputs. Output `audio` is mono at frame zero; Project sample rate is
injected. Runtime omits partials at or above Nyquist and classifies the
operation as Pure. Early CLI lowering permits NoteField/Graph Parameter
bindings only for `frequency_hz`, `amplitude`, and `frames`; all other
parameters, especially `partials`, must be literals. Aggregate work is
limited to 32,000,000 partial-frames per Project render. These are CLI bounds,
not Project Format constraints. HarmonicStack uses ordinary AudioGraph and
Voice Graph lowering; it adds no Sequence Renderer-specific DSP path.

#### `controlled_sine`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `frames` | `frame_count` | required | `FrameCount` |
| `phase_cycles` | `f64` | `0.0`, fixed | `f64`; finite |

| Runtime input | Project port | Type | Default |
| ---: | --- | --- | --- |
| 0 | `frequency_hz` | Control (Hz) | required |
| 1 | `amplitude` | Control (linear multiplier) | Constant 1.0, fixed |

`audio` is Audio, Runtime output 0. `ControlledSineSpec` has no static
frequency or amplitude; sample rate is injected. Frequency values are checked
at evaluation. Intrinsic class is Pure. A Constant Control does not rewrite
this operation to `sine`.

#### `additive`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `partials` | `array<builtin/sine_partial>` | required | ordered `Vec<SinePartial>` |
| `frames` | `frame_count` | required | `FrameCount` |

`sine_partial` canonical fields are `frequency_hz`, `amplitude`,
`phase_cycles`; authored values are finite `f64`, with phase fixed default
`0.0`. Runtime `SinePartial` stores frequency and phase as `f64`, amplitude
as `Sample`; amplitude is checked and quantized. Frequency must satisfy the
existing `0 <= f < Nyquist` validation. The array order is summation order.
Partials need not be integer harmonics. Sample rate is injected.

| Runtime input | Project port | Type | Default |
| ---: | --- | --- | --- |
| 0 | `amplitude` | Control (linear multiplier) | Constant 1.0, fixed |

`audio` is Audio, Runtime output 0, mono. No special nonempty-partials rule is
imposed beyond existing implementation constraints. Intrinsic class is Pure.
Only the entire structured value is bound; its fields do not contain Bindings.

#### `fm`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `carrier_hz` | `f64` | required | finite `f64` |
| `deviation_hz` | `f64` | required | finite `f64`, Hz per unit modulator |
| `amplitude` | `f64` | `1.0`, fixed | `Sample` via checked Q4.28 quantization |
| `frames` | `frame_count` | required | `FrameCount` |
| `phase_cycles` | `f64` | `0.0`, fixed | finite `f64` |

| Runtime input | Project port | Type | Default |
| ---: | --- | --- | --- |
| 0 | `modulator` | Control (dimensionless) | Constant 0.0, fixed |
| 1 | `amplitude` | Control (linear multiplier) | Constant 1.0, fixed |

`audio` is Audio, Runtime output 0; sample rate is injected. Runtime checks
`carrier_hz + deviation_hz * modulator` per frame against the oscillator's
frequency constraints. Static and Control `amplitude` are separate
namespaces. Intrinsic class is Pure.

#### `pm`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `carrier_hz` | `f64` | required | finite `f64`, in runtime frequency range |
| `depth_cycles` | `f64` | required | finite `f64`, phase offset per modulator unit |
| `amplitude` | `f64` | `1.0`, fixed | `Sample` via checked Q4.28 quantization |
| `frames` | `frame_count` | required | `FrameCount` |
| `phase_cycles` | `f64` | `0.0`, fixed | finite `f64` |

| Runtime input | Project port | Type | Default |
| ---: | --- | --- | --- |
| 0 | `modulator` | Control (dimensionless) | Constant 0.0, fixed |
| 1 | `amplitude` | Control (linear multiplier) | Constant 1.0, fixed |

`audio` is Audio, Runtime output 0; sample rate is injected. FM and PM remain
separate operations. Intrinsic class is Pure.

#### `sampler` and `asset_sampler`

Both use the common settings below. Types, dependent defaults, range and loop
rules are specified in [PROJECT_FORMAT.md](PROJECT_FORMAT.md#sampler-and-asset_sampler).

| Parameter | Project type | Default | Runtime correspondence |
| --- | --- | --- | --- |
| `source_range` | `builtin/sampler_range` | derived: whole source | `SamplerRange { start: u64, end: u64 }` |
| `initial_position` | `f64` | derived: range start | local fractional source-frame coordinate |
| `output_start` | `frame_position` | frame 0, fixed | `FramePosition` |
| `output_frames` | `frame_count` | required | `FrameCount` |
| `interpolation` | enum `{nearest_neighbor, linear}` | `linear`, fixed | `SamplerInterpolation` |
| `loop_mode` | `builtin/sampler_loop` | `one_shot`, fixed | `SamplerLoop` |

Normal `sampler` has Audio input `audio` at Runtime 0. It also has
`playback_rate` Control at Runtime 1 and `amplitude` Control at Runtime 2,
both defaulting to Constant 1.0. `asset_sampler` takes an `asset` (`asset_ref`)
instead of a public Audio input and has public Control inputs `playback_rate`
and `amplitude`; lowering supplies the internal Audio input at Runtime 0,
then maps those Controls to Runtime 1 and 2. Both expose Audio `audio` at
Runtime output 0. Normal `sampler` uses Project sample rate for source/output;
`asset_sampler` uses Asset source rate and Project output rate. Sampler class
is Pure.

**Port mapping constraint:** current DSP input order is fixed as
`[audio, playback_rate, amplitude]`. The two public `asset_sampler` Control
ports must not be mistakenly mapped to runtime indices 0 and 1.

### Processing

#### `gain`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `gain` | `f64` linear amplitude multiplier | `1.0`, fixed | `Sample` via checked Q4.28 quantization |

The current Early CLI subset also accepts optional `gain_db` in dB as authoring
sugar. It lowers by `10^(gain_db/20)` to the same checked Q4.28 coefficient;
`gain` and `gain_db` are mutually exclusive. Zero dB and linear gain 1 are
equivalent. Values that are non-finite, outside Q4.28, or underflow to zero
are rejected. Runtime Gain and its Exact classification are unchanged.

Required input 0 `audio`: Audio. Output 0 `audio`: Audio. It processes the
buffer while preserving positioned start and extent. Intrinsic class is Exact;
it is distinct from `control_gain`.

#### `control_gain`

No static Parameters.

| Runtime input | Project port | Type | Default |
| ---: | --- | --- | --- |
| 0 | `audio` | Audio | required |
| 1 | `gain` | Control (linear multiplier) | Constant 1.0, fixed |

Output 0 `audio`: Audio. Intrinsic class is Pure. A Constant Control remains a
Control input; it is not rewritten to `gain`.

#### `reverse`

No Parameters. Required input 0 `audio`: Audio. Output 0 `audio`: Audio.
Reverses each channel's frame order, preserving the positioned start and
length; it does not reverse timeline coordinates. Intrinsic class is Exact.

#### `mix_matrix`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `matrix` | `array<array<f64>>` | required | `Vec<Vec<Sample>>`, checked Q4.28 coefficients |

`audio` is a variable-length ordered array of Audio Signal Bindings, mapped
to the ordered Runtime input sequence starting at input 0. Output 0 `audio`
is Audio. Matrix rows correspond to output channels; columns correspond to
input channels concatenated in binding-array order. No normalization, pan
law, completion or automatic channel conversion is performed. Runtime rejects
an empty matrix or rows whose length differs from the total resolved input
channel count. Matrix row count determines output channels. Empty input
buffers are ignored when selecting the output range; if every input has zero
frames (including no inputs), the result has zero frames at frame 0. Positioned
Mix and Exact reproducibility semantics are retained.

#### `pan_mono` and `stereo_balance` (Early CLI sugar)

`pan_mono` takes one mono Audio input and optional `pan` f64 in [-1,1]
(default 0). It lowers to `AudioOp::Mix` with rows
`[[sqrt((1-pan)/2)], [sqrt((1+pan)/2)]]`: -1 is left, 0 is equal-power
center, +1 is right. `stereo_balance` takes one stereo input and optional
`balance` f64 in [-1,1] (default 0); it lowers to diagonal rows
`[[left,0],[0,right]]`, where positive values attenuate right as `1-balance`
and negative values attenuate left as `1+balance`. Center is identity and
there is no cross-mix. Coefficients use checked ties-to-even Q4.28 conversion.
Both retain the existing Mix Runtime and Exact behavior. These IDs describe
the bounded Early CLI adapter and do not add DSP Runtime operations.

#### `biquad`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `kind` | enum `{low_pass, high_pass, band_pass, notch, peaking, low_shelf, high_shelf, all_pass}` | required | `BiquadKind`; may use normal Static Binding |

| Runtime input | Project port | Type | Default |
| ---: | --- | --- | --- |
| 0 | `audio` | Audio | required |
| 1 | `frequency_hz` | Control | required |
| 2 | `q` | Control | Constant `0.7071067811865476` |
| 3 | `gain_db` | Control | Constant 0.0 |
| 4 | `slope` | Control | Constant 1.0 |

Output 0 `audio`: Audio. Sample rate is injected. Supplied controls must be
finite, including controls unused by a selected kind. Current coefficient
validation requires `0 < frequency_hz < Nyquist`; Q is positive for non-shelf
kinds; gain is finite when used; shelf slope satisfies `0 < slope <= 1`.
Existing RBJ behavior and Pure class remain.

#### `compressor`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `ratio` | `f64` | required | finite, `>= 1.0` |
| `attack` | `frame_count` | required | `FrameCount` |
| `release` | `frame_count` | required | `FrameCount` |
| `knee` | `builtin/compressor_knee` | hard, fixed | `Knee`; soft width finite and `> 0` |
| `lookahead` | `frame_count` | 0, fixed | `FrameCount` |
| `external_sidechain` | `bool` | false, fixed | literal-only structural parameter |

With sidechain disabled: Runtime inputs 0 `audio` (Audio), 1
`threshold_dbfs` (Control, required), 2 `makeup_db` (Control, Constant 0.0).
With sidechain enabled: input 0 `audio` (Audio), 1 `sidechain` (Audio), 2
`threshold_dbfs` (Control, required), 3 `makeup_db` (Control, Constant 0.0).
Output 0 `audio`: Audio. Main input defines output extent; sidechain is
positioned on the same absolute timeline. The detector is linked peak;
attack/release are frame-domain smoothing and lookahead is offline. Intrinsic
class is Pure. Port-shape mismatch is an error.

#### `limiter`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `ceiling_dbfs` | `f64` | required | finite; checked by current limiter |
| `lookahead` | `frame_count` | 0, fixed | `FrameCount` |
| `release` | `frame_count` | required | `FrameCount` |

Required input 0 `audio`: Audio. Output 0 `audio`: Audio. This is the existing
Sample Peak Limiter, not a True Peak guarantee. Lookahead and positioned
output behavior follow current implementation; no realtime delay compensation
is implied. Intrinsic class is Pure.

#### `delay`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `delay_seconds` | `f64` | required | finite, `> 0`; at least one frame after sample-rate conversion |
| `feedback` | `f64` | required | finite, `[0, 1)` |
| `mix` | `f64` | required | finite, `[0, 1]`; dry/wet crossfade |

Project sample rate is injected. Output 0 `audio`: Audio, same frame count,
position, and channel count as the input. Fractional delay uses the Runtime's
existing linear interpolation after converting seconds to frames. Every
channel has an independent delay line. Delay feedback does not extend output;
put `audio_pad` before this Operation to render explicit tail frames. Intrinsic
class is Pure.

#### `modulated_delay`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `base_delay_seconds` | `f64` | required | finite, positive; center delay |
| `depth_seconds` | `f64` | required | finite, nonnegative; excursion |
| `rate_hz` | `f64` | required | finite, `[0, sample_rate / 2)` |
| `phase_cycles` | `f64` | required | finite; phase at input Buffer frame zero |
| `feedback` | `f64` | required | finite, `[0, 1)` |
| `mix` | `f64` | required | finite, `[0, 1]` |

Project sample rate is injected. Output 0 `audio` preserves input position,
frame count, and channels. All channels share LFO phase, while each channel's
delay state is independent. The minimum modulated delay must be at least one
sample frame. The checked ring plan is
`floor((base_delay_seconds + depth_seconds) * sample_rate) + 2` `f64` frames,
with one ring reused sequentially across channels and capped at 1,048,576
frames (8 MiB). This auxiliary allocation is not PCM
`intermediate_channel_frames`. It has no automatic tail extension; place
`audio_pad` before the effect. Parameter validation is not bypassed when
`mix` is zero. All parameters and Sample Rate are included in Runtime
identity. Intrinsic class is Pure.

#### `stereo_chorus`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `base_delay_seconds` | `f64` | required | finite, positive; center delay |
| `depth_seconds` | `f64` | required | finite, nonnegative; excursion |
| `rate_hz` | `f64` | required | finite, `[0, sample_rate / 2)` |
| `phase_cycles` | `f64` | required | finite; left LFO phase at input Buffer frame zero |
| `phase_offset_cycles` | `f64` | required | finite, `[0, 1]`; right-channel phase offset |
| `mix` | `f64` | required | finite, `[0, 1]`; linear dry/wet blend |

Project sample rate is injected. It accepts Mono or Stereo and always outputs
Stereo, preserving start frame and frame count. Mono is fed identically to
both paths; Stereo channels are independent and have no crossfeed. The right
LFO phase is the normalized left phase plus `phase_offset_cycles`, normalized
to one cycle. The checked ring plan is shared with Modulated Delay and uses
`floor((base_delay_seconds + depth_seconds) * sample_rate) + 2` f64 frames,
with one ring reused sequentially for the two channels and capped at
1,048,576 frames (8 MiB). This auxiliary storage is separate from PCM
channel-frame accounting. `mix = 0` exactly duplicates Mono or preserves
Stereo input while still validating all parameters. There is no crossfeed,
automatic tail extension, width control, or multi-voice path; use `audio_pad`
before the operation when needed. Every parameter and Sample Rate contributes
to Runtime identity. Intrinsic class is Pure.

#### `tremolo`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `rate_hz` | `f64` | required | finite, `[0, sample_rate / 2)` |
| `depth` | `f64` | required | finite, `[0, 1]` |
| `phase_cycles` | `f64` | required | finite; phase at input Buffer frame zero |

Uses the Sine LFO `s = sin(2π * phase)` and applies `gain = 1 - depth * (1 -
s) / 2` to every input channel. Gain remains in `[1-depth, 1]`: there is no
boost or makeup gain. It preserves channel count, start frame, and frame count;
depth zero is PCM-identical. Rate zero holds the selected phase. It allocates
no full-length LFO buffer and has no automatic tail extension. All parameters
and Sample Rate contribute to Runtime identity. Intrinsic class is Pure.

#### `wah`

| Parameter / input | Project type | Constraint |
| --- | --- | --- |
| `min_frequency_hz` | `f64` | finite, at least 20 Hz |
| `max_frequency_hz` | `f64` | finite, greater than minimum and below Nyquist |
| `q` | `f64` | finite, `[0.5, 12]` |
| `mix` | `f64` | finite, `[0, 1]` |
| `audio` | Audio | one Node Output |
| `position` | Control | constant or Control Source Node Output, all values `[0, 1]` |

Position 0 is heel and 1 is toe. Center frequency follows
`min * (max / min)^position`; a 2 ms one-pole smoother starts at the first
control value at the input's absolute start frame. The filter uses the existing
RBJ constant-peak Band-pass coefficients with unity response at its center; Q is not a gain
control. It preserves channels, start, and extent. No pedal device or MIDI CC
runtime control is provided. The current Early CLI lowers frame-domain
Control Curves and Samples; seconds/beat Control Curves remain unsupported.

#### `auto_wah`

Uses the same four frequency/filter parameters as `wah`, plus
`attack_seconds` (`[0.0001, 5]`), `release_seconds` (`[0.0001, 10]`),
`envelope_low_dbfs`, `envelope_high_dbfs` (`-120 <= low < high <= 0`), and
`sweep_direction` (`up` or `down`). It follows the linked absolute peak across
all input channels with a shared zero-initialized envelope, asymmetric
one-pole attack/release, and the same 2 ms position smoother. Filter state is
independent per channel. Quiet/high threshold endpoints map to heel/toe for
`up`, and are reversed for `down`.

#### `lfo_wah`

Uses the same four frequency/filter parameters plus finite `rate_hz` in
`[0, Nyquist)` and finite `phase_cycles`. Position is
`(1 + sin(2π * phase)) / 2`; phase is relative to the input Buffer's first
frame and rate zero holds the selected phase. All three Wah Operations are
Pure, preserve extent and channels, allocate no full-length control buffer,
and do not add an automatic tail. Their time-varying filter can exceed the
input peak. All settings, including Sample Rate, are included in Runtime
identity.

#### `waveshaper`

Parameters are required: `kind` (`tanh`, `cubic`, or `hard_clip`), `drive`
(finite, nonnegative linear input gain), and `mix` (finite `[0,1]`). It uses
the existing Waveshaper DSP without oversampling. Nonlinear harmonics can
alias. Channels and extent are preserved, `mix = 0` is PCM-identical, and no
automatic gain compensation or tail extension is applied.

#### `distortion`

Parameters are required: the same `kind`, nonnegative finite linear `drive`,
`tone` and `mix` in `[0,1]`, and `oversample_factor` in `{1,2,4,8}`. Tone uses
the existing logarithmic 1,000–18,000 Hz mapping, clamped below 0.9 of the
oversampled Nyquist frequency. Existing windowed-sinc oversampling, shaping,
tone filtering, dry/wet mix, and quantization order are reused unchanged.
Channels and extent are preserved; `mix = 0` is PCM-identical. No automatic
gain compensation or tail extension is applied.

DSP and Early CLI preflight share a checked auxiliary-buffer plan. It accounts
for both simultaneously live oversampled `i32` buffers and the exact decimation
and polyphase `f64` kernel elements. Combined auxiliary storage is capped at
128 MiB, independent of Resource Profile PCM channel-frame budgets. At 8x this
is approximately 2,097,152 Mono input frames or 1,048,576 Stereo frames before
the small kernel allowance. The limit applies to explicit `distortion` and
existing Distortion Effect Presets. It prevents large allocations before
rendering; existing Resource Profile limits remain unchanged.

`waveshaper` has no oversampling and can alias. Use `distortion` when
oversampling is needed, while noting that higher factors do not guarantee a
universal quality improvement. Both operations are Pure and do not compensate
output level; use a following `gain` operation when needed. A short runnable
comparison is available with `functone examples show drive-effects`.

### Guitar amp and cabinet

#### `guitar_amp`

Required parameters are `kind` (`clean`, `tanh`, `cubic`, `hard_clip`),
`drive` `[0,12]` linear, `bass_db` / `mid_db` / `treble_db` `[-12,12]`,
`master_db` `[-24,12]`, and `oversample_factor` `{1,2,4,8}`. Clean requires
factor 1 and uses a linear preamp gain without nonlinear DSP. Its order is
75 Hz HPF, preamp gain or the existing Distortion DSP at Tone 1 / Mix 1, then
120 Hz Low Shelf, 750 Hz Peaking EQ (Q=0.9), 3 kHz High Shelf, and Master
Gain. Shelf slope and HPF Q are 1 and 1/sqrt(2), respectively. The parameter
limits keep finite gains in the documented operating range; Q4.28 stages can
still saturate at high input levels.

#### `guitar_cabinet`

Required parameters: `low_cut_hz`, `resonance_hz`, `resonance_gain_db`,
`mid_hz`, `mid_gain_db`, `high_cut_hz`. Frequencies are finite, positive and
below Nyquist, with `low_cut_hz < high_cut_hz`; the two gains are `[-12,12]`
dB. Processing order is HPF (Q=1/sqrt(2)), resonance Peaking (fixed Q=1),
mid Peaking (fixed Q=0.9), and two cascaded second-order Low-pass sections
(each Q=1/sqrt(2)). The cascade is not a fourth-order Butterworth alignment
and is approximately −6 dB at the shared cutoff. This is a static algorithmic
cabinet approximation; it uses no IR, mic position, or external samples.

Both operations are Pure and preserve input channel count, start frame, and
frame count. No automatic tail is added; an upstream `audio_pad` can extend
the processed interval. The nonlinear amp's checked peak auxiliary plan
combines the existing Distortion plan and a transient Biquad scratch allocation
under 128 MiB. The cabinet uses one transient Biquad output buffer. These
auxiliary estimates are separate from normal PCM Resource Profile accounting.
Neither operation changes existing GM models or Distortion Presets. The
[comparison Project](../examples/early_cli/guitar_amp_cabinet_project.json)
places the amp and cabinet after a GM Program 28 v2 Sequence Renderer.

See [MP12c completion and response measurements](MP12C_COMPLETION.md).

#### `auto_pan`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `rate_hz` | `f64` | required | finite, `[0, sample_rate / 2)` |
| `depth` | `f64` | required | finite, `[0, 1]` |
| `phase_cycles` | `f64` | required | finite; phase at input Buffer frame zero |

Uses `p = depth * sin(2π * phase)`. Mono uses equal-power gains
`sqrt((1-p)/2)` and `sqrt((1+p)/2)`. A centered Mono input therefore has
about −3.01 dB per output channel even at depth zero. Stereo uses attenuation
only: Left gain `1-max(p, 0)`, Right gain `1+min(p, 0)`. It never crossfeeds,
folds to Mono, or boosts; depth zero exactly preserves Stereo PCM. Positive
`p` moves Mono right and attenuates only Left for Stereo, which has the
opposite sign convention from `stereo_balance`. It accepts only Mono/Stereo,
always outputs Stereo, and preserves start frame and extent. Rate zero holds
the selected phase. No full-length LFO buffer or automatic tail extension is
used. All parameters and Sample Rate contribute to Runtime identity. Intrinsic
class is Pure.

#### `reverb`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `room_size` | `f64` | required | finite, `[0, 1]` |
| `damping` | `f64` | required | finite, `[0, 1]` |
| `mix` | `f64` | required | finite, `[0, 1]`; dry/wet blend |

Project sample rate is injected. Output 0 `audio` preserves input position,
frame count, and channels; each channel is processed independently. The mix
uses the existing Runtime's `dry * (1 - mix) + wet * mix` equation. Its wet
branch includes the algorithm's fixed internal input gain; there is no
automatic makeup gain or normalization. `mix = 0` selects dry and `mix = 1`
selects wet. Use `audio_pad` before Reverb when a rendered tail is needed.
Intrinsic class is Pure.

#### `fdn_reverb`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `decay_seconds` | `f64` | required | finite, `> 0`; T60 in seconds |
| `damping` | `f64` | required | finite, `[0, 1)` |
| `size` | `f64` | required | finite, `[0, 1]` |
| `mix` | `f64` | required | finite, `[0, 1]`; dry/wet blend |

Project sample rate is injected. Output 0 `audio` preserves input position,
frame count, and channels; the 8-line FDN is processed independently per
channel. Wet/dry uses the Runtime's `dry * (1 - mix) + wet * mix` blend. No
automatic gain compensation or normalization is applied. `mix = 0` selects
dry and `mix = 1` selects wet. Use `audio_pad` before FDN Reverb to render an
explicit tail. Intrinsic class is Pure.

#### `stereo_fdn_reverb`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `decay_seconds` | `f64` | required | finite, `> 0`; derived per-line feedback must be finite and `< 1` |
| `damping` | `f64` | required | finite, `[0, 1)` |
| `size` | `f64` | required | finite, `[0, 1]` |
| `mix` | `f64` | required | finite, `[0, 1]` |
| `width` | `f64` | required | finite, `[0, 1]`; applies to Wet Side only |
| `predelay_seconds` | `f64` | required | finite, `[0, 0.25]`; ties-to-even frame conversion at Project rate |
| `early_reflections_mix` | `f64` | optional (`0`) | finite, `[0, 1]`; linear blend between fixed early taps and late FDN Wet Mid/Side |

One required `audio` input accepts Mono or Stereo and output is always Stereo.
The shared eight-line normalized Hadamard FDN receives `Mid=(L+R)/2` and
`Side=(L-R)/2` through distinct orthonormal injection vectors, then decodes
Wet Mid/Side with another pair of orthonormal vectors. Dry channels retain
their positions independently of Width. Predelay delays only the Wet FDN
input. Optional Early Mix blends a fixed deterministic eight-tap feedforward
response with the late FDN Wet Mid/Side response. Tap delays use the Size scale
`0.25 + 1.25*size`, nearest ties-to-even conversion, a one-frame minimum, and
the independently converted Predelay. Taps read original input history and do
not feed FDN feedback. Start frame and frame count are preserved, including when `mix=0`;
there is no automatic tail extension. Put `audio_pad` before this Operation
to choose the processing window for a tail. It is separate from `fdn_reverb`,
which processes channels independently and preserves channel count. Intrinsic
class is Pure. No Stereo FDN preset is registered in MP8b.

#### `audio_pad`

| Parameter | Project type | Default | Runtime type / constraint |
| --- | --- | --- | --- |
| `tail_frames` | `frame_count` | required | unsigned frame count; must fit output and Resource Profile |

One required input `audio`: Audio. Output 0 `audio` preserves the input start,
channel count, and all existing samples, then appends exactly `tail_frames`
samples of digital zero to every planar channel. `tail_frames = 0` preserves
the range and samples. Output length is input length plus the explicit tail;
Delay and Reverb do not extend their own output implicitly. Preflight checks
addition overflow, the output-frame limit, and cumulative intermediate frame
usage before rendering. `audio_pad` is Exact and its tail extent is part of its
Render Key. Place it before the effect whose tail should be rendered. It cannot
restore an instrument or Voice signal already truncated by its own gate.

### Analysis

#### `analyze`

`analysis_kind` is a required literal structural enum selecting the effective
Parameter schema and Analysis output subtype. Optional `range` is a
`builtin/time_range`; omission means the full input and remains omitted in
Project data. Lowering resolves it to the runtime half-open `FrameRange` and
retains existing input-range intersection behavior. Every variant has input
0 `audio`: Audio and output 0 `analysis`: Analysis of the selected kind.

| `analysis_kind` | Additional Parameters | Runtime configuration |
| --- | --- | --- |
| `peaks` | none | `AnalysisNodeSpec::Peaks { range }` |
| `levels` | none | `AnalysisNodeSpec::Levels { range }` |
| `waveform` | `channel: u32 = 0`; `bin_frames: frame_count` required | `Waveform { channel, range, bin_frames }` |
| `spectrum` | `channel: u32 = 0`; `fft_size: u32` required; `window: enum {rectangular, periodic_hann} = periodic_hann` | `Spectrum`, Project sample rate injected |
| `spectrogram` | `channel: u32 = 0`; `fft_size: u32` required; `hop_size: frame_count` required; same `window` default | `Spectrogram`, Project sample rate injected |
| `noise_floor` | none | `NoiseFloor`, Project sample rate injected |
| `dynamic_range` | none | `DynamicRange`, Project sample rate injected |
| `loudness` | `layout: enum {mono, stereo}` required | `Loudness`, Project sample rate injected |

Runtime `channel` and `fft_size` are `usize`; conversion must be checked.
`bin_frames` and `hop_size` must be positive; FFT size is 2 through 65,536.
The current implementation also caps Analysis channels at 64, spectrogram
windows at 65,536, and Analysis values at 4,194,304; these are Runtime
resource limits, not immutable Project-format limits. Existing per-kind
range, channel, layout, and allocation constraints remain authoritative.
Intrinsic classification is
Exact for Peaks and Waveform; Pure for Levels, Spectrum, Spectrogram,
NoiseFloor, DynamicRange and Loudness. `peak_normalization` is not an analyze
kind; it is produced by `peak_normalize`.

#### `analysis_to_control`

| Parameter | Project type | Default | Constraint |
| --- | --- | --- | --- |
| `source` | enum `{peaks, levels}` | required, literal-only structural | Determines Analysis input subtype |
| `channel` | `u32` | 0, fixed | checked conversion to runtime `usize` |
| `field` | source-constrained enum | required | Does not alter Port type |

Supported pairs are `peaks/peak_linear`, and `levels/peak_linear`,
`levels/rms_linear`, `levels/dc_linear`. Runtime input 0 `analysis` is
Analysis of `source`; output 0 `control` is Control. Missing or unavailable
measurements fail with the existing analysis error; they are not replaced by
zero. Since `field` does not change the port shape/type, it permits the normal
Static Binding forms; `source` is literal-only because it sets the input
subtype. Intrinsic class is Pure.

#### `peak_normalize`

| Parameter | Project type | Default | Runtime type |
| --- | --- | --- | --- |
| `target_peak` | `f64` linear amplitude | required | `Sample` via checked Q4.28 quantization; positive after conversion |

Required input 0 `audio`: Audio. Outputs: Runtime 0 `audio`: Audio and
Runtime 1 `analysis`: Analysis / `peak_normalization`. These are results of a
single operation and share evaluation. Silence, target and extent behavior
follow existing integer normalization. Intrinsic class is Exact.

## Built-in and enum Parameter Types

| Type | Used by | Project structure |
| --- | --- | --- |
| `control_definition` | `control_source` and Graph Parameters | Tagged Constant/Curve/Samples; see PROJECT_FORMAT.md |
| `sampler_range` | Sampler operations | `start`, `end`: u64 decimal strings |
| `sampler_loop` | Sampler operations | `one_shot`, `forward(range)`, `ping_pong(range)` |
| `sine_partial` | `additive` | `frequency_hz`, `amplitude`, `phase_cycles` |
| `compressor_knee` | `compressor` | `hard` or `soft(width_db)` |
| `time_range` | `analyze` | `start`, `end`, each a `time_position` |

Enum Type has a nonempty array of unique strings. Values are case-sensitive
and are not Unicode-normalized. Type identity is the set of choices, not
presentation order; canonical serialization preserves authored order.
`string` and Enum differ, subsets are different types, and no enum subtyping or
implicit conversion is introduced.

Structured values are bound as a whole. Their interiors contain no Bindings
or expressions. A Catalog entry may condition a schema or port shape on a
literal structural Parameter; arbitrary dynamic port types are out of scope.

## D3 Early CLI preset subset

The bounded Early CLI additionally supports four preset-backed Primitive
Operations. Their identifiers select existing typed Rust preset definitions;
they do not add new DSP algorithms. `presets list --json` and
`presets info ID --json` expose the built-in catalog. The catalog is generated
from the existing typed ID arrays and currently contains 128 GM instruments,
47 GM percussion entries, 26 source presets, and 30 effect presets (231 total).

| Project Operation | Parameters | Inputs | Project/Voice notes |
| --- | --- | --- | --- |
| `gm_instrument` | `program_number: u32` (1–128); optional `model_version: u32` (default 1); `frequency_hz: f64` (Hz); `velocity: f64` ([0,1]); `frames: frame_count` | None | Program and model version are typed literal selections. Version 1 is the legacy implementation for every Program; version 2 is available for Programs 25–29 and 33–35. In Voice Graphs, frequency, velocity, and frames accept the limited scalar bindings. Omitted Voice velocity uses Note amplitude as normalized velocity. |
| `gm_percussion` | `note_number: u32` (35–81); `velocity: f64` ([0,1]); `frames: frame_count` | None | Direct Graph use retains fixed literal selection. In an Early CLI Sequence Voice, `note_number` may bind to the `gm_percussion_note_number` NoteField for a `gm_percussion` Pitch, enabling one Voice Graph to select different drums per Note. Omitted Voice velocity uses Note amplitude. No MIDI Channel 10 handling is implied. |
| `source_preset` | `preset_id: string`; `frequency_hz: f64` (Hz); `frames: frame_count` | None | `preset_id` is a stable typed `SourcePresetId::name()` literal. Frequency and frames accept limited Voice scalar bindings. Preset-specific amplitudes, seeds, and other values remain fixed by the typed definition. Thirteen `ipa_vowel_*` IDs expose static three-Formant presets; `presets info source:ipa_vowel_i --json` reports IPA symbol, F1–F3 centers, shared bandwidth/gain estimates, and data basis. |
| `effect_preset` | `preset_id: string` | One Audio input; `vocoder_talking_synth` takes exactly two ordered Audio bindings | ID and internal effect parameters are fixed by `EffectPresetId`; no independent override schema is exposed. Stereo FDN, Stereo Chorus, and Auto Pan presets accept Mono/Stereo and always output Stereo; all other effects preserve input channels. All preserve input extent and add no automatic tail; use explicit `audio_pad` before time-dependent/tail processing as required. The MP12 guitar/Wah set includes `auto_wah_funk`, `auto_wah_reverse`, `lfo_wah_classic`, `waveshaper_soft_saturation`, three `guitar_amp_*`, and two `guitar_cabinet_*` presets. |

GM Program numbers are one-based, matching the existing Rust preset IDs:
`gm:001` through `gm:128`. For example, `gm:025` is the Functone nylon-guitar
synthesis corresponding by name to GM1 Program 25; no standard sound-set or
MIDI playback compatibility is promised. `drum:035` through `drum:081` use GM
percussion note numbers. The `gm:` and `drum:` catalog IDs are presentation
IDs; Project stores the numeric Program/Note Parameter plus the operation ID.

GM velocity is the preset API's normalized intensity, not a claim that Project
Amplitude and MIDI velocity are universally equivalent. For the bounded
Voice path, Note amplitude supplies velocity only when `velocity` is omitted;
values outside [0,1] are rejected rather than clamped. Direct Graphs must
provide velocity explicitly. The source presets' own amplitudes and preset
seeds remain defined by their typed Rust functions. This subset does not add an
implicit extra amplitude stage, normalization, or limiter.

## MP7c.4b Configurable FormantSynth

The Early CLI additionally accepts the `formant_synth` Operation, backed by
`AudioOp::FormantSynth` and `FormantSynthSpec`. It takes `frequency_hz`,
`amplitude`, `open_quotient`, `skew`, `frames`, `keyframes`,
`vibrato_rate_hz`, and `vibrato_depth`, with no input Ports. A typed Formant
has finite `frequency_hz`, `bandwidth_hz`, and `amplitude`; a typed keyframe
has a decimal-string `at_frame` plus a non-empty Formant array. The Early CLI
structural bounds are 256 keyframes and 32 Formants per keyframe. DSP
validation enforces a common Formant count, frame-zero first keyframe, strict
frame order, valid resonator parameters, and sample-rate frequency bounds.

In Sequence Voice Graphs, `frequency_hz`, `amplitude`, and `frames` may use
the existing scalar Voice bindings. Formant keyframes and shape controls are
literal-only. `pitch_curve` changes the glottal F0, not the Formant centers;
active Vibrato and a Note Pitch Curve are rejected. The new `formant_frames`
budget counts Source frames times Formant count for direct Graph Sources and
expanded Sequence Voices. The runnable example is
[`configurable_formant_synth.json`](../examples/authoring/configurable_formant_synth.json).

Generated GM AudioBuffers enter the ordinary graph as content-addressed
`AudioOp::Source` values; their generation uses the existing deterministic
preset functions and fixed seeds. Preset source/effect names and defaults are
part of the implementation at a particular Git revision, not an independent
versioned asset format. Reproducing prior output therefore requires retaining
the source revision and environment. Render Keys continue to use the Runtime's
operation/content identity; changing implementation code at a later revision
is not promised to preserve an old rendered result or cache across revisions.

These are Early CLI projections, not complete Project Format constraints. All
35 DSP Suite Operations are still not individually Project/CLI mapped; only
the listed preset Operations, the prior E1–E3d set, and `harmonic_stack` are
supported by this bounded Reader/Lowerer. There is no preset preview command
yet, and the catalog distinguishes selection support from free parameter
editing (which remains unavailable for preset-internal values).

## Project/Runtime gaps

1. Runtime DSP support remains broader than Project/CLI support. The bounded
   Early CLI supports its E1–E3d subset, `harmonic_stack`, and the D3 preset
   Operations above. Other merged DSP Suite Operations remain unsupported by
   its strict Project reader and lowerer. A complete Project catalog and
   universal lowering remain future work.
2. `asset_sampler` is not an `AudioOp`; Asset acquisition/decode and lowering
   to the sampler input list are Project/host work.
3. Runtime `Sample::from_f64` uses ties-to-even and saturates. Project
   lowering must additionally reject out-of-range values before conversion;
   the low-level helper alone cannot enforce this format rule.
4. Runtime `FrameCount` is u64 and `FramePosition` i64. Analysis uses `usize`
   for channel/FFT indices, requiring checked conversion.
5. Runtime `add_node` receives numeric input/output counts and derives types
   and order from `AudioOp`; stable Project names and structural checks do not
   exist in the DSP API.
6. Runtime operation errors and resource constraints are distributed across
   implementation code. Project-level semantic failures are now specified as
   savable when representable; Runtime constructors remain authoritative for
   whether their validated types and operations can be built and rendered.
7. `functone-seq` exposes `NoteSequence::plan()` and `render_with()` rather
   than Project Operation Nodes. `plan()` currently requires both a Tempo Map
   and Tuning even for empty/Hertz-only data and uses rounded `frame_at()`
   coordinates. Project Sequence Renderer integration therefore remains an
   orchestration/API extension; it is not another Primitive in this catalog.

The proposed inventory needs no DSP implementation changes. Missing Project
lowering and APIs are future work, not current functionality.

## Future work and F.8.2 implications

Implementation requires a Rust Catalog, consistency coverage, checked
Project-to-Runtime conversion, structural port resolution, named/numeric
mapping, and Asset/Control/time-range lowering. F.8.2 examples must stay
within these twenty operations and existing Control Definition forms; they
cannot assume Control arithmetic/division, Control oscillators, ADSR, relative
Additive, Audio-to-Control conversion, or high-quality resampling. FM/PM
modulators must be Control signals, not raw Audio oscillator outputs.
Sample-following pitch and composite note envelopes may require simplifying
the example or adding future DSP operations.

The exact Project/runtime validation API, lowering entry points, Analysis
Artifact payload mapping, Asset Resolver and catalog API remain unimplemented.
This decision does not complete M5.1.

## MP13b / MP13c bounded Plugin Source extension

MP13b adds the Early CLI `plugin_source` primitive in Sequence Renderer Voice
Graphs only. It is not part of the original twenty-operation M5.1 catalog or a
dynamic operation registry. Its required parameters are Plugin ID, package
version, module SHA-256, sample rate, channel count, seed, frequency, velocity,
and frame count. Project authoring records identity and typed voice bindings;
the invoking Native CLI separately authorizes the matching bundle with
`--plugin-bundle ID=PATH`. The operation emits mono audio and is always treated
as Impure. Manifest-defined `f64`, `i64`, `bool`, and `string` Parameters are
accepted as additional static literal bindings; the Host resolves defaults
and validates types/ranges before rendering. The same values are sent on
Create and each Process call. Automation is unavailable. See the
[Plugin Authoring Guide](PLUGIN_AUTHORING_GUIDE.md) for the author workflow
and [MP13c completion](MP13C_COMPLETION.md) for limits and unsupported
combinations.
