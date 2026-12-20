# MIDI import to an Early CLI Project

`functone project import-midi` converts an SMF Format 0 or 1 file with PPQ
timing into a Project Format v1 document that the current Early CLI can
validate and render. It reuses the `functone-seq::midi` parser and retains the
existing `import_smf` API. The additive `import_smf_with_programs` API exposes
ordered Program Change and Note On resolution details for GM mapping; no
separate MIDI parser is introduced. Opt-in `--sustain`, `--pitch-bend` and
`--expression` reuse additive detailed imports that retain physical Note Off
positions, ordered CC64 controls, raw Pitch Bend values and CC7/CC11 events.

```sh
functone project import-midi song.mid -o song.json
functone validate song.json
functone render song.json -o song.wav --stats
functone info song.wav --stats
```

For General MIDI Program Change and Channel 10 percussion mapping, opt in with
the **--gm** option:

```sh
functone project import-midi song.mid --gm -o mapped.json --json
functone validate mapped.json
functone render mapped.json -o mapped.wav --stats
```

The public [`sustain_format0.mid`](../examples/midi/sustain_format0.mid) and
[`sustain_format1.mid`](../examples/midi/sustain_format1.mid) fixtures cover
Format 0 and 1, threshold values, repeated same-key Notes, cross-track
channel-state ordering, Program Changes, tempo changes, percussion exclusion,
and unsupported controller diagnostics. Try the Format 1 example in a fresh
directory:

```sh
functone project import-midi \
  examples/midi/sustain_format1.mid --gm --sustain -o sustained.json --json
functone validate sustained.json
functone render sustained.json -o sustained.wav --stats
```

CC64 Sustain Pedal handling is an independent opt-in and can be used with or
without `--gm`:

```sh
functone project import-midi song.mid --sustain -o sustained.json --json
functone project import-midi song.mid --gm --sustain -o mapped-sustained.json --json
```

Values 64–127 turn a channel's pedal on; values 0–63 turn it off. Each
channel starts off. In Format 1, channel state is shared across tracks and
events at the same absolute tick are processed by track index, then
track-local event order. A Note Off while the pedal is on is held until the
next pedal-off event. Pedal-off only closes Notes whose physical Note Off has
already occurred; keys still held continue to their physical Note Off. The
existing FIFO pairing for overlapping same-key Notes and the Program selected
at each Note On are retained. With `--gm`, Channel 10 percussion is not held by
CC64.

The Project stores only the resulting longer Note duration and gate. It does
not retain the physical Note Off and pedal-held endpoint as separate data.
This is duration-based voice extension using existing GM playback; it does not
model damper mechanics, sympathetic resonance, or half-pedaling. A sustain
summary is added to `--json` only when `--sustain` is supplied:
`sustain_applied` and `sustain_extended_notes` count Notes whose endpoint was
actually moved later. Identical MIDI and options produce identical JSON, and
the generated Project still passes the standard Validation and Resource
Preflight before it is published.

## MIDI Channel Volume and Expression import

Opt in to CC7 Channel Volume and CC11 Expression with `--expression`. The
option is independent of GM mapping, Sustain and Pitch Bend:

```sh
functone project import-midi examples/midi/expression_format1.mid \
  --gm --sustain --pitch-bend --expression -o expressed.json --json
functone validate expressed.json
functone render expressed.json -o expressed.wav --stats
```

Each channel starts with CC7=127 and CC11=127. At each relevant event, the
linear Voice multiplier is `(CC7 / 127) * (CC11 / 127)`. This is Functone's
import convention; it does not model the nonlinear Volume response of a
particular MIDI synthesizer. Values are applied as a Note-local
`amplitude_curve` after Note onset, so authored Note amplitude, GM Velocity,
and source parameters remain unchanged. Gain zero is valid. The curve is
omitted when the effective gain stays at unity for the entire Note. Channel
10 percussion is included when GM mapping is enabled.

Format 1 shares channel state across tracks. Events are ordered by absolute
Tick, track index, and track-local event order. State already active at Note
On is used, overlapping Notes each receive their own curve, and `--sustain`
extends the period during which later controller changes can affect a Note.
Controller Tick positions are converted through the imported Tempo Map to
Frames, then represented as rational positions relative to the expanded Note
Gate. Updates quantized to the same Frame collapse to the final state in MIDI
event order and are counted in `expression_collapsed_frame_events`; unchanged
gain points are removed. Curves start at `0/1`, use Step interpolation, and
are limited to 256 points per Note. `--json` reports `expression_applied`,
`expression_curved_notes`, and `expression_collapsed_frame_events`.

