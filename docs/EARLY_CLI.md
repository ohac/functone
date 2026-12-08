# Early CLI

## Approved priority

E0 changes the project priority from completing each Project foundation layer
in order to delivering a useful end-to-end audio workflow. The E series is
the active roadmap. The earlier H/M5 records remain intact as design history
and unfinished work is resumed only when a concrete E milestone needs it.

| Milestone | Goal | Status |
|---|---|---|
| E0 | Reorganize roadmap around an early usable CLI | Complete |
| E1 | Read a minimal Project v1 Sine Graph and render WAV | Complete |
| E2 | Expand useful Graph operation and binding coverage | Next |
| E3 | Render simple Project Sequences | Planned |
| E4 | Integrate and stabilize the Early CLI | Planned |

## E1 usage

```sh
cargo run -p functone-cli -- project render \
  examples/early_cli/sine_project.json \
  --graph main --output audio -o song.wav
```

The command requires an explicit Graph ID and Graph Output ID. It reads the
existing Project Format v1, lowers the selected Graph through the existing
Runtime Sine operation, and writes mono PCM24 WAV with the existing encoder.
The output file is not opened until input parsing, subset validation, and
rendering have succeeded.

The checked-in input is the complete E1 fixture:

```json
{
  "format_version": 1,
  "metadata": {
    "name": "Early CLI Sine"
  },
  "settings": {
    "sample_rate": 48000
  },
  "graphs": {
    "main": {
      "name": "Main",
      "parameters": {},
      "inputs": {},
      "nodes": {
        "tone": {
          "kind": "primitive",
          "op": "sine",
          "parameters": {
            "frequency_hz": {
              "kind": "literal",
              "value": 440.0
            },
            "amplitude": {
              "kind": "literal",
              "value": 0.8
            },
            "frames": {
              "kind": "literal",
              "value": "48000"
            },
            "phase_cycles": {
              "kind": "literal",
              "value": 0.0
            }
          },
          "inputs": {}
        }
      },
      "outputs": {
        "audio": {
          "type": {
            "kind": "audio"
          },
          "source": {
            "kind": "node_output",
            "node": "tone",
            "port": "audio"
          }
        }
      }
    }
  }
}
```

## E1 supported subset and boundaries

- `format_version` must be the supported integer `1`; `settings.sample_rate`
  is required and must be usable by the Runtime.
- Project metadata is retained. Optional defaults are retained but not
  resolved because this Sine does not depend on them.
- Exactly one Graph, one Primitive `sine` Node, and one Audio Graph Output
  sourced from that Node's `audio` Port are supported.
- `frequency_hz` (finite f64, `0 <= f < sample_rate / 2`) and `frames`
  (`frame_count` decimal string) are required. `amplitude` (f64, fixed default
  `1.0`) and `phase_cycles` (finite f64, fixed default `0.0`) follow the
  Operation Catalog contract. Amplitude must be representable as Q4.28.
- `frames` is temporarily capped at 8,000,000 to bound this first CLI path's
  render and output allocation. This is not a Project Format constraint and
  should be revisited with actual usage and error handling in E2/E4.
- Other definition maps may be omitted or empty. Unknown fields and
  unsupported nonempty maps, Graph fields, Node kinds, Operations, Bindings,
  and Parameters are explicit errors. They are not silently discarded.
- The reader uses the existing strict bounded JSON Parser, preserving its
  UTF-8, duplicate-key, syntax, numeric-token and resource-limit behavior.
  Its `EarlyGraphProject` is a purpose-limited projection, not the complete
  Project Root Model or a claim that all v1 content has been validated.
- Rendering uses `functone_dsp::AudioGraph` and `AudioOp::Sine`; encoding uses
  `functone_core::encode_wav` with PCM24. No second oscillator or WAV encoder
  was added. E1 targets the native CLI; Project CLI execution on WASI or
  browser WASM is not implemented.

## E1 temporary design choices

The first slice deliberately uses a narrow public Project reader facade rather
than exposing Parser Arena internals or implementing the complete Project
Reader. The CLI owns selected Graph/Output validation and lowering; the
Project crate remains independent of Runtime types. The render-frame cap is a
CLI safety limit. Both decisions can be revisited as actual E2 use cases
identify the next supported subset. No separate Early CLI JSON format was
introduced.

## Remaining roadmap

E2 grows Graph support in response to a concrete workflow, beginning with
operations that can be composed from existing Runtime nodes. E3 adds a small
Sequence-to-voice rendering path using existing `functone-seq` planning and
DSP facilities. E4 addresses integration and stability issues found while
using E1–E3. Full serialization, general-purpose validation, Schema
generation, memory-layout optimization, project persistence and browser
execution are not automatically prerequisites for these milestones; their
timing is driven by actual feature dependencies.

The H.3g.8b.2 Allocation Verification remains paused after its implemented
Step 2. F-H3G8A-01 remains Open. Neither is required to render the E1 fixture.
