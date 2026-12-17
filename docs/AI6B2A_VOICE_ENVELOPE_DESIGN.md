# AI6b.2a — Voice Envelope Consistency Design and Frame Extent Investigation

Status: **AI6b.2a Complete**. The investigation itself remains a record of the
pre-implementation behavior at its stated baseline. The recommended bounded
change was implemented in AI6b.2b; AI6b.2c is not started, and AI6b remains in
progress. See [`AI6B2B_COMPLETION.md`](AI6B2B_COMPLETION.md) for the verified
post-change behavior.

Baseline: `44fc31420f5938c85e70b80971bf200dc47262cd` (`main`, matching
`origin/main` at start). Existing user ZIPs and `benchmarks/ai5c/__pycache__/`
were preserved and excluded from this work.

## Findings in brief

The Sequence Renderer computes a per-Note Voice extent from the TempoMap-derived
Gate frame count. With an explicit paired envelope, the half-open Voice extent
is `gate_frames + release_frames + 1`; the last included frame is the zero-valued
release endpoint. The Attack is a gain ramp inside the Gate and does not add
frames. Attack must be positive and no greater than every rendered Note Gate.
Release is positive. Without an envelope, the Voice extent is exactly the Gate.

GM Instrument, Sine, Oscillator, HarmonicStack, and Source Preset paths can
expand a Voice Graph source whose frame binding follows Gate to the enveloped
Voice extent. GM Percussion does not have that expansion: its resolved source
frames must already equal the Voice extent. The standard percussion example
binds source frames to Gate, so adding the otherwise valid renderer-wide
Attack/Release pair produces a preflight frame mismatch. This is a current
implementation asymmetry and a bounded capability constraint; it is not a
reason to relax arbitrary Voice Graph extent validation.

**AI6b.2b design outcome:** implement the narrow GM Percussion counterpart
to the existing gate-following GM Instrument rule. Only when the paired
envelope is explicit and the percussion source's resolved `frames` binding
follows Gate, generate the source for the resolved Voice extent. Keep strict
extent equality for literals, unrelated parameters, and other mismatches.
Keep all Reader, Attack/Gate, Overflow, Resource, validation-only and source
parameter checks in their existing order before cache use. Improve the
diagnostic in the same narrow area if its current generic wording remains.

This accepts a class of Projects currently rejected at validation; that is an
intentional compatibility expansion. Envelope-free percussion, existing GM
Instrument, and existing Sine results must remain bit-identical. The extension
does **not** promise that a source generated for `N+R+1` frames has the same
first `N` samples as a source generated for `N` frames; the survey below found
counterexamples. That behavior needs to be treated as part of the exact source
generation input and rechecked against the intended envelope semantics.

## Code path and contract

Relevant implementation:

- `crates/functone-project/src/json/project_reader.rs`: Early CLI reads the
  paired `envelope_attack_frames` / `envelope_release_frames` Voice arguments
  and matching `frame_count` parameters. Both fields must be present together;
  values must be positive decimal-string literals. This is the Early CLI
  convention documented by E3b/E3c, not a general per-Note Project Format
  envelope contract.
- `crates/functone-cli/src/sequence_render.rs::plan_project_sequence`: note
  onset, duration and gate end are converted through the resolved tempo map.
  Gate frames are `gate_end_frame - start_frame`; Swing and instance expansion
  occur before these absolute frame positions are rendered. Zero-frame Gates
  are rejected.
- `preflight`: checks `attack_frames <= gate_frames` for each expanded Note,
  then computes `G + R + 1` with checked arithmetic when an envelope is present
  (`G` otherwise). Per-Voice output caps, cumulative Voice Graph node-frames,
  overlapping rendered-Voice count and final end positions are checked before
  audio generation.
- Sequence planning/resource estimation and actual render both compute the
  furthest Note end as `start + G + R + 1`, bounded by logical Sequence length.
  The renderer's output extent is the maximum of logical length and furthest
  Voice end. The Runtime places each Voice at its scheduled start and mixes its
  full extent; it does not crop the release back to Gate.
- `render_voice_graph`: for Sine/Oscillator, HarmonicStack, Source Preset and
  GM Instrument, a resolved source `frames == G` is expanded to the Voice
  extent only when the binding is recognized as following Gate. A different
  extent remains a hard mismatch. GM Instrument has a compatibility fallback
  to Voice extent when `frames` is omitted in the supported internal path.
