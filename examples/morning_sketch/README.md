# Morning Sketch

This is a small integrated Project Format example and a future fixture for
Project loading and Runtime lowering. It is a design-stage Project document;
the current Functone code does not load or render this complete Project.
Project Format v1 remains in the design and implementation-preparation stage;
its compatibility policy is documented, but no version parser or Migration
operation is implemented and the v1 compatibility guarantee has not begun.

## Project outline

The project uses a 48,000 Hz sample rate, an explicit 12-division equal
tuning, and a piecewise constant tempo map. The first 16 beats run at 120 BPM
and the remaining 16 beats at 100 BPM. The piece is 32 quarter-note beats,
equivalent to eight bars of 4/4 for this composition. Meter is explanatory
only; the Project has no meter field or Meter Map. Degrees 69 and 440 Hz are
paired as the reference for this tuning. Those Degree numbers happen to line
up with MIDI note numbers in this example; Project Degrees are not generally
MIDI note numbers.

The sequence hierarchy reuses four-bar phrases for melody and bass, and
one-bar patterns repeated eight times for kick and snare. Melody and bass
phrases each have one instance transposed by five degrees. The stored data
contains 16 Note Events: 8 melody, 4 bass, 2 kick and 2 snare. Expansion
produces 32 melody, 16 bass, 16 kick and 16 snare events, 80 total. Expanded
events are not written back to `project.json`.

The four Graph Definitions are `melody_voice`, `bass_voice`, `drum_voice` and
`song`. The first uses Controlled Sine, passing frequency, amplitude and
duration through the specified note bindings, then applies the Voice-local
`note_gate` through Control Gain. Its abrupt gate edges can produce clicks;
there is no implicit ADSR. The bass uses static Sine, with gate frame count
used as its generated voice length. The reusable drum graph uses
`asset_sampler`; it ignores pitch and receives an explicit fixed 10,000-frame
output length. Drum Note Events still carry the required 440 Hz Hertz pitch,
which is unused and does not change sampler playback rate.

The song graph combines four mono renderers in the documented 2-by-4 Mix
Matrix order (melody, bass, kick, snare), applies a low-pass Biquad and a
Compressor, then applies a beat-based Control Curve as Master Gain. Peak and
stereo loudness Analysis operate on the graph's internal master signal, not
on the eventual quantized WAV file.

## Tuning and time

The `edo12` tuning explicitly stores 440 Hz at Degree 69, a `2/1` period ratio
and 12 divisions. The `main` Tempo Map stores 120 BPM before its change at
beat 16, then 100 BPM. No calculated frequency table or converted song-end
position is stored in the Project.

Expected beat-to-time conversion at 48 kHz:

| Beat | Seconds | Frame |
| ---: | ---: | ---: |
| 0 | 0 | 0 |
| 2 | 1 | 48,000 |
| 8 | 4 | 192,000 |
| 16 | 8 | 384,000 |
| 24 | 12.8 | 614,400 |
| 28 | 15.2 | 729,600 |
| 32 | 17.6 | 844,800 |

The automation Curve references `main` explicitly. Per the current Control
Curve design, its beat control points are converted to frame positions before
Curve interpolation, so linear segments are linear in frames/absolute time,
not in beat coordinates.

## Assets

Both WAV files are small synthetic test signals generated locally with
Python's standard-library `wave` and `struct` modules; they are not recordings
or third-party materials and require no external license. `kick.wav` is a
damped falling-pitch sinusoid with a short transient at 48 kHz. `snare.wav`
combines a decaying tone with pseudo-random noise from a fixed seed at
44.1 kHz. Both are mono PCM16. Their SHA-256 hashes in `project.json` are
computed over the complete file bytes. The generator was a one-off aid and is
not a Project serializer or a maintained tool.

| Asset | Sample rate | Channels | Encoding | Frames | SHA-256 |
| --- | ---: | ---: | --- | ---: | --- |
| `kick` | 48,000 Hz | 1 | PCM16 | 8,640 | `fad4ebc6683e2bcd57edfee9cca84961ec0f41af03435a4e1912175468d36d16` |
| `snare` | 44,100 Hz | 1 | PCM16 | 7,056 | `d0e694fde72cbc91ec585ec312537db03b0dffa13892085dc34d281f7755ba2d` |

