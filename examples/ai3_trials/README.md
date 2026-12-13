# AI3a Project Structure Inspection Trial

AI3a adds read-only structure queries for the supported Early CLI Project
subset. The trial used `examples/ai1c_trials/frequency_of_blue.json` and the
32-bar Jazz fixture. It was run by the implementation agent, not an
independent or blind AI session; prior repository context could not be
eliminated. During the CLI exercise, answers below were obtained from
`project inspect` and `project references` JSON, without opening Project JSON
or Rust source for the lookup itself.

## CLI lookup exercise

Commands used:

```sh
functone capabilities --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph piano_voice --node tone --json
functone presets info gm:005 --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --node room --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --node drums --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --sequence bass_phrase --json
functone project references examples/ai1c_trials/frequency_of_blue.json --sequence bass_phrase --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --sequence drum_bar --json
functone project references examples/ai1c_trials/frequency_of_blue.json --sequence drum_bar --json
```

The Project overview listed four Graphs and six Sequences. The `main` Graph
identified `piano`, `bass`, and `drums` as Sequence Renderers, `room` as a
Reverb Node, and `balance` as a Mix Matrix Node. Inspecting `piano` showed its
Voice Graph reference `piano_voice`; inspecting `piano_voice/tone` showed the
`gm_instrument` operation with `program_number: 5`, and `presets info gm:005`
identified this as Electric Piano 1. The `bass` Renderer points to
`bass_voice` and uses `bass_song`; `bass_song` directly references
`bass_phrase`. The `drums` Renderer points to `drum_voice` and uses
`drum_song`; `drum_song` directly references `drum_bar` through Sequence
Instances. These were definition/reference lookups; repeat-expanded note
occurrences were not requested or produced.

## Output sizes

Measured as UTF-8 stdout bytes from the debug CLI (including the final newline)
after JSON parsing succeeded. Selected Node/Sequence/Reference are shown in
the command descriptions. Raw authored Definition fragments preserve source
whitespace, so sizes describe these files, not a canonical compact encoding.

| Project | Overview | Graph | Node | Sequence | Direct references |
|---|---:|---:|---:|---:|---:|
| Frequency of Blue | 1,405 | `main`: 876 | `main/room`: 2,073 | `piano_phrase`: 16,255 | `piano_phrase`: 858 |
| 32-bar Jazz | 2,327 | `main`: 1,114 | `main/piano`: 3,151 | `piano_a`: 14,395 | `piano_a`: 665 |

The report sizes are not AI token counts. Only selected reports were obtained;
there is no need to fetch the Project overview and all detailed Definitions
into an authoring context at once.

## Cases verified

- Project, Graph, Node, Sequence, Sequence-reference and Sample-Asset
  reference reports were valid JSON and had stable version fields.
- Sequence Note entries included source-order array Pointers; direct shared
  Sequence references included individual Instance pointers.
- A Project with an unresolved Sequence target and a repeat value that makes
  validation exceed normal limits remained structurally inspectable. The
  separate `validate` command still failed, and inspection explicitly reported
  `preflight_run: false` / `renderability: not_assessed`.
- Unknown Graph and incompatible selectors failed with status 2. Input bytes
  remained unchanged and inspection created no WAV.
- This check does not claim complete inspection of malformed JSON or semantic
  portions that the bounded summary reader cannot structurally traverse.

AI3b should add time-coordinate Occurrence inspection without changing these
authored-definition and direct-reference reports. AI3c/AI3d remain responsible
for safe semantic editing and its authoring workflow.
