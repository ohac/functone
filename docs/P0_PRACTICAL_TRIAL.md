# P0 — Practical Music Production Trial

## Result

The Nix CLI rendered an original 16-bar AABA jazz study from Project Format v1
to PCM24 Stereo WAV. The requested 32-bar version was attempted first, then
shortened because the existing aggregate Voice Graph node-frame limit rejected
it. No Production code, DSP implementation, Project Format, dependency, or flake
configuration was changed for this trial.

Fixture: [`jazz_demo_project.json`](../examples/early_cli/jazz_demo_project.json).

## Composition

- 4/4, 120 BPM, C major, 12-TET A440, 48 kHz.
- 16 bars in AABA form. Each A section is four bars and is reused three times;
  the four-bar B section provides contrast.
- A progression: Dm7 – G7 – Cmaj7 – A7.
- B progression: Em7 – A7 – Dm7 – G7.
- The melody, walking bass, piano voicings, and guitar dyads were authored for
  this trial. No existing song, recording, MIDI, arrangement, or SoundFont was
  used.
- GM Acoustic Grand Piano (`gm:001`), Electric Guitar Jazz (`gm:027`),
  Acoustic Bass (`gm:033`), Bass Drum 1 (`drum:036`), Acoustic Snare
  (`drum:038`), and Closed Hi-Hat (`drum:042`). A `reverb_small_room` Effect
  Preset follows the stereo Mix Matrix.
- GM instrument programs and percussion numbers are fixed literals on their
  Voice Graphs. This requires a separate Sequence Renderer/Voice Graph for
  each drum sound. Note amplitudes serve as normalized GM velocity for these
  instruments; the project uses conservative values and no additional
  normalization or limiter.
- The Project Format has no meter field in this subset; 4/4 is expressed by
  quarter-beat positions and four-beat bars. It also has no instrument track
  abstraction; the six Sequence Renderers form the parts.
- Envelope arguments are not set in this sample. The GM synth presets and the
  selected effect retain their existing Runtime behavior.

## CLI observations

Commands exercised against the packaged binary:

```sh
./result/bin/functone --version
./result/bin/functone --help
./result/bin/functone presets list
./result/bin/functone presets list --json
./result/bin/functone presets info gm:001 --json
./result/bin/functone presets info gm:027 --json
./result/bin/functone presets info gm:033 --json
./result/bin/functone presets info drum:038 --json
./result/bin/functone presets info effect:reverb_small_room --json
./result/bin/functone presets info
./result/bin/functone project render examples/early_cli/jazz_demo_project.json \
  --graph main --output audio -o /tmp/functone-jazz-demo.wav
./result/bin/functone info /tmp/functone-jazz-demo.wav --json
```

`--help` is not a dedicated command: it prints the usage string and exits with
status 2. `presets info` without an ID likewise prints its usage and exits 2.
The JSON preset listing parsed successfully and contained 198 entries: 128 GM
instruments, 47 GM percussion entries, 13 source presets, and 10 effect
presets. Preset info is useful for schemas and normalized ID lookup, but the
renderer still requires the user to compose a Project Graph manually.

There is no separate `project validate` or `project info` command. Rendering is
the practical validation path, so an author discovers unsupported content at
render time. The error from the 32-bar attempt identified the exceeded limit
but did not report measured resource estimates.

The fixed GM percussion selector does not read a Note's pitch. Kick, snare,
and hi-hat therefore need separate renderers and fixed-number Voice Graphs.
Sequence Instances make phrase and drum-pattern reuse possible, but the JSON
still contains substantial repeated structure for distinct instruments,
voicings, and note events. There is no audio preview command; the WAV must be
opened in another application for listening.

## Resource accounting

Counts for the final fixture, expanded according to its Sequence Instances:

| Measure | Value |
|---|---:|
| Authored Sequence Definitions | 15 |
| Authored Sequence Instances | 15 |
| Authored Note records before expansion | 152 |
| Expanded Notes across the six Renderers | 416 |
| Maximum overlapping Note Gates across parts | 10 (limit 64) |
| Sequence Renderers / referenced Voice Graphs | 6 / 6 |
| Output | 1,536,000 frames (32 s) |
| Aggregate Renderer frames | 9,216,000 |
| Cumulative Voice Graph node-frames | 11,750,400 (limit 16,000,000) |
| Composed intermediate channel-frames | 15,360,000 (limit 16,000,000) |

The first 32-bar attempt was rejected with `Project exceeds the Early CLI
limit of 16000000 cumulative Voice Graph node-frames`. The 32-bar candidate
also scales aggregate Renderer frames and intermediate channel-frames beyond
their existing 16,000,000 bounds. The fixture was reduced to 16 bars without
changing Production limits. The per-Sequence 8,000,000 output-frame limit and
1,024 expanded-Note limit were not reached by the final Project.

## WAV inspection and repeatability

`functone info --json` reported 48,000 Hz, 2 channels, 1,536,000 frames, and
24-bit PCM. The WAV size was 9,216,044 bytes and duration was 32 seconds.
Independent PCM24 analysis found:

| Measure | Left | Right |
|---|---:|---:|
| Peak | -20.913 dBFS | -22.245 dBFS |
| RMS | -35.914 dBFS | -36.630 dBFS |
| Full-scale samples | 0 | 0 |

There were no frames where both channels were exactly silent. The mean
absolute left/right sample difference was 11,304.5 PCM units, confirming the
two Mix Matrix rows produce distinct channel content. The file was rendered a
second time in the same environment; `cmp` succeeded and both SHA-256 values
were
`03f768d786275580ec9bc3371e998f86cc3af89fcabc300a6f4a0dd6aef3ce56`.

No listening evaluation was available in this environment. These measurements
show conservative peak level and non-identical stereo channels, but they do
not establish subjective balance, timbre quality, or whether every part is
audibly prominent on a particular playback system.

## E4 candidates from the trial

Priority order based on the work required to make this Project:

1. Add dedicated `--help` output and a `project validate` command that reports
   supported-subset and Resource Limit diagnostics before WAV publication.
2. Report expanded Notes, Renderer frames, Voice node-frames, maximum
   polyphony, and the specific limit when a render is rejected.
3. Add `presets preview` (short WAV only) and/or a compact per-part audio
   statistics report; retain the external WAV playback workflow.
4. Consider a Project-level percussion NoteField selector so one drum
   Sequence can select kick/snare/hat per Note, only if it fits current Note
   and Voice contracts.
5. Consider compact reusable chord/phrase authoring only after real Projects
   demonstrate that Sequence Instances do not sufficiently reduce editing
   cost. This trial did not require Project Format changes.

No project-format, runtime, or limit change was necessary to produce this
sample. The task's 32-bar target did expose that the aggregate per-Note Voice
render cost can be reached before the final-output-frame limit. F-H3G8A-01
remains Open; Allocation Verification was not attempted.
