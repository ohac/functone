# H.3d.5 Time and Duration Review

This review checks the implemented Project time values against the agreed
Project Format and records the representation policy for later Sequence
Model work. It adds no Model type or time-conversion API. H.3d.5 is complete;
H.3d.6 remains the integration and completion step.

## Sources reviewed

- `PROJECT_FORMAT.md`: Sequence/Note timing, Tuning and Tempo Map, Time
  Position, Placement/Performance Tempo Map/Tempo Origin, Voice output extent,
  Control coordinates, Analysis range, Export range, validation and
  saveability.
- `OPERATION_CATALOG.md`: Analysis range and frame-related operation
  parameters.
- `ARCHITECTURE.md`, `DECISIONS.md`, `OPEN_QUESTIONS.md`, `ROADMAP.md`, and
  `README.md`.
- `H3C_MODEL_LAYOUT.md`, `H3D1_MODEL_LAYOUT.md`,
  `H3D2_EXACT_NUMERIC_COMPARISON.md`, `H3D3_MODEL_LAYOUT.md`, and
  `H3D4_MODEL_LAYOUT.md`.
- `model/time.rs`, `model/tempo.rs`, `model/project.rs`, `model/literal.rs`,
  `model/binding.rs`, `model/control.rs`, and `model/tests.rs`.
- Runtime timing in `functone-core` and `functone-seq`, including
  `FramePosition`, `FrameCount`, `Rational`, `TempoMap`, and note planning.

## Implemented Project types

`model::TimePosition` is an absolute common-timeline coordinate with these
variants:

| Variant | Stored representation | Meaning |
| --- | --- | --- |
| `Frame(i64)` | signed integer sample frame | Absolute position on the Project frame timeline |
| `Seconds(Rational)` | exact rational seconds | Absolute position in seconds |
| `Beat { tempo_map: TempoMapId, value: Rational }` | typed map ID and rational beat | Absolute beat coordinate on the explicitly named map |

All three forms can represent negative positions. A Beat value owns only the
typed ID and authored coordinate; construction does not resolve the ID or
copy a Tempo Map definition into the position. `ProjectSettings` owns the
Project sample rate separately. `ProjectDefaults` carries optional typed
Tuning and Tempo Map references without resolving them. `TempoMapDefinition`
is separately keyed by `TempoMapId` and has no sample-rate field.

`model::TimeRange` stores `start` and `end` as independent `TimePosition`
values and documents the half-open interval `[start, end)`. Its structural
type does not require matching coordinate variants or matching Beat map IDs,
and does not require `start < end`. This agrees with the Model policy: range
ordering and coordinate compatibility are semantic checks. Equal endpoints
are representable (an empty range); reversed endpoints and heterogeneous
coordinates are also representable for later context-specific validation.
For example, an Export endpoint order may be invalid before rounding, while
equal rounded Export endpoints are an allowed empty result. These contextual
rules do not change `TimeRange`'s general Model structure.

`TimePosition` and `TimeRange` derive `Debug`, `Clone`, `PartialEq`, and `Eq`.
They do not implement `Hash`, `Copy`, `Ord`, or `PartialOrd`. Equality
compares the stored coordinate variant, exact Rational value, and for Beat,
the typed Tempo Map ID. This is authored Model Equality, not converted-time
equality. The types perform no resolution, validation, conversion, or
rounding.

## Time concepts and representations