- The GM Percussion branch (`gm_percussion`) resolves `note_number` 35..81,
  velocity (explicit or Note amplitude), and `frames`; it requires
  `frames == voice_frames`. It has no Gate-following expansion. Missing frames
  is rejected by the Reader. Its source generation therefore never starts in
  the failing envelope case.
- After source Graph rendering, the renderer applies the envelope to the Voice
  audio: zero at local frame 0; linear rise to unity at Attack; unity to Gate
  end (when Attack is earlier); linear fall to zero at `G+R`. The result has
  exactly `G+R+1` samples. This is an explicit renderer-wide Voice envelope,
  applied separately per Note; it is not a GM source-internal release.

These calculations do not vary by output mode. Full renders the complete
graph span. Exact Range retains the full-evaluation-then-crop contract. Preview
may skip Notes outside the requested interval, but a Voice overlapping the
interval retains its complete Voice extent during evaluation. The extension
must not add a range-specific source identity or alter the current cache
lifetime.

For a 48 kHz example with `G=21,600`, `Attack=12`, `Release=280`, the Voice
extent is 21,881 frames. With `Release=4,800`, it is 26,401 frames. An Attack
equal to Gate is permitted; an Attack larger than even one expanded Note's Gate
rejects the renderer. Attack/Release zero and one-sided declarations are
rejected at the Early CLI boundary. Checked additions and coordinate conversion
reject overflow rather than wrapping.

## Reproducible minimal CLI cases

Run from the repository root using the baseline Native Release CLI:

```sh
cargo build --release --locked -p functone-cli
python3 benchmarks/ai6b2a/cli_case_matrix.py \
  --binary target/release/functone \
  --output-dir /tmp/functone-ai6b2a-cli
```

The script copies current public examples and records validation, Resource
Usage, rendered WAV metadata and SHA-256. The captured CLI matrix used CLI
`functone 0.1.0`, Native Release binary SHA-256
`6031deba3148c9be9f0bb0ae51fb8cca9b4b017b9d5b44a4c2d7e06775f5f2b3`.
Machine-readable case results are in
[`benchmarks/ai6b2a/cli_case_results.json`](../benchmarks/ai6b2a/cli_case_results.json).
Baseline WAV and Stem regression hashes are recorded in
[`benchmarks/ai6b2a/canonical_regression.json`](../benchmarks/ai6b2a/canonical_regression.json).

| Case | Result | Output frames | Voice Graph node-frames | Notes |
|---|---:|---:|---:|---|
| A1 GM Instrument, no envelope | valid/rendered | 192,000 | 734,400 | output SHA `57edf182769df3bc8158220e1a6aae8d994cb9641fb14f1b4894224073b57120` |
| A2 GM Instrument, A=12/R=280 | valid/rendered | 192,000 | 738,053 | output SHA `7284c281d1d0254b8cb64a162fe5c13b828aa85cd9d552693211dc2b29f87384` |
| A3 GM Instrument, A=12/R=4,800 | valid/rendered | 194,401 | 796,813 | final long tail extends output; SHA `cec34a833a427a86a0580750a41f31d11e8155c6ca1acbd54bd7afe87fbafe07` |
| B1 GM Percussion, no envelope | valid/rendered | 96,000 | 72,000 | output SHA `5fe1fa7e31640b0417b8de434823e6731b1a105ecb42a85cc509eda4f0c15b58` |
| B2 GM Percussion, A=12/R=280 | rejected | — | — | ``GM Percussion Node `hit` frame count does not match Voice extent``; Resource plan unavailable after semantic failure |
| B3 GM Percussion, A=12/R=4,800 | rejected | — | — | same frame extent failure; no source generated |
| C1 Sine, no envelope | valid/rendered | 96,000 | 345,600 | output SHA `e16290ea76c3c4968a7067e8b9c2826557ebcee2e28a847ae29b3e7b5f788049` |
| C2 Sine, envelope | valid/rendered | 96,001 | 384,016 | output SHA `794a7641b0959a507f468a499bd5068b313dae9f15c138cdc18280a1024189c8` |

