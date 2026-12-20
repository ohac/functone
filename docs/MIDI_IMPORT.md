# MIDI import to an Early CLI Project

`functone project import-midi` converts an SMF Format 0 or 1 file with PPQ
timing into a Project Format v1 document that the current Early CLI can
validate and render. It reuses the `functone-seq::midi` parser and retains the
existing `import_smf` API. The additive `import_smf_with_programs` API exposes
ordered Program Change and Note On resolution details for GM mapping; no
separate MIDI parser is introduced. `--sustain` uses the same detailed parser
to retain physical Note Off positions and ordered CC64 events.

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
Control Change, Pitch Bend, pressure, SysEx and other diagnosed events are
also reported to stderr and omitted. Track names are not currently retained;
generated renderer IDs identify the zero-based track and channel.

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
Pitch Bend, pressure, SysEx, and unsupported events continue to use MIDI
diagnostics and are not applied. All Sound Off, Reset All Controllers, and All
Notes Off remain unsupported and are diagnosed separately from applied CC64.
When `--sustain` is enabled, a nonzero MIDI Port is rejected because channel
state cannot safely be shared across ports. If the file ends with the pedal on
and one or more released Notes still waiting for pedal-off, import is rejected
instead of inventing an endpoint. Track names,
bank/kit selection, controller automation, pitch bend, meter-aware bar
metadata, SMPTE-timed files, and realtime MIDI are not imported. Unsupported
SMF format/division and malformed or unmatched note events are rejected by
the existing MIDI importer. Generated Projects pass the normal Early CLI
structural, semantic and Resource Preflight checks before output creation.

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
