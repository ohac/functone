# AI3a Project Structure and AI3b Musical Timeline Inspection Trial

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

## AI3b Timeline lookup exercise

The implementation agent used the installed development CLI to query the
same Frequency of Blue Project and the 32-bar Jazz fixture. This was not an
independent or blind AI test; repository familiarity remained. No Project was
edited and no audio was rendered for these lookups.

```sh
functone project timeline examples/ai1c_trials/frequency_of_blue.json --json
functone project timeline examples/ai1c_trials/frequency_of_blue.json --range 8s:12s --renderer bass --json
functone project timeline examples/ai1c_trials/frequency_of_blue.json --beats 16:24 --sequence bass_phrase --json
functone project timeline examples/early_cli/jazz_demo_32bars_project.json --profile large --json
```

Timeline output shares the renderer's Sequence expansion and absolute Tempo
Map frame conversion. The Frequency of Blue summary reports 456 expanded
Notes, three Sequence Renderers, and a 1,536,000-frame logical sequence end at
48 kHz. The Bass range query includes source Note pointers, Instance IDs,
zero-based Repeat indices, post-Swing beat positions, effective pitch,
amplitude and pan. It does not list Sample Placement occurrences or estimate
the final rendered output extent including release tails/effects. Renderer
range queries still expand that selected Renderer in full under the Profile's
note budget; the time-range filter limits returned results, not expansion
work. A summary query also expands bounded Notes to count them.

The 32-bar Jazz Project has six sequence Renderers and the Timeline reports
832 expanded pitch-bearing Note occurrences in those Sequence Renderers;
Sample placements are excluded. The default response is a summary; selecting
one Renderer limits the expansion scope. An explicit result
limit marks truncation rather than presenting a partial list as complete.
Sample Renderer occurrences remain a known gap for one-shot arrangements.

Measured output sizes and single in-process wall observations from the
development Debug binary (stdout UTF-8 bytes include the newline):

| Query | Bytes | Time | Expanded Notes | Returned |
|---|---:|---:|---:|---:|
| Frequency summary | 1,270 | 0.0117 s | 456 | 0 |
| Frequency 8s:12s | 36,439 | 0.0118 s | 456 | 62 |
| Frequency Bass 8s:12s | 10,240 | 0.0101 s | 128 | 16 |
| Frequency bass_phrase beats 16:24 | 10,568 | 0.0114 s | 456 | 16 |
| Jazz summary, large Profile | 1,635 | 0.0183 s | 832 | 0 |
| Jazz piano 8s:12s, large | 17,020 | 0.0168 s | 384 | 24 |
| Jazz piano_a 8s:12s, large | 17,620 | 0.0185 s | 832 | 24 |

These timings are single observations on the local development machine; they
exclude compilation and Nix launcher startup and are not performance
benchmarks. Python parsed each stdout report as JSON. The Frequency of Blue
Project SHA-256s were checked before and after the queries and were unchanged:
Frequency of Blue `d5f3fa1038e0fd4f0dc5c9fcec5f5e04941bf817bce60ee67b2c69a76b142dc5`,
Jazz `39ea2c53b1f7aef1bd205085f5c357102d80c209c9cd4d4beb3e2a3f6fb24ad0`.
No `functone.wav` or other output was created.

The trial reused existing CLI expansion, transforms and Tempo Map mapping.
The agent executing the queries also implemented the feature, so this is a
functional integration check, not an independent authoring evaluation. No
semantic Project edits were attempted; AI3c/AI3d remain responsible for safe
editing. AI4 can use occurrence Frame ranges to align later audio analysis.

## AI3c Semantic Project Editing trial

The same implementation agent exercised the new Edit Request API; this was
not an independent or blind test. The source Frequency of Blue Project was
left unchanged (`d5f3fa1038e0fd4f0dc5c9fcec5f5e04941bf817bce60ee67b2c69a76b142dc5`).
The reproducible request is [`frequency_of_blue_edit_v1.json`](frequency_of_blue_edit_v1.json),
and the saved candidate is [`frequency_of_blue_edited.json`](frequency_of_blue_edited.json).
It scales bass `n0` amplitude by 0.9 and sets piano `n0` Pan to -0.35.
Both are Definition edits, so those definitions affect every occurrence of
their source Sequences. No transpose or musical intent was inferred by the
tool; the request supplied the exact changes.

Commands run from the repository root:

```sh
functone project edit examples/ai1c_trials/frequency_of_blue.json \
  --edits examples/ai3_trials/frequency_of_blue_edit_v1.json --dry-run --json
functone project edit examples/ai1c_trials/frequency_of_blue.json \
  --edits examples/ai3_trials/frequency_of_blue_edit_v1.json \
  --output examples/ai3_trials/frequency_of_blue_edited.json --json
functone validate examples/ai3_trials/frequency_of_blue_edited.json --json
functone render examples/ai3_trials/frequency_of_blue_edited.json \
  --stats --json -o frequency_of_blue_edited.wav
functone render examples/ai3_trials/frequency_of_blue_edited.json \
  --range 8s:12s --preview --stats --json -o frequency_of_blue_edited_preview.wav
```

Dry Run and saved edit returned the same candidate SHA-256:
`944d4bb909a79b26c346fd0d1ac3e937cc08ab876e300b10a3f5c237f18feb07`.
Both Note IDs and authored parameters were present in the Edit Report.
Comparing Timeline occurrences for the first Repeat showed bass `n0` changing
from amplitude 0.2852 to 0.25668 with unchanged pitch and frames (0–10,667),
and piano `n0` changing Pan from -0.25 to -0.35 with unchanged amplitude,
pitch and frames (0–42,000). Other authored Notes were not selected.
Preflight succeeded under `standard`: 456 expanded Notes; 15,849,600 / 16,000,000
voice-graph node frames (150,400 remaining); 15,360,000 / 16,000,000
intermediate channel frames (640,000 remaining); 12 maximum concurrent gates.
The final Project validated as complete. File size is 30,171 bytes. The edited
Project rendered to 1,536,000 stereo frames at 48 kHz, PCM24, with WAV hash
`368911c54960cb63ce562f7f20b3ee64e350cde854ade29fa26b0a7663cd0127`.
Peak was -14.8464 dBFS, RMS -30.6547 dBFS, full-scale count 0, and L/R
correlation 0.982708. This one Debug CLI observation reported 14,155 ms for
the Full Render. The 8–12 second Preview produced 192,000 frames and hash
`ef036e5796657e3ddf999a403ea51dd2255d4a0cd573bd35a7af9552f4d2ec65`, with
1,884 ms reported. These are single-run observations, not performance claims;
Preview retains the documented Effect-history reset and non-identity caveat.
`info --stats --json` agreed with the full-render statistics. No listening
evaluation was performed.

The semantic-edit integration tests additionally check a three-operation
transpose/amplitude/time-shift batch, Pan, stale source hash, unknown action,
failure atomicity, no-clobber output, source immutability, and a Sequence
clone/Instance detach whose before/after rendered WAV bytes are identical.
Occurrence edits and Repeat splitting are explicitly rejected/deferred. The
trial does not establish independent user evaluation or a complete serializer.