| Concept | Existing representation and unit | Sign and validation notes |
| --- | --- | --- |
| Absolute Beat | `TimePosition::Beat { TempoMapId, Rational }`; a quarter note is `1/1` | Negative positions allowed; explicit map required; resolution is later |
| Relative Beat / Offset | `Rational` in Sequence Event/Instance fields and Tempo Origin | Sequence starts may be negative. These are relative values, not absolute `TimePosition`s; Tempo Origin is a beat on the selected Performance Tempo Map corresponding to relative beat zero |
| Tempo Change position | `Rational` `TempoChange::at` | Absolute beat in that Tempo Map; negative values allowed; authored order is retained in Model |
| Seconds Position | `TimePosition::Seconds(Rational)` | Absolute rational seconds; negative values allowed |
| Frame Position | `TimePosition::Frame(i64)`; Runtime uses `functone_core::FramePosition(i64)` | Signed absolute timeline coordinate; negative values allowed |
| Sequence Length | Project JSON Rational beat length | Explicit, nonnegative, zero allowed; describes musical extent, not an audio crop; never inferred from events |
| Note Duration | Project JSON Rational quarter-note beat length | Positive by semantic rule; independent of Gate; events extending past Sequence Length remain intact |
| Note Gate | Project JSON Rational beat length; `NoteField::GateFrames` later exposes a `FrameCount` | Positive and no longer than Note Duration by semantic rule; Runtime `note_gate` is a Voice-local Control signal, not a Duration value |
| Frame Count | Project parameter/NoteField representation is `u64`; Runtime `FrameCount(u64)` | Nonnegative length/count, distinct from signed position; operation-specific validation applies |
| Time Range | `TimeRange { start: TimePosition, end: TimePosition }` | Half-open endpoints; contextual ordering and coordinate compatibility are semantic |
| Control time | Frame, Seconds, or Beat coordinate chosen for the whole Curve; frame point `i64`, other positions `Rational`, Beat includes explicit `TempoMapId` | Negative coordinates allowed. Points are absolute in the selected curve coordinate; Voice curves run in Voice-local frame time, with no implicit Renderer Placement/Tempo Origin shift |
| Analysis time | Optional `builtin/time_range` for `analyze` | Omission means full input. Later lowering resolves to a half-open Runtime `FrameRange` and intersects input range |
| Export range | Explicit `TimeRange` or `native` / `from_zero` policy | Applied after rendering; explicit endpoints map independently to frames and form a half-open range. Negative positions allowed; equal rounded endpoints are empty output |
| Sequence Placement | A `TimePosition` on the common timeline | Separate from the Performance Tempo Map and Tempo Origin; Beat Placement names its own map |
| Performance Tempo Map | Tempo Map ID selected for flattened Sequence-relative beats | Converts flattened relative beats to elapsed absolute time; children do not independently apply their defaults |
| Tempo Origin | Rational beat on the Performance Tempo Map | Identifies the map beat corresponding to relative beat zero; omitted and explicit zero remain distinguishable |
| Voice output / Audio extent | Positioned Runtime Audio ranges in signed frame coordinates | May begin before note onset and extend beyond Gate, Note Duration, Sequence Length, or repeat boundaries; tails are not implicitly cropped |

Project beat values use normalized Rational strings, not a fixed PPQ/tick
coordinate. M4.6 MIDI import maps absolute SMF ticks to exact rational beats
`tick / PPQ`; export maps Rational beats to an explicitly selected or
denominator-derived PPQ subject to its documented limits. PPQ is an
interchange representation and does not replace Project beat storage.

## Duration, Gate, and output extent

The Model and format distinguish four lengths that must not be substituted
for one another:

1. **Note Duration** is a positive musical beat span.
2. **Gate** is a separately-authored positive musical beat span bounded by
   Note Duration. MIDI Note Off corresponds to Gate. There is no implicit
   `gate = duration` default.
3. **Sequence Length** is an explicit musical extent that includes trailing
   rests and repeat spacing. It is not a note boundary or audio crop. Events
   outside it remain stored and are not clipped.
4. **Voice Audio Length** is the range actually produced by a Voice. It may
   include pre-onset audio or a release tail outside Gate and Duration.
   Render/Export range is a further post-render selection/padding policy.

The Project `note_gate` binding describes the Voice-local function
`G(f) = 1` for `0 <= f < gate_frames`, and zero otherwise. It is not an
ADSR, a NoteEvent, or a stored `FrameCount`. The defined Runtime mapping
handles zero Gate frames and Gate values above `i64::MAX` over the signed
frame query domain without wrapping or clamping. These are execution rules;
this review adds no Gate Model or signal generator.

## Type policy for later Sequence Model

- Reuse `TimePosition` and `TimeRange` for absolute coordinates and ranges.
- Use existing `Rational` for beat coordinates, relative beat offsets,
  Sequence Length, Note Duration, Gate, Tempo Origin, and BPM as already
  specified. Do not introduce a generic Duration enum, Beat Duration,
  Beat Offset, or BPM newtype in the Project Model at this stage.
- Relative Sequence values remain relative `Rational`s and are not mislabeled
  as absolute `TimePosition`s.
- Keep signed `FramePosition` distinct from unsigned `FrameCount`.
- Keep the format's explicitly specified integer fields (such as frame
  positions and Sample Control start) in their existing signed integer form.
- Do not reject representable non-positive duration/tempo values or other
  semantic errors during Model construction merely to enforce a positive
  semantic constraint. Rational's own denominator/normalization invariants
  remain structural invariants.
- Runtime wrappers such as `BeatPosition`, `BeatDuration`, and `Bpm` are
  separate validated Runtime types. Their stricter constructors do not alter
  Project storage or JSON representation.

No Rust type changes were required by this review.

## Resolution, rounding, and arithmetic safety

Placement, Performance Tempo Map, and Tempo Origin are separate inputs.
Placement Beat uses its explicitly named map to find Placement time;
Performance Tempo Map converts flattened Sequence-relative beats; Tempo
Origin anchors relative beat zero within that performance map. The specified
absolute frame mapping is

```text
F(b) = roundEven(S * [p + T(a + b) - T(a)])
```

