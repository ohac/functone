# MIDI import to an Early CLI Project

`functone project import-midi` converts an SMF Format 0 or 1 file with PPQ
timing into a Project Format v1 document that the current Early CLI can
validate and render. The converter reuses `functone-seq::midi::import_smf`;
it does not introduce a separate MIDI parser.

```sh
functone project import-midi song.mid -o song.json
functone validate song.json
functone render song.json -o song.wav --stats
functone info song.wav --stats
```

The sample rate defaults to 48 kHz. `--sample-rate HZ` selects another rate,
and `--profile standard|large|native_authoring` chooses the existing Resource
Profile used to validate the generated Project before it is written. Output
files are never overwritten. With no `-o`, the output is the input path with
the `.functone.json` extension.

Every non-empty MIDI track/channel pair becomes its own Sequence and
Sequence Renderer. MIDI note start, duration and gate, key and velocity are
mapped to rational beats, 12-TET degrees and normalized Note amplitude. The
imported rational Tempo Map is retained. Each renderer has a separate Voice
Graph. Its `graphs.voice_track_N_channel_N.nodes.tone.parameters.program_number`
defaults to GM program 1 (Acoustic Grand Piano) and can be changed independently
in the generated JSON. The output Mix Matrix centers and sums the mono parts;
it does not apply automatic gain normalization. MIDI Program Change is
reported as an unsupported event and is not applied automatically.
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

The import covers note events and tempo only. It does not implement MIDI
automation, sustain pedal, arbitrary controller mapping, pitch bend, MIDI
program selection, meter-aware bar metadata, SMPTE-timed files, or realtime
MIDI. Unsupported SMF format/division and malformed or unmatched note events
are rejected by the existing MIDI importer. Generated Projects still pass
the normal Early CLI structural, semantic and Resource Preflight checks.