The Electric Piano example has seven melody and six chord notes. At 120 BPM,
six melody notes have `G=21,600`, one has `G=43,200`, and the six chord notes
have `G=93,600`. Therefore A1's per-Note requested/source/output extents are
those Gate values. A2 uses 21,881, 43,481 and 93,881 for those groups; A3 uses
26,401, 48,001 and 98,401. A2's release remains inside the four-second logical
Sequence, while A3's final chord extends the output by 2,401 frames. The
percussion example repeats two-beat material: its kick/snare Gates are 12,000
frames and its closed/open hi-hat Gates are 6,000. B1 source/output follows
those Gate lengths. B2 would request Voice extents 12,281/6,281 and B3
16,801/10,801, but the frames argument still resolves to Gate and both fail
before source generation; there are no actual extended Source/output frames to
report. The Sine example has four Notes with `G=21,600`; C1 uses 21,600 frames.
The existing Sine example uses Attack 240 and Release 2,400, so C2 uses 24,001
frames per Note and yields the 96,001-frame output.

All valid examples were mono PCM24 at 48 kHz in this survey. Validation was
run with `validate <project> --profile large --json`; successful cases used
`render <project> --profile large --json --stats -o <wav>`. The test cases
change envelope parameters, so their rendered hashes are not canonical fixture
hashes. `validate` cases B2/B3 fail before a complete Resource plan is returned.
The same source mismatch is seen in semantic preflight and full render; no
failed case was bypassed.

The probes also confirmed: omitting the required GM Percussion `frames`
parameter fails Reader validation; an envelope with only one side fails the
paired-field check; a zero Release fails positive-frame validation;
Attack=1,000,000 fails because it exceeds at least one Note Gate; Release=`u64`
maximum fails the checked Voice extent addition; and replacing the GM
Instrument source frame Parameter with a literal 10,000 fails the independent
source-extent equality check. Thus the current Instrument expansion is limited
to bindings recognized as following Gate. Diagnostics are wrapped in the
generic `early_cli_validation_failed` envelope with a null pointer, but the
message preserves the specific cause. The percussion examples also append a
separate `$.tunings` Early Graph subset message to the frame mismatch; the
direct cause remains the `gm_percussion` extent check at
`sequence_render.rs`.

## GM Source frame-extension survey

`benchmarks/ai6b2a/gm_source_extent/` is a standalone Native Rust harness using
the existing public `functone-dsp` APIs. It performs no CLI or Production
changes. At 48 kHz and velocity 0.8 it rendered every entry in
`ALL_GM_PERCUSSION_PRESETS` (all 47 GM notes 35–81), plus Electric Piano 1,
Finger Bass, Muted Electric Guitar, Alto Sax, Vibraphone and Warm Pad. Gate
extents were 480, 2,400, 9,600 and 48,000 frames; longer requests used `N+R+1`
with R=280 or 4,800. The capture has 376 percussion and 48 melodic conditions.
All 424 same-argument short/long repeat checks were exact and deterministic.

Prefix comparison is **before** the Sequence envelope: each short source's N
Q4.28 samples are compared with the first N samples of the independently
generated extended source. Exact matches were:

| Source | Gate | R=280 | R=4,800 |
|---|---:|---:|---:|
| Percussion (47 presets) | 480 | 15/47 | 15/47 |
| Percussion | 2,400 | 29/47 | 29/47 |
| Percussion | 9,600 | 33/47 | 33/47 |
| Percussion | 48,000 | 40/47 | 40/47 |
| GM Instrument (6 presets) | each Gate | 4/6 | 4/6 |

Across all 376 percussion conditions, 234 prefixes matched exactly; 34 of 47
percussion IDs had at least one differing prefix. The 13 IDs whose prefix was
exact in every tested Gate/Release pair are Side Stick, Closed Hi-Hat, Pedal
Hi-Hat, Open Hi-Hat, Cowbell, High/Low Agogo, Maracas, Claves, Hi/Low Wood
Block, Mute Triangle and Open Triangle. Among the six Instruments, Electric
Piano 1, Finger Bass, Muted Guitar and Vibraphone matched in all cases; Alto
Sax and Warm Pad showed at least one difference.

Some maximum absolute raw Q4.28 prefix differences approach one full-scale
integer-unit normalized difference in short gates. The source generators take
requested `frames` as an input; modal normalization, decay construction, or
fixed-seed noise windows can therefore depend on total requested length. These
differences are not automatically bugs and no exact prefix-preservation
contract is documented. They do mean the proposed extended generation can
change pre-Gate source samples for some presets. AI6b.2b must explicitly
verify and document the output behavior; it must not claim universal source
prefix invariance.