The kick is used through `asset_sampler` at a 48 kHz source rate. The snare
uses its own 44.1 kHz source rate and the Project's 48 kHz output rate. This
is the explicit sampler path; the example does not send a 44.1 kHz signal
through ordinary `audio_source` into the Project-rate graph.

## Outputs

The `performance` Target requests nine outputs from one `song` Graph Instance:

- `master` (PCM24 WAV) and `distribution` (PCM16 WAV) both use the same
  Master Audio output and differ only in export settings.
- `melody`, `bass`, `kick` and `snare` are mono PCM24 WAV stems. Each uses an
  explicit range from frame 0 through beat 32, which resolves to 844,800
  frames; samples outside the rendered signal are silence in the exported
  range.
- `automation` is Control JSON; `peaks` and `loudness` are Analysis JSON.

With filenames omitted, the specified naming rule derives
`performance.master.wav`, `performance.distribution.wav`,
`performance.melody.wav`, `performance.bass.wav`, `performance.kick.wav`,
`performance.snare.wav`, `performance.automation.json`,
`performance.peaks.json` and `performance.loudness.json`. No rendered
artifacts are included in this repository. The actual Master Audio extent
depends on Sequence Renderer and downstream Runtime extent semantics; it is
not asserted here as a measured 844,800-frame result. The explicit stem
export range is expected to be 844,800 frames by definition.

## Static checks performed

The following checks were run for this fixture:

- Parsed `project.json` as JSON and checked duplicate object keys.
- Checked the Project root, logical-ID syntax, referenced graph/sequence/
  asset/tuning/tempo-map IDs, note/instance IDs, and sequence-reference
  cycles.
- Expanded the specified hierarchy and counted 80 Note Events.
- Evaluated the tempo map with exact rational arithmetic and confirmed the
  table above, including frame 384,000 at beat 16 and frame 844,800 at beat
  32.
- Checked Mix Matrix dimensions, output port references, Target export kinds,
  derived filenames, output-name collisions, and no collision between the
  derived artifact filenames and Asset basenames. Physical output-path
  collisions remain host-side because the output directory is not stored in
  Project data.
- Confirmed both Asset files exist, their SHA-256 values match, and their WAV
  headers report the sample rate, mono channel count and PCM16 format listed
  above.
- Checked that the JSON is UTF-8 without a BOM, uses LF, ends with a newline,
  and has two-space indentation.

These are one-off static checks, not a Project Validator, JSON Schema, or
runtime integration test. The Project has not been loaded, lowered or rendered
by Functone. Native/WASM canonical round trips, Voice binding execution,
sampler lowering, audio extents, multi-output session sharing, DSP cache
behavior, WAV encoding/metadata, Control JSON and Analysis JSON remain future
integration tests.

The Schema policy is now Draft 2020-12, generated from the future Rust Project
Data Model and Operation Catalog as `schemas/project-v1.schema.json`. That
file and its generator do not exist yet; this Project intentionally has no
`$schema` member.

## Known limits and future checks

This fixture deliberately stays within the current catalog. It does not
introduce Control arithmetic, ADSR, pitchless Trigger Events, dynamic sampler
playback-rate calculation, `match_port` export ranges or any other proposed
operation. The required Hertz pitch on drums and repeated Literal bindings
show current format verbosity rather than a new shorthand.

The known integration questions are the current Sequence API's mandatory
Tempo Map/Tuning inputs versus the Project rule that Tuning is unnecessary for
Hertz-only notes, and exact single-rounding composition of Placement with
performance time. Those require Project-layer lowering/API work; this sample
does not redefine existing APIs. Runtime extent for the Master export,
asset-sampler lowering and full Target multi-output evaluation also need
implementation-level integration checks. Pure DSP results are not promised
to match bit-for-bit across execution environments.
