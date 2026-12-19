# MIDI interchange (M4.6)

`functone-seq::midi` converts Standard MIDI File byte slices at the boundary;
the core has no MIDI types or file access. Import accepts Format 0 and 1 with
positive metrical PPQ, bounded to two million parsed events. Format 2, SMPTE,
invalid/zero PPQ, malformed chunks, unmatched Note On/Off, and tick overflow
return errors. The parser is midly 0.5.3, configured without default features
and with only `std`; its Unlicense is permissive and compatible with this
MIT-licensed project. Cargo.lock fixes the selected version.

Delta times are accumulated per track with checked u64 arithmetic. Absolute
ticks become the exact rational beat `tick / PPQ`. Notes pair FIFO within each
track/channel/key, keeping tracks and channels separate. Velocity zero on a
Note On closes a note. Velocity maps to `v/127` linear amplitude. Note Off
velocity, channel, key, and source track are retained as provenance. An
unmatched event is an error rather than silently discarded. The default pitch
map is MIDI 69 = 440 Hz with 12-TET; `ImportOptions` allows another reference
note and positive reference frequency.

Tempo defaults to 120 BPM. SMF tempo is microseconds per quarter note and
maps exactly to BPM `60,000,000 / us`. Tempo conflicts at one beat are sorted
by track number and event order; the last event wins. A tick-zero tempo is
the base tempo; later tempos form the existing piecewise-constant `TempoMap`.
No meter-dependent core time is introduced.

Export uses deterministic Format 1 with a conductor track. `ExportOptions`
accepts a requested PPQ or chooses the LCM of reduced beat denominators, up
to 32767. Exact beat-to-tick conversion is the default. If explicitly enabled,
non-integral positions use nearest-even rounding of each absolute position;
every changed beat is listed in `MidiLoss::Timing`. Negative positions fail.
The current exporter rejects a note whose quantized gate becomes zero. At one
tick, Note Off sorts before Note On. Delta times are checked against SMF's
28-bit limit. Tempo values round to the nearest integer microsecond and the
error is reported. Pitch approximation must be explicitly enabled; it uses
nearest equal-tempered A440 MIDI note and reports signed cents error. Velocity
is nearest-even `amplitude * 127`, clamped to 0..127 and its linear error is
reported when approximation is enabled. Strict mode rejects losses.

MIDI Note Off represents Gate Duration. It cannot preserve Note Duration
separately, release tails / render duration, arbitrary Hz without explicit
pitch approximation, or arbitrary Control signals. Diagnostics identify
unsupported Program Change, Pitch Bend, Control Change, pressure, and SysEx
with track and absolute tick. Such events do not choose instruments or alter
the imported notes through the legacy API. Full byte-for-byte round trips are
not promised.

The additive `import_smf_with_programs` and
`import_smf_with_programs_and_options` APIs retain the existing `MidiSong` and
`import_smf` interfaces while also exposing Program Change track/tick/event
order and the Program active at each Note On. Format 1 uses channel-wide
Program state across tracks, with same-tick ordering by track index and then
track-local event order. The Early CLI applies this data only when
`project import-midi --gm` is selected: MIDI Programs 0–127 map to GM Programs
1–128, and MIDI Channel 10 maps to the existing GM percussion voice for note
numbers 35–81. Without `--gm`, the previous piano-default Project conversion
and diagnostics are retained. See [MIDI import to an Early CLI Project](MIDI_IMPORT.md)
for command usage and diagnostics.

## Limitations and implementation choices

The lower-level public export model is `MidiSong`/`MidiNote`, retaining note
provenance from import. Format 1 output has a tempo conductor track plus one
track per supplied sequence track. The additive
`export_smf_with_track_programs` API can add one static zero-based GM Program
Change per note track; the Early CLI uses it for renderer Programs. Explicit
arbitrary tuning-to-MIDI pitch encoding is not implicit: the CLI uses the
existing Project Tuning plan, then exact A440 equal-tempered mapping or
opted-in nearest-note approximation. Tempo-map entries are encoded as SMF
24-bit microseconds per quarter and approximation is reported. Time
Signature, Key Signature, controller reconstruction, pitch bend, MPE and
SysEx round trips are not implemented.

The example `cargo run -p functone-seq --example m4_6_midi -- OUT [INPUT.mid]`
creates a four-note demo when no input is given; otherwise it imports INPUT.
It writes `roundtrip.mid`, `notes.tsv`, and `rendered.wav` (PCM24). MIDI
generation/import and audio rendering are deliberately separate operations.

The Early CLI's `functone project export-midi` applies the same bounded
Sequence expansion and Tempo Map/Tuning planning used for rendering, then
delegates SMF serialization to `functone-seq::midi`. See the [Project MIDI
export guide](MIDI_EXPORT.md) for strict/loss opt-ins, GM channel mapping,
FIFO re-import safety checks, and Project features that MIDI cannot represent.