where `T` is unrounded Rational map time, `a` is Tempo Origin, `b` is a
flattened relative beat, `p` is unrounded Placement time, and `S` is Project
sample rate. Frame Placement `f` corresponds to exact time `f/S`. Placement
and elapsed Sequence time must not be rounded separately. Note start, note
end, and gate end are independently mapped as absolute endpoints; Frame
Duration and Gate counts are differences of those mapped endpoints, not
separately rounded beat lengths.

The already-defined final rounding is nearest-even on the final absolute
frame position. Negative positions use the same tie rule. Fixed-width
Rational operations can overflow and must return an error; they must not use
floating-point fallback, wrapping, saturation, or clamping. Final absolute
positions must fit signed `i64` frames. Subtracting two valid signed frame
positions can exceed `i64` even though the nonnegative full-domain difference
can fit `u64`; implementations therefore need a wider checked intermediate
and checked conversion to `u64`. Verify endpoint order and representability
before converting a signed difference to an unsigned count.

Existing Runtime `TempoMap::frame_at()` integrates piecewise Rational
segments and rounds one absolute position to nearest-even. Its
`frames_between()` checks beat order, maps both endpoints, subtracts in
`i128`, and converts to `u64`. The Project composition formula still needs an
unrounded Rational-time/frame API capable of combining fractional Placement
and performance offset before one final rounding; this remains an open
Runtime/orchestration question. No time arithmetic or Runtime API was added
here.

## Existing test and layout review

The existing Project Model tests cover:

- `Frame(i64::MIN)`, zero, and `Frame(i64::MAX)` retention.
- Distinct Frame and Seconds variants, negative Rational Seconds, and
  negative Rational Beat values.
- Typed Tempo Map ID retention, distinct map identity, and unresolved map
  references.
- `TimeRange` with mixed coordinate kinds, independent editing, equal
  endpoints, reversed frame endpoints, and different Tempo Map IDs.
- Retention of semantically invalid values inside typed literals, including
  reversed and mixed-domain ranges.
- Project defaults retaining unresolved Tuning/Tempo Map IDs.
- Rational normalization/equality/hash and exact comparison boundaries in
  the existing math and H.3d.2 tests.

This coverage is sufficient for the existing representation contract; no
duplicate tests or production changes were needed. `TimePosition` and
`TimeRange` intentionally have no `Hash` implementation, so no Hash contract
is asserted for them. Value equality is tested independently from typed
reference resolution.

No Model layout changed. Existing recorded measurements remain historical
observations, not new measurements in this review: `H3C_MODEL_LAYOUT.md`
does not record standalone `TimePosition`, `TimeRange`, or `ProjectDefaults`
layouts (it records the boxed `TimeRange` payload); H.3d layout documents
record Rational and Tempo Map values. No stable ABI or total heap/RSS
guarantee follows from those historical observations.

## Validation and ownership boundaries

- **Model construction** retains authored values and typed IDs; it does not
  resolve Tempo Map references or normalize ranges.
- **Structural reading** will check JSON shape and primitive representations
  without confusing those checks with musical range validity.
- **Semantic validation** owns positive Sequence Length/Duration/Gate and
  BPM rules, `gate <= duration`, Tempo Change ordering, and context-specific
  range/domain checks. Existing Project Format rules determine whether a
  semantic error remains saveable; Model representability alone does not
  imply saveability or renderability.
- **Resolution / Runtime conversion** owns reference lookup, checked Rational
  transforms, Tempo Map application, frame rounding, and conversion to
  Runtime frame types.
- **Runtime resource/operation validation** owns output buffer range,
  allocation, and operation-specific frame-count constraints.

## Open questions retained for later stages

- H.3e/H.3f must express Sequence, Note, Control, and Asset definitions using
  the relative/absolute and length distinctions above.
- H.3g/H.3h/H.3i must integrate Graph, Target, and Export ranges without
  conflating coordinate compatibility, semantic validity, and rendered
  output extent.
- H.5/H.6/H.7 remain responsible for structural reading, canonical output,
  reference resolution, semantic checks, and saveability diagnostics.
- M5.2 or the assigned execution milestone must decide the additive API for
  unrounded Rational frame coordinates and implement Project Placement plus
  Performance Tempo composition without changing existing `frame_at()`
  semantics.
- The specified u64 GateFrames-to-signed-i64 frame-domain mapping and its
  boundary cases (`0`, `1`, `i64::MAX`, and values above `i64::MAX`) must be
  covered when Runtime NoteGate generation is implemented.
- Exact expansion, memory, and silence-range resource limits remain governed
  by the existing open questions and H.2 limits; this review selects no new
  limits.

H.3d.6 remains responsible for the later Musical Foundations integration
review. H.3e and later milestones remain unimplemented.
