# MIDI import to an Early CLI Project

`functone project import-midi` converts an SMF Format 0 or 1 file with PPQ
timing into a Project Format v1 document that the current Early CLI can
validate and render. It reuses the `functone-seq::midi` parser and retains the
existing `import_smf` API. The additive `import_smf_with_programs` API exposes
ordered Program Change and Note On resolution details for GM mapping; no
separate MIDI parser is introduced.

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

Bank Select (Control Change 0/32), other Control Changes including Sustain
Pedal, Pitch Bend, pressure, SysEx, and unsupported events continue to use the
existing MIDI diagnostics and are not applied. MIDI Port metadata for a
nonzero port is diagnosed; import assumes one MIDI Port. Track names,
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