The importer does not apply the 14-bit LSB controllers CC39 and CC43. Reset
All Controllers and other unsupported stateful controllers remain explicit
diagnostics rather than being treated as applied. Nonzero MIDI Port metadata
is rejected for expression import because channel state cannot safely be
shared across ports. The generated curve records effective gain only; it
does not preserve original CC7 and CC11 event streams as separate Project
events. MIDI Export retains its existing information-loss diagnostic for
Amplitude Curves.

Public fixtures cover Format 0, Format 1 cross-track state and Sustain:
[`expression_format0.mid`](../examples/midi/expression_format0.mid),
[`expression_format1.mid`](../examples/midi/expression_format1.mid), and
[`expression_sustain_format1.mid`](../examples/midi/expression_sustain_format1.mid).

Projects created by the Early CLI can also be exported back to Standard MIDI
Format. The exporter reuses the same Sequence expansion, Tempo Map, and
Tuning planning; see the [Project MIDI export guide](MIDI_EXPORT.md) for
supported mappings and explicit opt-ins for lossy conversion.

The default command intentionally retains MP6a's mapping and diagnostics:
every part uses Acoustic Grand Piano and Program Change remains a diagnostic.
With **--gm**, MIDI Programs 0–127 map to Functone GM Instrument Programs
1–128. The JSON summary keeps its existing parts and notes counts and adds
part_assignments, including renderer ID, track, channel, instrument kind,
MIDI/GM Program numbers, and note count. Program state starts at MIDI Program
0 and is sampled at each Note On. In Format 1, channel state is shared across
tracks; events at the same absolute tick are ordered by track index and then
track-local event order. A sounding note keeps the Program selected when it
began. Repeated same-key Note On/Off pairing remains FIFO within each track
and channel.

The sample rate defaults to 48 kHz. `--sample-rate HZ` selects another rate,
and `--profile standard|large|native_authoring` chooses the existing Resource
Profile used to validate the generated Project before it is written. Output
files are never overwritten. With no `-o`, the output is the input path with
the `.functone.json` extension.

Without `--gm`, every non-empty MIDI track/channel pair becomes its own
Sequence and Sequence Renderer, retaining MP6a behavior. With `--gm`, melodic
Notes are split into track/channel/Program groups. MIDI note start, duration
and gate, key and velocity are mapped to rational beats, 12-TET degrees and
normalized Note amplitude. The imported rational Tempo Map is retained. Each
part has its own Voice Graph. In default mode its
`graphs.voice_track_N_channel_N.nodes.tone.parameters.program_number` defaults
to GM program 1 (Acoustic Grand Piano) and can be changed independently in the
generated JSON. The output Mix Matrix centers and sums the mono parts; it does
not apply automatic gain normalization. Without `--gm`, MIDI Program Change
is reported as an unsupported event and is not applied automatically.
Control Change, Pitch Bend (unless `--pitch-bend` is enabled), pressure, SysEx
and other diagnosed events are also reported to stderr and omitted; CC64,
CC7, and CC11 are applied only when their respective opt-in is enabled. Track
names are not currently retained; generated renderer IDs identify the
zero-based track and channel.

The example file [`examples/midi/format1_tempo_channels.mid`](../examples/midi/format1_tempo_channels.mid)
contains two note tracks, multiple channels, a chord, repeated overlapping
same-key notes, a tempo change, velocity differences and unsupported channel
events. Try it in a fresh directory:

```sh
mkdir -p /tmp/functone-midi-example
cp examples/midi/format1_tempo_channels.mid /tmp/functone-midi-example/song.mid
cd /tmp/functone-midi-example
functone project import-midi song.mid -o imported.json --json
functone validate imported.json
functone render imported.json -o imported.wav --stats
functone info imported.wav --stats
```

The generated JSON is deterministic for identical MIDI bytes and options.
Keep the source MIDI and generated Project together when you want to import
again; edit `program_number` per renderer after import if different GM
instruments are desired. Re-importing always creates a new output file and
does not replace an existing Project.

