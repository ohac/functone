# E4a — CLI help, inspection, and preflight

E4a adds dedicated help, `project info`, and `project validate` to the native
Early CLI. `validate` parses and lowers the currently supported Project subset,
expands Sequence Instances, plans Notes, validates Voice and Graph connections,
and checks the existing render resource bounds. It does not call the DSP
render path or produce audio. A successful preflight cannot guarantee that a
future DSP execution will succeed.

## Commands and defaults

```sh
functone --help
functone project --help
functone project render --help
functone project info --help
functone project validate --help
functone presets --help

functone render                 # ./functone.json -> ./functone.wav
functone validate --json        # ./functone.json, Graph main, Output audio
functone project info --json    # structure only; no Graph/Output selection
functone info --json            # inspect ./functone.wav
```

The CLI resolves defaults only in the current working directory. It does not
search parent directories, inspect other JSON files, or read environment or
user configuration. Explicit input, Graph, Output, and `-o` values take
precedence. Rendering uses PCM24 and the Project sample rate. When an input
path is supplied, its extension is replaced by `.wav` for the default output
name. Input and output cannot name the same file. Read, validation, and render
errors occur before the output path is opened.

`render` aliases `project render`; `validate` aliases `project validate`.
Both route to the same implementation. `project info` without either
`--graph` or `--output` reports whole-Project structure and does not invent a
selected render plan. If only one selector is supplied, the missing selector
uses `main` or `audio` respectively.

## Reports and resource quantities

`project info FILE [--json]` reports Project Format version, metadata, sample
rate when present, Graph and Output IDs, Sequence definitions/instances,
authored Note count, Tempo Map and Tuning counts, Sequence Renderer and Voice
Graph counts, Operation IDs, and preset IDs. With a Graph or Output selector,
it also reports the selected subset's preflight plan.

`project validate FILE [--graph ID] [--output ID] [--json]` defaults to Graph
`main` and Output `audio`. It reports validation diagnostics and render-plan
resource totals. JSON uses `schema_version: 1`; unknown/not-applicable values
are `null`, not zero. Resource records have stable IDs, used value, limit,
unit, basis (`exact` or `estimated`), and an `exceeded` flag. Channel-frame,
Node-frame, and partial-frame totals are work bounds, not bytes, heap usage, or
RSS. Sequence output extent and composition intermediate totals are estimates
before DSP execution. Validation failure returns exit code 2 and, in JSON
mode, emits a machine-readable diagnostic on stdout; successful requests exit
0. Diagnostics do not promise that runtime-only DSP failures are absent.

The P0 Jazz Demo preflight reports 416 expanded Notes, 10 maximum simultaneous
Note Gates, six Renderers, six Voice Graphs, 1,536,000 output frames at 48 kHz,
9,216,000 Renderer output frames, 11,750,400 Voice Graph Node-frames, and
15,360,000 intermediate channel-frames. The 10-Gate count excludes Release
tails. A preflight test extends the six arrangement sequence lengths from 16
to 32 bars; because it retains the original authored content, it reaches the
16,000,000 aggregate Renderer-output-frame bound first. The P0 trial's fuller
32-bar arrangement had reached the cumulative Voice Graph Node-frame bound.
Both are reported before audio rendering; the existing limits are unchanged.

The CLI still supports only its documented Early Project subset. General
Project validation and unsupported Operations remain out of scope. The info
reader's structure summary is descriptive; it does not certify the full
Project Format semantics.

`functone init`, which may create a minimal playable Project in the current
directory, is recorded as an E4c-or-later candidate only; it is not implemented
in E4a.