`GmPercussionId::render` produces exactly the requested number of mono frames.
The implementations use deterministic preset-specific generation; the source
path does not use host entropy. Fixed-seed noise is deterministic for the same
arguments, but its window may change with requested extent. The raw result CSV
contains per-preset hashes, prefix-difference counts/maxima, end samples and
repeat checks. It is a technical API survey, not an assertion that the raw
source's last nonzero value is audible after Note envelope, mixing and PCM
conversion.

## Source reuse, Render identity and ownership

The render-local bounded `GmSourceCache` is keyed by exact source inputs:

- Melodic: program number, exact frequency bits, exact velocity bits, source
  frames, sample rate.
- Percussion: GM note number, exact velocity bits, source frames, sample rate.

It stores `Arc<PositionedAudio>` and is scoped to one render request. The Voice
envelope is applied after source evaluation; sharing a raw GM source therefore
does not share the per-Note envelope result. AI6b.2b should derive the key from
the actual extended generation frames. No Gate/Attack/Release fields are needed
in the *raw source* key if all generator inputs including frames already match;
different envelope curves must still be evaluated per Note. Cases where
different `(G,R)` pairs produce the same generated source inputs may share only
that raw source. Changed generated frames must miss. Preserve the existing
runtime graph Render Key contract and do not add these fields to it as a side
effect of the change.

Validation and Resource planning precede generation/cache use. Validation-only
uses extent checks and does not generate or insert audio. An Envelope extension
must not make an invalid input valid by hitting a cache first.

## Resource effects

Existing default limits include 1,024 expanded Notes, 8,000,000 output frames,
16,000,000 renderer-output frames sum, 16,000,000 cumulative Voice Graph
node-frames, 16,000,000 intermediate channel-frames and 64 simultaneous Gate
voices. `large` raises configured work limits but remains finite. The current
`limits --profile large --json` output is authoritative for the exact baseline
values.

The following are formulas/estimates, not measured heap allocations:

- `expanded_notes`: unchanged by a renderer-wide envelope.
- per-Note Voice graph work: add `R+1` frames for each Voice Graph node and
  expanded Note; add checked multiplication/addition to cumulative estimates.
- `renderer_output_frames_sum`: increases only when the furthest tail extends
  that renderer's logical Sequence end.
- composition `output_frames` and `intermediate_channel_frames`: increase when
  a downstream node's planned span grows. Channel count multiplies intermediate
  Channel Frames; do not equate this planning value with RSS.
- GM Source Cache logical Q4.28 payload: a mono source's logical payload grows
  by `4*(R+1)` bytes per unique `(program/note, frequency if melodic, velocity,
  source frames, sample rate)` entry. R=280 adds 1,124 bytes; R=4,800 adds
  19,204 bytes per unique condition. Actual allocator/Arc/container overhead is
  additional. Existing source-cache caps remain 256 entries, 16 MiB logical
  payload total and 4 MiB per entry.
- Release extents overlap later Notes according to their scheduled endpoints;
  existing polyphony accounting includes rendered tails. A longer tail can
  increase peak overlap and hit a Resource limit even when Note count is
  unchanged.

No current limit is changed by this design. Short percussion Notes with a
uniform R may have modest per-entry payload but add `(R+1)*node_count*note_count`
planned graph work. Long cymbal releases have a correspondingly larger tail,
intermediate span, overlap and unique source payload. A future implementation
must retain checked arithmetic and fail normally on Resource overflow.

## Design options for AI6b.2b

| Option | Effect and compatibility | Resource/identity | Assessment |
|---|---|---|---|
| A. Extend gate-following GM Percussion source to Voice extent when a paired envelope exists | Gives the same explicit per-Note fade curve and endpoint already used by GM Instrument. Envelope-free percussion remains unchanged. Source Prefix is not universally invariant, so this is a deliberate behavior for previously rejected Projects. | Counts `G+R+1`; key must use that actual source extent; bounded cache behavior remains. | **Recommended**, narrowly. Retain all strict checks and add explicit regression coverage. |
| B. Generate only G frames and zero-pad release | Adds no natural decay; a nonzero Gate endpoint is still followed by silence and can remain discontinuous. | Understates useful source work and may allocate silence; would still require correct `G+R+1` Voice accounting. | Reject as an envelope implementation. |
| C. Add percussion-specific natural release/one-shot behavior | Could better reflect one-shot instruments but requires preset semantics and likely per-preset state/decay decisions. It is not equivalent to the existing linear explicit release. | New source behavior/version and potentially new cache identity; may change existing outputs if applied implicitly. | Defer as a separate product/audio-design decision. |
| D. Keep rejection and improve Diagnostic only | Preserves current outputs/contracts and explains the incompatibility. | No new cost or key impact. | Safe fallback, but leaves a symmetric explicit envelope unavailable for percussion. |