With **--gm**, MIDI Channel 10 (internal channel 9) uses the existing GM
percussion voice and gm_percussion_note_number Note Field. Drum note numbers
outside 35–81 are diagnosed and rejected before a Project is written. Program
Change on Channel 10 does not select a kit; the drum key selects the sound.
Melodic renderer IDs include their one-based GM Program, and each melodic
part has its own editable Voice Graph program_number.

Bank Select (Control Change 0/32), Control Changes other than an applied CC64,
CC7/CC11, or opted-in Pitch Bend, pressure, SysEx, and unsupported events
continue to use MIDI diagnostics and are not applied. All Sound Off, Reset All
Controllers, and All Notes Off remain unsupported and are diagnosed separately
from applied CC64. When `--sustain`, `--pitch-bend`, or `--expression` is
enabled, a nonzero MIDI Port is rejected because channel state cannot safely
be shared across ports. If the file ends with the pedal on and one or more
released Notes still waiting for pedal-off, import is rejected instead of
inventing an endpoint. Track names,
bank/kit selection, controller automation other than the documented CC64,
CC7/CC11, and Pitch Bend opt-ins, meter-aware bar
metadata, SMPTE-timed files, and realtime MIDI are not imported. Unsupported
SMF format/division and malformed or unmatched note events are rejected by
the existing MIDI importer. Generated Projects pass the normal Early CLI
structural, semantic and Resource Preflight checks before output creation.

## Pitch Bend import

Pitch Bend import is opt-in and composes with GM mapping and CC64 Sustain:

```sh
functone project import-midi song.mid --gm --sustain --pitch-bend \
  -o bent.json --json
functone validate bent.json
functone render bent.json -o bent.wav --stats
```

The additive detailed MIDI API retains each bend's 14-bit value, channel,
absolute tick, track and event order. Format 1 shares channel bend state across
tracks using `(tick, track, event order)`, including the state already active
before Note On. Every Note on that channel receives the same event stream; a
Sustain-extended Note continues to collect bends through its pedal-off
endpoint. Same-frame bend events are collapsed in that ordering and the last
value wins. Unchanged values are omitted. A center-only Note receives no
`pitch_curve`.

The raw MIDI range 0..=16383 is centered at 8192. Values 0..=8192 map
linearly to -1..=0 and 8192..=16383 map to 0..=+1, so both endpoints are
exactly -1 and +1. This normalized value is scaled to a fixed ±2 semitones and
converted to a frequency ratio with `2^(semitones/12)`. RPN 0,0 Data Entry or
increment/decrement that changes Pitch Bend Sensitivity is rejected because
this import mode does not interpret a file-specific bend range.

Converted bends are `pitch_curve` points using `step` interpolation. MIDI
ticks are mapped through the imported Tempo Map to absolute sample frames;
the frame offset from Note start is divided by the expanded Gate Frame count
to produce the rational `at_gate_fraction`. This preserves tempo changes
inside a Note. If distinct bend values quantize to one frame, the final event
in MIDI ordering represents that frame. The existing 256-point limit,
ties-to-even fraction mapping, frame collision checks and Nyquist validation
remain active. The last bend value is held during Release.

Only GM Program 39 (Synth Bass 1) currently accepts variable-frequency
Notes. A Note requiring Pitch Bend on another GM Program, including the
default Piano, is rejected before Project publication with its program and
Note identified. Pitch Bend on GM Channel 10 percussion is ignored with a
warning. Nonzero MIDI Port metadata is rejected for stateful bend import.
Other controllers remain diagnostics. The fixed ±2 semitone assumption does
not model RPN-configured sensitivity.

Public fixtures cover Format 0, Format 1 cross-track channel state, and
Pitch Bend combined with Sustain:
[`pitch_bend_format0_gm39.mid`](../examples/midi/pitch_bend_format0_gm39.mid),
[`pitch_bend_format1_gm39.mid`](../examples/midi/pitch_bend_format1_gm39.mid),
and
[`pitch_bend_sustain_format1_gm39.mid`](../examples/midi/pitch_bend_sustain_format1_gm39.mid).
Use a fresh output directory because import never overwrites an existing file.

The runnable
[program_mapping_and_drums.mid](../examples/midi/program_mapping_and_drums.mid)
fixture demonstrates Format 1 Program Changes, same-tick ordering across
tracks, Programs 0/29/127, and Channel 10 notes 35/81:

```sh
functone project import-midi \
  examples/midi/program_mapping_and_drums.mid --gm -o mapped.json --json
functone validate mapped.json
functone render mapped.json -o mapped.wav --stats
```