Option A should be considered exact and deterministic for identical complete
generator inputs, not an invariant across different `frames` inputs. If the
product requires a user's pre-Gate samples to be immutable when changing R,
then A does not satisfy that stronger requirement for all current presets; a
stable source-generation/one-shot model would need separate design and review.

## Note-level Release Override

Do not add a Note field as part of AI6b.2b. Current Attack/Release lives on a
Sequence Renderer/Voice configuration, and the T02 workaround split renderers
from 6 to 10 while keeping 1,186 Notes. A Note override could reduce graph
duplication, but creates unresolved semantics across shared Sequence
definitions and repeated Instances: does editing one Note definition change
every occurrence, or can one occurrence override it? It also needs a precedence
rule against renderer defaults, Attack/Release pair inheritance, units,
reader/schema validation, Semantic Edit support, preflight and cache identity.

If needed, schedule a conditional independent design stage after the narrow
percussion extent correction (suggested: **AI6b.2d Note-Level Envelope Override
Design**, conditional on authoring evidence). Use integer frame counts to match
the current runtime contract unless a separate tempo/sample-rate-aware time
model is intentionally designed. Do not conflate that question with the Source
frame fix.

## Note-ending concepts

- **Hard Gate:** source ends at Gate; no automatic fade or release.
- **Explicit Attack/Release envelope:** current linear per-Voice gain curve,
  only when configured; has a zero endpoint and increases frame extent.
- **Optional short Fade:** a possible generic endpoint smoothing feature, not
  equivalent to a natural instrument decay; it would need opt-in compatibility
  and resource/identity design.
- **One-shot:** render a defined finite source event; GM Percussion presets
  already have preset-specific generated decay characteristics, but their
  requested output length participates in generation.
- **Natural Release:** a source's own decay after excitation/note-off. The
  current GM Percussion API is a finite-frame generator, not a separate
  note-off/natural-release interface. The Sample Renderer has its own range,
  loop and placement semantics and is not made envelope-equivalent by padding.
- **Effect tail:** Delay/Reverb/FDN processing after Voice/Sequence mixing;
  distinct from a Voice release. `audio_pad` changes the applicable graph/time
  extent according to its current operation contract; it does not repair a
  discontinuity inside a Voice.

## AI6b.2b regression plan

1. GM Percussion with paired A/R succeeds only with Gate-following source
   frames; both Envelope-free example and canonical render remain identical.
2. Existing GM Instrument and Sine envelope/no-envelope outputs remain exact.
3. For A/R, verify `G+R+1`, zero start and endpoint, Gate unity when
   `A<G`, Attack=Gate, short Gate, overlapping and duplicate Notes, and Release
   tails extending beyond Sequence end.
4. Reject one-sided, zero, attack-over-Gate, overflow, unrelated literal or
   mismatched frame bindings; keep diagnostic stage and Resource limits sound.
5. Validate-only performs checks without generating/caching GM Source.
6. Compare cache enabled/disabled and source reuse for same frames, different
   Gate/same R, same Gate/different R, equal `G+R+1` from different pairs,
   different Attack, envelope/no-envelope, different Percussion IDs and
   repeated identical conditions. Check source sharing separately from
   per-Note envelope output.
7. Test Resource boundary behavior, simultaneous tails, and Full/Preview/Exact
   Range consistency. Include Node Output and multi-output paths where the
   envelope-bearing renderer participates.
8. Do not pin a universal source-prefix equality expectation across frame
   lengths. Keep the 47-preset survey as characterization; only assert the
   documented exact-input repeatability contract.

AI6b.2c remains responsible for broader integration, examples and workflow
guidance. AI6b.2b implemented the bounded source extent expansion without
altering the GM synthesizer algorithms. The AI6b.2a baseline and rejection
matrix remain historical evidence; they were not overwritten.
