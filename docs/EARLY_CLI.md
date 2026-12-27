# Early CLI

## Stateful ABI v2 Project subset

Project Format v2 is a separate strict JSON path. It supports integer-frame
Event Producers explicitly connected to persistent mono ABI v2 Instrument
Nodes, plus mono `plugin_audio` Effect / Resonator Nodes connected by explicit
`audio_connections`. It does not change Project v1 and cannot activate a v2
Plugin from a v1 file. Full Render, Exact Range, Node Output and Stem Render
use the same deterministic graph scheduler. Exact Range reconstructs upstream
state from frame zero and then crops. See
[PROJECT_FORMAT_V2.md](PROJECT_FORMAT_V2.md) for the schema, resource bounds
and runnable sample.

```sh
functone project validate examples/cy7c2b/stateful_resonator_project_v2.json \
  --plugin-bundle org.functone.cy7c1.resonator=/path/to/generated/bundle --json
functone project render examples/cy7c2b/stateful_resonator_project_v2.json \
  --plugin-bundle org.functone.cy7c1.resonator=/path/to/generated/bundle \
  --range 2s:3s -o resonator-range.wav --json
```

Build the example Guest and use a generated Manifest hash with
`scripts/test-cy7c2b-smoke.sh`. A Project v2 Instrument must be authorized by
an explicit `--plugin-bundle ID=PATH` or a matching installed/PM5 registered
Manifest v2 Bundle. Validation checks Module structure and does not run Guest
DSP. A mono Effect / Resonator Bundle can be connected using one explicit
`audio_connections` edge and rendered with the same commands. Use
`--node effect-id --port output` for Node Output; Instrument Node Output still
uses `--port audio`. Audio fan-in, Event Producer connections to audio Nodes,
external audio sources, stereo execution, Preview Range, and automatic tail
extension are unsupported.

## Playback cache

`functone play [FILE]` uses the same `project render` implementation, including
Validation and Resource Preflight, but writes each run to a unique WAV in a
user playback cache, then opens it with a local player. WAVs remain after the
player exits, including when the player delegates playback. Linux defaults to
`$XDG_CACHE_HOME/functone/play/`, or `~/.cache/functone/play/` when unset;
macOS uses `~/Library/Caches/functone/play/`, and Windows uses
`%LOCALAPPDATA%\\functone\\play`. `--play-cache-dir DIR` overrides the default.
It defaults to
`functone.json`, Graph `main`, Output `audio`, and the `standard` Resource
Profile. `--graph`, `--output`, `--range`, `--preview`, `--profile`, `--limit`,
`--cache-dir`, `--cache-max-bytes`, `--plugin-bundle`, `--format`, and `--stats`
are passed through to Project Render. Node Output selection is also supported;
the internally selected cache path satisfies Render's output-path
requirement. `--json`, `-o`, and `--output-file` are rejected because Play owns
the output file. Bare `--range` endpoints mean seconds, so `--range 10:20` is
equivalent to `--range 10s:20s`; explicit `f` or `s` suffixes are also accepted.

Player selection is `--player COMMAND`, then `FUNCTONE_PLAYER`, then `pw-play`
on Linux or `afplay` on macOS. Functone invokes the command directly without a
shell and passes the WAV path as its sole argument. Every render creates a new
entry; WAV reuse is not enabled because a complete safe Render Identity
covering Assets and Build Identity is not implemented. Failed Renders remove
their unpublished entry. Successful Renders keep their WAV even if launching
the Player fails. `--cache-info` reports recognized entry count and WAV bytes;
`--cache-clear` removes recognized entries but may interrupt a Player that
still has a WAV open. No automatic eviction is performed. Abrupt process
termination may leave an incomplete session directory; cache clear removes
only recognized entries with the expected marker and contents. Install
`pw-play` (commonly provided by PipeWire tools) or select another compatible
player explicitly.

```sh
functone play song.json
functone play song.json --range 10:20 --profile large --player pw-play
FUNCTONE_PLAYER=audacious functone play song.json
functone play song.json --plugin-bundle org.example.sine=plugins/sine/bundle
functone play --cache-info
functone play --cache-clear --play-cache-dir ./play-cache
```

The Nix `functone`, `default`, and backward-compatible `functone-full` names
select the same Plugin-enabled standard package. `functone-tiny` is the
Plugin-disabled variant. Both configurations provide `ft` as a symlink to the
same executable within their package. A normal Cargo Workspace build still produces the
`functone` binary only; define a shell alias (`alias ft=functone`) if desired.
`functone` remains the canonical name.

To use a different installed player, set `FUNCTONE_PLAYER=audacious` or pass
`--player audacious`. The value is a single executable name/path; extra player
arguments are not accepted.

## Native WASM Plugin Source (MP13b / MP13c)

Plugin execution is unavailable in the Cargo default-feature build. Bundle
management is available in both the standard and `functone-tiny` builds; the
Plugin-enabled Native build can also inspect, test, and execute Source Bundles.
Install and inspect a Bundle:

```sh
functone plugin inspect plugins/test-sine/bundle --json
functone plugin install plugins/test-sine/bundle
functone plugin list --json
functone plugin info org.functone.test-sine --json
functone plugin verify org.functone.test-sine
functone plugin test plugins/test-sine/bundle --sample-rate 48000 \
  --frames 48000 --frequency 440 --velocity 1 --seed 1 -o test-sine.wav
functone project validate examples/early_cli/plugin_source_project.json
functone project render examples/early_cli/plugin_source_project.json -o plugin-source.wav
```

### Plugin Fuel policy

Project execution keeps the historical 10,000,000 instruction Fuel limit for
each Guest export call. A Project render can opt into larger, still bounded
Host budgets:

```sh
functone project render song.json --plugin-fuel-per-call 100000000
functone project render song.json --plugin-fuel-per-call 100000000 \
  --plugin-fuel-per-note 2000000000 --plugin-fuel-total 10000000000
functone stems render song.json --request stems.json --output-dir stems-out \
  --plugin-fuel-per-call 100000000
```

The options apply to full render, Exact Range, Node Output, and Stem Render.
Defaults are 10,000,000 per Guest call, 1,000,000,000,000 per Plugin Note,
and 10,000,000,000,000 per Project render. Host ceilings are respectively
1,000,000,000, 10,000,000,000,000, and 100,000,000,000,000. Zero, duplicate,
and over-ceiling values are rejected. Note and Project totals are cumulative
across create/process/destroy and allocation exports. The Project budget is
shared by Plugin Notes in that render. `project validate` still does not run
Guest DSP.

`--json` render summaries include aggregate Fuel by stage, call counts, and
Module/Engine/Instance initialization timings. Fuel exhaustion produces a
`plugin_fuel_exhausted` diagnostic with Plugin ID/version, export stage,
available and consumed Fuel, Note/Project totals, Process frame count, voice
start frame, and frequency. ABI v1 does not carry a stable Project Note ID, so
the diagnostic identifies a Note by its Voice Context instead. Fuel limits
bound deterministic Wasmtime instructions; they do not impose a wall-clock
deadline or bound host-side module compilation time. See the
[Plugin Resource Policy completion record](PLUGIN_RESOURCE_POLICY_COMPLETION.md)
for measured SF2 and Cymbalium examples.

The install root is `$FUNCTONE_PLUGIN_DIR` when set; otherwise it is
`$XDG_DATA_HOME/functone/plugins/` on Linux, falling back to
`~/.local/share/functone/plugins/`. macOS and Windows use their user data
locations. Install copies only the Manifest and declared module after checking
the Manifest and module SHA-256, stages and verifies the copy, and publishes it
by a same-filesystem rename. Existing ID/version installs are never
overwritten. Use `plugin path ID [--version VERSION]` to locate a Bundle and
`plugin remove ID --version VERSION` to remove one version. If an ID has more
than one installed version, `info`, `verify`, and `path` require `--version`.

For development, `--plugin-bundle ID=PATH` still selects an explicit Bundle
first. It must match the Project identity; a mismatch is an error and does not
fall back to the installed copy. Without that option, the matching installed
ID/version is resolved and its Manifest and module hash are verified on every
use. Opening a Project never installs or downloads anything. The tiny build
supports management but rejects Plugin execution. `project validate` verifies
the Bundle and Parameters without executing Guest DSP.

### Declarative Nix Store Registry (PM5)

Set `FUNCTONE_PLUGIN_REGISTRY` to a single read-only Registry v1 JSON file to
resolve declaratively retained Bundles without copying them into the local
Install Store. The flake provides `lib.mkPluginRegistry`; a complete Home
Manager usage example is in [`nix/plugin-registry-example.nix`](../nix/plugin-registry-example.nix).
For example, build and inspect the repository's test Registry with:

```sh
nix build .#plugin-registry
FUNCTONE_PLUGIN_REGISTRY="$(readlink -f result)" \
  functone plugin list --json
```

The helper embeds each Bundle's Store path and hashes the raw `plugin.json`
and declared WASM module. At use time the Host verifies Bundle identity,
Manifest, module and both hashes. The Store path must be a real non-symlink
directory below `/nix/store`; the Registry file itself may resolve through a
profile symlink. If the variable is unset, only the local Install Store is
considered. An empty or malformed configured Registry is an error, not an
ignored setting.

Resolution is explicit `--plugin-bundle ID=PATH` first. Otherwise local and
declarative candidates for the requested ID/version are compared. Matching
Module and Manifest hashes make them one logical Plugin, and management
commands prefer the declarative path. Either hash differing is a hard
conflict. `plugin list` shows both origins; `path`, `info`, and `verify`
select the declarative path when both match. `plugin remove` refuses an
identity present in the Registry. No fetch, install, update, or Store write is
performed. The Nix Registry text retains references to Bundle Store paths;
keep the Registry derivation reachable from a Home Manager generation or
another GC root. The helper does not itself create a GC root.

The Nix flake's standard `functone` and `default` packages enable
`plugin-wasmtime`; `functone-full` aliases the same derivation. Use
`functone-tiny` for a Plugin-disabled Nix build:

```sh
nix build .#functone
nix shell .#functone -c functone plugin inspect plugins/test-sine/bundle --json
nix build .#functone-tiny
nix shell .#functone-tiny -c ft plugin inspect plugins/test-sine/bundle --json
```

Both package variants and their `ft` symlinks are verified on NixOS
x86_64-linux. Other flake systems are declared but unverified here. Cargo's
default feature remains Plugin-disabled; opt in with
`cargo run -p functone-cli --features plugin-wasmtime -- plugin inspect ...`.

Project JSON records the stable Plugin ID, package Version and exact Module
SHA-256, but no path or execution command. The CLI first uses an explicit
`--plugin-bundle ID=PATH` when supplied, otherwise it resolves the matching
installed ID/version. Both paths check the Bundle Manifest, Module hash and
ABI. Validate also checks render/resource planning but does not instantiate or
process Plugin DSP. Render, Node Output, Stem, Play, and Exact Range use the
same resolution. An explicit identity mismatch never falls back to an
installed copy. A Project referencing an absent, invalid, or mismatched Bundle
is rejected before output publication.

The `plugin_source` Primitive is limited to Sequence Renderer Voice Graphs.
It creates one Instance per Note, passes the resolved Note frequency and Note
amplitude (after renderer scales) as Plugin velocity exactly once, and processes
consecutive blocks of at most 4096 frames. The output must be mono; the normal
Voice renderer may place it into a mono or stereo mix. Pitch/Formant Curves,
Parameter automation, Audio inputs and Effect Plugins are unsupported. Static
Manifest-defined Parameters are additional literal entries in the
`plugin_source.parameters` object. Their IDs and value types must match the
authorized Bundle Manifest. Values are validated during Preflight; Validate
does not call Plugin DSP. Seed and Parameters are Node configuration, not
Bundle identity, so one Bundle ID/Version/Hash may be used by Voice Graphs
with different Seeds and static Parameter values.

The `parameter-sine` Bundle demonstrates `i64`, `f64`, `bool`, and `string`
Parameters. Inspect its schema and render the example:

```sh
functone plugin inspect plugins/parameter-sine/bundle --json
functone project validate examples/early_cli/parameterized_plugin_source_project.json \
  --plugin-bundle org.functone.parameter-sine=plugins/parameter-sine/bundle
functone project render examples/early_cli/parameterized_plugin_source_project.json \
  --plugin-bundle org.functone.parameter-sine=plugins/parameter-sine/bundle \
  -o parameter-sine.wav
```

Rebuild this independent Plugin with
`nix develop -c sh plugins/parameter-sine/build.sh`; normal Workspace Tests do
not build it implicitly. The Rust SDK and author workflow are described in
[`PLUGIN_AUTHORING_GUIDE.md`](PLUGIN_AUTHORING_GUIDE.md).

Plugin output is classified Impure even if the Manifest says Pure, and its renderer
skips the Persistent Sequence Cache. Exact Range uses the same full Note/DSP
history; Preview follows the existing Preview effect-history boundary behavior.

Standalone smoke rendering validates the bundle Manifest, SHA-256, ABI exports,
imports and resource limits before writing output. See
[`PLUGIN_ABI_V1.md`](PLUGIN_ABI_V1.md) for the fixed byte contract and limits.

## Approved priority

E0 changes the project priority from completing each Project foundation layer
in order to delivering a useful end-to-end audio workflow. The E series is
the active roadmap. The earlier H/M5 records remain intact as design history
and unfinished work is resumed only when a concrete E milestone needs it.

| Milestone | Goal | Status |
|---|---|---|
| E0 | Reorganize roadmap around an early usable CLI | Complete |
| E1 | Read a minimal Project v1 Sine Graph and render WAV | Complete |
| E2 | Multiple Nodes, connections, and additive synthesis | Complete |
| E3a | Render fixed-tempo Sine Sequences from Project v1 | Complete |
| E3b | Polyphony and envelope improvements | Complete |
| E3c | Multi-Node Voice Graph integration | Complete |
| E3d | Sequence composition | Complete |
| E4a | CLI Help, Project Info, preflight Validate and resource diagnostics | Complete |
| E4b | Explicit resource profiles and longer renders | Complete |
| E4c | Project init, preset preview, WAV stats, PCM format selection | Complete |
| MP2d | One-shot Sample Asset placements | Complete |
| MP4a | Authoring sugar, operation inspection and render statistics | Complete |
| AI2a | Structured Diagnostics for Early CLI validation | Complete |
| AI2b | Resource Diagnostics and Render Summary | Complete |

## MP4a Authoring and CLI usability

The bounded Early CLI Reader accepts note names in an existing tagged Pitch:
`{"kind":"note_name","value":"F#4"}`. It maps scientific pitch names
to the existing 12-EDO degree index (C4 = 60, A4 = 69); the Project Tuning
still maps the selected reference degree/frequency to Hz. Sharps and flats
are single ASCII `#`/`b` accidentals; octave text is -1 through 9 and the
resulting degree must be 0 through 127. Enharmonic names resolve to the same
degree. This does not add a Runtime pitch-string form or support non-12-EDO
tunings.

Static `gain` accepts either its existing linear `gain` multiplier or
`gain_db`, never both. dB lowers through `10^(dB/20)` to a checked Q4.28
coefficient; values outside that representable range, including nonzero values
that quantize to zero, are rejected. `gain_db: 0` lowers to `Sample::ONE`.
This conversion happens at the CLI boundary; the Runtime Gain remains the
existing Exact operation and its Render Key contains the effective coefficient.

`pan_mono` accepts a mono Audio input and `pan` in [-1,1] (default 0), using
equal-power coefficients `sqrt((1-pan)/2)` and `sqrt((1+pan)/2)`. The center
is approximately -3.0103 dB per channel. `stereo_balance` accepts stereo
Audio and `balance` in [-1,1] (default 0); it attenuates only the opposite
side and never cross-mixes. Both lower to the existing exact Mix operation
with checked Q4.28 coefficients. Existing `mix_matrix` is unchanged.

`functone operations list [--json]` reports the operation IDs accepted by the
Early CLI. `functone operations info ID [--json]` distinguishes that subset
from the broader Runtime/catalog; the full parameter contracts remain in
[`OPERATION_CATALOG.md`](OPERATION_CATALOG.md). This is not a generated full
Project schema or unified operation registry.

`functone render --stats` prints a compact file summary and reuses
`functone info FILE --stats` on the published WAV. It therefore measures the
actual PCM16/PCM24 encoded output. Existing render output stays quiet unless
the option is requested. Stereo correlation is null when undefined, including
Mono output.

Example: [`mp4a_authoring_project.json`](../examples/early_cli/mp4a_authoring_project.json)
combines note-name spelling, a non-440 Hz A4 tuning reference, dB Gain, Mono
Pan, and Stereo Balance. Run `functone validate examples/early_cli/mp4a_authoring_project.json`,
then `functone render examples/early_cli/mp4a_authoring_project.json --stats`.

## AI2a Structured Validation Diagnostics

`functone validate FILE --json` retains the existing `schema_version`,
`valid`, `resource_profile`, `resource_limits`, `diagnostics`, and successful
`render_plan` fields. It adds `validation_report_version: 1` and a
`completion` value (`complete` for successful Preflight, `incomplete` when a
failure stops validation). Each failure diagnostic includes the stable H.1
`code`, `severity`, `stage`, `message`, `pointer`, `source_span`, `details`,
and `blocked_operations`. `pointer` and `source_span` are JSON null when the
available error does not identify an input location. Source spans use
zero-based half-open UTF-8 byte offsets and one-based Unicode-scalar line and
column positions.

Parser Diagnostics, required fields, JSON type mismatches, unknown fields,
invalid Note/Sequence Instance IDs, and unsupported Operations preserve typed
H.1 Codes and input locations. Reader/Lowering/Preflight paths that still
return strings use `early_cli_validation_failed` without a fabricated Pointer;
validation stops at the first blocking error and reports `incomplete`.
Existing Resource failure fields (`resource`, `used`, `limit`) remain available.
Schema checks describe structure only; `validate` resolves references and
performs the bounded CLI Preflight. This is not the complete M5.1 Validator.

```sh
functone validate song.json --json
```

Use `diagnostics[0].code` for classification, `pointer` to locate a value,
and `details` for fields such as `expected_type`, `actual_type`,
`operation_id`, `field_name`, or the ID grammar constraint. Prefer these
fields over parsing the human-readable `message`.

## AI2b Resource and Render Reports

`validate FILE --json` retains its AI2a fields and adds a top-level
`resource_usage` object (`resource_usage_version: 1`). It reports the selected
profile and each configured Preflight resource with `used`, `limit`,
`remaining`, `excess`, `usage_ratio`, `exceeded`, `unit`, `basis`, and
`availability`. `estimated: true` and `measured: false` distinguish these
Preflight work estimates from observed memory use. `remaining` and `excess`
are clamped at zero; `usage_ratio` is `used / limit`, or null when the limit
is zero. Unknown usage is `used: null` and all dependent fields are null,
with `availability: "not_computed"`; it is never treated as zero. A partial
failure report includes the resource value that caused the stop when the
existing Preflight error exposes it, and marks the summary `partial`.
Sample placements are listed separately; their effective cap is the existing
`expanded_notes` profile budget, capped at the fixed 32,768-placement safety
ceiling.
Resource units such as `node_frames` and `channel_frames` are work units, not
bytes or RSS. These figures do not perform Allocation Verification.

`render --json` returns a `render_report_version: 1` object for successful
renders and the main Project/render failures. `--stats` adds the same
quantized-WAV statistics object returned by `info FILE --stats --json`.
Reports include the published WAV path, PCM encoding, duration/frame/channel
metadata, whole-file WAV SHA-256, render mode, output frame range, and
`elapsed_ms`. The timer begins in the CLI render command and includes Project
read, Preflight, rendering, WAV writing, hashing, and optional statistics; it
does not include process or Nix launcher startup. Hashing reads the completed
file in chunks. Timing is observational and is not part of the render key or
audio determinism contract.

`mode` is `full`, `exact_range`, or `preview`. Exact Range renders the full
Project and writes only the selected interval from its Q4.28 output; the
`full_render_then_crop` summary flag denotes this full-history range behavior.
Preview reports that composition Effect history resets at the range boundary and is not
guaranteed to match the equivalent Full Render slice. Range endpoints are
half-open frame positions resolved by the existing ties-to-even conversion.
Failed render reports have `status: "failed"` and no output artifact summary;
argument parsing and operating-system errors may have null input/selection
fields. Human-readable render output remains unchanged unless `--json` is
requested.

```sh
functone validate song.json --json
functone render song.json --json
functone render song.json --stats --json
functone render song.json --range 8s:12s --preview --stats --json
```

## AI2c Self-correction trial

The AI2c trial exercised 12 malformed-project cases using only temporary
copies of existing Projects. All cases were repaired with one local edit and
revalidated, except a fail-fast multiple-error case that required two
edit/validate cycles. Parser and logical-ID failures provide stable Codes and
useful spans or Pointers. Several Reader/Lowering failures (missing or
out-of-range Parameters, invalid NoteField Binding, unknown Preset and
unresolved Graph output) still use `early_cli_validation_failed` with a null
Pointer and empty Details. Their messages were sufficient to guide this trial,
but the path remains less robust than the typed Diagnostic cases. Preflight
Resource excess was machine-readable and the corrected standard-Profile
Project regained Resource headroom. Full results, the diagnostic-quality
ratings, constraints, and WAV regression hashes are recorded in
[`examples/ai2_trials/README.md`](../examples/ai2_trials/README.md).

The trial used the same agent to prepare and repair the cases; it is an
integration demonstration, not a blind or independent AI evaluation. No
Production code changed. AI2 is complete as an Early CLI self-correction
workflow, not as a complete M5.1 Validator: generic string fallbacks and
fail-fast validation remain known limits. AI3a Project Structure, AI3b Musical
Timeline Inspection, AI3c Semantic Project Editing, and AI3d Editing
Integration are complete; AI4a Time-domain WAV Analysis and AI4b.1–AI4b.3
Spectral/Loudness Analysis are complete. AI4c.1 Node Output Render, AI4c.2
multi-output Node Tap rendering, AI4c.3 Stem Manifest Analysis, and AI4d
Analysis-driven Editing are complete for the bounded CLI workflow. AI5 is
complete for the current bounded scope (AI5d Persistent Render Cache remains
deferred); AI6a's independent-authoring baseline evaluation is complete and
AI6b usability/workflow work is in progress. See
[`AI6A_COMPLETION.md`](AI6A_COMPLETION.md),
[`AI6B1_COMPLETION.md`](AI6B1_COMPLETION.md), and [`ROADMAP.md`](ROADMAP.md).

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

E2's connected Sine/Gain/Mix Graph slice is complete. E3 adds a small
Sequence-to-voice rendering path using existing `functone-seq` planning and
DSP facilities. E4 addresses integration and stability issues found while
using E1–E3. Full serialization, general-purpose validation, Schema
generation, memory-layout optimization, project persistence and browser
execution are not automatically prerequisites for these milestones; their
timing is driven by actual feature dependencies.

The H.3g.8b.2 Allocation Verification remains paused after its implemented
Step 2. F-H3G8A-01 remains Open. Neither is required for E1/E2 native Graph
rendering.

## E2 usage and supported subset

The same command now reads the checked-in gain, additive-harmonic, and chord
Projects:

```sh
cargo run -p functone-cli -- project render \
  examples/early_cli/additive_project.json \
  --graph main --output audio -o additive.wav
cargo run -p functone-cli -- project render \
  examples/early_cli/chord_project.json \
  --graph main --output audio -o chord.wav
```

The strict v1 projection still accepts one Graph and no Graph Parameters or
Inputs. Its Primitive operations are `sine`, `gain`, and `mix_matrix`. Sine
and Gain use one Audio output named `audio`; Gain requires one `Single`
`audio` Node Output binding. Mix requires a literal `array<array<f64>>`
`matrix` and an ordered `Multiple` `audio` binding. That binding may be
absent or empty for the Catalog-defined zero-input case when matrix rows have
zero columns. Each source must name an existing Node and its `audio` output.
Graph Outputs are Audio and must refer
to an existing Node's `audio` output. Unknown fields, operations, parameters,
bindings, Node kinds, Graph Instance Nodes, and nonempty unrelated Project
maps fail explicitly.

The CLI assigns Runtime IDs by sorted Project Node ID, registers all Nodes
before connecting any edge, and uses `AudioGraph::connect` for port/type,
duplicate-input, and cycle checks. It preserves the Mix input order and allows
one source to fan out to multiple inputs. All Graph Nodes are checked even if
the selected Graph Output does not reach them. The Project crate continues to
depend on no Runtime types; only the CLI lowers into `AudioGraph`, `AudioOp`,
and the existing PCM24 encoder.

E2 adds temporary execution bounds: at most 256 Nodes per Graph, 8,000,000
frames per Sine, at most 256 Graph connections, at most 16 Mix output rows,
at most 256 Mix source bindings, at most 256 coefficients per row, and at
most 16,000,000 aggregate rendered channel-frames across the Graph. The
aggregate budget conservatively counts all Nodes and their output channels
(about 64 MiB for Q4.28 sample storage);
it is an Early CLI guard, not a Project Format rule. Mix matrix coefficients
and Gain/Sine values must fit Q4.28. Mix dimensions must match the summed
input channel count. Runtime render/encoder errors remain explicit. The output
path is not opened until parsing, subset checks, connection validation,
resource checks, and rendering finish.

Checked-in examples:

- [`sine_project.json`](../examples/early_cli/sine_project.json): E1 baseline.
- [`sine_gain_project.json`](../examples/early_cli/sine_gain_project.json):
  Sine followed by Gain.
- [`additive_project.json`](../examples/early_cli/additive_project.json):
  440/880/1320 Hz harmonic sum with per-source Gain and a Mix Matrix.
- [`chord_project.json`](../examples/early_cli/chord_project.json): static
  C4/E4/G4 Sine chord mixed as mono audio; this does not add Sequence,
  Tuning, or pitch resolution.

Integration tests also exercise fan-out, reordered Node object members,
Runtime-equivalent output, repeatability, cycles, invalid references/ports,
invalid matrix shape and values, aggregate render limits, and output-file
preservation on failure. The supported subset remains deliberately narrow;
this work does not complete Project validation, the Operation Catalog, or
Project CLI execution on WASI/browser WASM.

## E2 temporary design choices

The early Reader now retains only the specified v1 subset in the existing
Model types. It requires a literal Mix matrix, a Mix `Multiple` input array,
and one selected Graph/Output on the CLI, while allowing other Audio Graph
Outputs in the same Graph. Runtime IDs are assigned in sorted Project-ID order
to make lowering independent of JSON object order. Resource limits are
temporary and should be revisited before broader Graph or multichannel use.
The full Reader, Serializer, generic Validator, Project Root, Render Target,
Graph Instances, Control, and Sequence paths remain deferred until an E
workflow needs them.

## E3a Sequence rendering

The native CLI can render a deliberately small Project Format v1 Sequence
subset through the existing `functone-seq` planner, DSP Sine operation, and
PCM24 WAV encoder:

```sh
functone project render examples/early_cli/scale_project.json \
  --graph main --output audio -o scale.wav
functone project render examples/early_cli/ode_to_joy_project.json \
  --graph main --output audio -o ode-to-joy.wav
```

The original E3a subset has one Sequence, one explicit 12-division equal tuning,
one Tempo Map, a single `sequence_renderer` Graph, and a separate
one-Sine Voice Graph. It supports degree and direct-Hz pitches, rational beat
positions, durations and gates, authored amplitudes, and the Renderer
amplitude scale. The first fixtures use 48 kHz, 120 BPM, A4=440 Hz, and
monophonic notes. The scale is eight quarter notes (192,000 frames); the
Ode to Joy excerpt is four 4/4 bars (384,000 frames), including a dotted
quarter and eighth note in bar four. The Runtime resolves pitch and beat
positions. The CLI does not synthesize frequency lists or frame schedules in
place of those Project fields.

Current temporary CLI limits are 1,024 Notes, 8,000,000 output frames,
16,000,000 cumulative Voice frames, and 64 simultaneous rendered Voices.
Release frames count toward output, voice-frame, and overlap preflight. These
bounds protect the current per-note render-and-mix path and are not Project
Format constraints. Envelope-free Notes retain the E3a hard Gate and byte
output behavior. Unsupported Sequences, tunings, Voice Graphs,
Bindings, and Nodes fail explicitly. Project CLI rendering remains
native-only; portable crate WASI/WASM checks are retained.

The `ode_to_joy_project.json` fixture encodes the public-domain melody of the
“Ode to Joy” theme from Beethoven's Symphony No. 9, fourth movement. It uses
the opening melody as stated for this milestone, transposed to C major at a
fixed 120 BPM. The fixture is an original Project JSON transcription from
that public-domain melody; it does not use a modern recording, MIDI, or a
third-party arrangement.

Integration tests compare the rendered scale and excerpt byte-for-byte with
voices directly planned using `functone-seq` and generated with the existing
DSP Sine operation, verify the expected note pitches and frame spans, and
check repeated output in the same environment. E1 and E2 Graph paths remain
available. E3a intentionally adds no implicit envelope.

## E3b polyphony and envelopes

E3b uses the existing `NoteSequence::render_with` path to sum overlapping
per-note voices. Same-start notes, repeated pitches, independent starts,
durations, gates and note amplitudes work with rests. There is no automatic
normalization, compressor, or limiter. The Twinkle fixture contains an
eight-bar C-major melody with an original simple three-note chord backing:

```sh
nix build .#functone
./result/bin/functone project render \
  examples/early_cli/twinkle_star_project.json \
  --graph main --output audio -o /tmp/functone-twinkle.wav
./result/bin/functone info /tmp/functone-twinkle.wav --json
```

The fixture uses 48 kHz, fixed 120 BPM, 12-TET A440, Sine voices, per-note
amplitudes, a 240-frame (5 ms) linear Attack, and a 2,400-frame (50 ms)
linear Release. The narrow early Sine Voice subset expresses these as paired
Voice arguments `envelope_attack_frames` and `envelope_release_frames`, with
matching `frame_count` Parameters. These are ordinary Project v1 literal
arguments consumed by the limited CLI path; they do not add Project Format
fields or change the general Note Gate contract. Both must be explicitly
present and positive; Attack may not exceed any Note Gate. When absent, the
E3a waveform is unchanged.

The existing DSP `Envelope` and `control_gain` apply an amplitude curve per
voice: zero at onset, linear Attack, unity until Gate end, then linear Release
to a zero-valued endpoint. The existing Sequence Runtime retains and mixes
the resulting positioned tails; output extent includes the final tail. The
paired `frame_count` arguments are a bounded Sequence Renderer Voice feature,
not general Project Format Envelope fields. Envelope-free Projects retain
their previous output. See the runnable GM Instrument envelope example at
[`examples/authoring/gm_electric_piano_envelope.json`](../examples/authoring/gm_electric_piano_envelope.json)
and the [AI Authoring Guide](AI_AUTHORING_GUIDE.md).

The eight-bar Twinkle Sequence spans 32 quarter-note beats, or 768,000 frames
at 48 kHz and 120 BPM. Its last Gate ends at that boundary; the 2,400-frame
Release plus the explicitly rendered zero endpoint produce 770,401 frames.
This is the intended half-open audio extent through the endpoint sample, not
an off-by-one error.

“Twinkle, Twinkle, Little Star” is a public-domain melody. This fixture
authors its familiar melody directly and adds an original C/F/G chord
accompaniment; it uses no modern recording, MIDI, or copyrighted arrangement.
See [`twinkle_star_project.json`](../examples/early_cli/twinkle_star_project.json).
Full ADSR, general Control graphs, arbitrary Voice Graphs, and broader
Sequence composition remain outside E3b.

## E3c multi-Node Voice Graphs

The Sequence Renderer now evaluates one ordinary Project v1 Voice Graph for
each planned Note. The bounded reader retains the Voice `GraphDefinition`, its
Audio Output, typed `f64`/`frame_count` Parameters, and Voice Arguments. The
CLI resolves literal or current-Note Field values, then lowers supported
Primitive Nodes through the existing `AudioGraph` and `AudioOp::{Sine, Gain,
Mix}` implementations. Node IDs are assigned in sorted order, Node Output
bindings may fan out, Mix preserves its ordered `Multiple` inputs, and Runtime
connection/cycle checks validate the resulting DAG. The Project crate remains
independent of Runtime crates.

Supported Voice Graph content remains deliberately narrow: mono Sine, Gain,
and one-row `mix_matrix`; same-Graph Node Output bindings; `f64` and
`frame_count` Graph Parameters; and literal or NoteField arguments. Primitive
scalar Parameters may use literals, Graph Parameter references, or direct
Voice NoteFields. Graph Inputs, Graph Instances, Control bindings, arbitrary
Operations, multichannel Voice output, and Parameter defaults/constraints are
rejected. The established `frequency_hz`, `amplitude`, and `frames`
Parameters retain their NoteField contract; `frames` is sourced from
`gate_frames`.

E3b's explicit paired `envelope_attack_frames` and
`envelope_release_frames` Voice arguments remain the bounded envelope
selection mechanism. Both arguments must be supplied as positive decimal
strings and declared as matching `frame_count` Voice Graph Parameters; Attack
must not exceed any Gate in the Renderer. The existing DSP Envelope and
`control_gain` wrap the rendered Voice Graph. For the supported GM Instrument
path, a source `frames` argument that follows `gate_frames` is extended to the
Voice extent when this Envelope is selected. The Renderer applies the
amplitude curve and retains the resulting positioned Release tail. This is
not a general Project Format Envelope or Control Graph implementation.

For GM Percussion, a paired positive Attack/Release Envelope is accepted when
the Voice Graph `frames` argument follows `gate_frames`. In that case the
source receives the resolved Voice extent, `Gate + Release + 1`; the last
frame is the zero endpoint. A literal `frames` value, even one equal to a
particular Note's Gate, is not expanded. Other extent mismatches remain errors.
The source generator receives the extended frame count, and some GM
Percussion presets produce a different pre-Gate prefix at different requested
lengths; no cross-length prefix identity is promised. Envelope-free output
and the raw source cache identity remain based on their actual generation
inputs. The Envelope is renderer-wide, not per Note. No general click
threshold is defined; use listening and controlled before/after comparisons
where available.

The new [`additive_voice_project.json`](../examples/early_cli/additive_voice_project.json)
uses a Note-following Sine, a second fixed 660 Hz Sine layer, Gain, and Mix;
the integration test verifies both components for notes at C4, E4, G4, and
C5. Project Format v1 and the current Catalog provide no arithmetic
expression that multiplies a Note frequency by a harmonic ratio. Therefore
this example demonstrates layered multi-Node Voice execution, not a
transposing harmonic series. Harmonic-ratio expressions are deferred rather
than added as an E3c-only expression language.

[`bach_prelude_846_project.json`](../examples/early_cli/bach_prelude_846_project.json)
contains a four-bar transcription of the upper staff of J. S. Bach's Prelude
1 in C, BWV 846: the opening eighth rest and repeated G/C/E, A/D/F, G/D/F,
and G/C/E arpeggio figures. The source is the Mutopia score
[`wtk1-prelude1.ly`](https://www.mutopiaproject.org/ftp/BachJS/BWV846/wtk1-prelude1/),
identified there as Public Domain (Mutopia-2011/09/12-5; score by Tobias
Erbsland). The fixture uses a 120 BPM tempo and our own layered-Sine timbre,
amplitudes, and envelope; it does not use a modern recording or MIDI.

Both projects use the native command:

```sh
functone project render examples/early_cli/additive_voice_project.json \
  --graph main --output audio -o additive-voice.wav
functone project render examples/early_cli/bach_prelude_846_project.json \
  --graph main --output audio -o bach-prelude.wav
```

The existing temporary 1,024 Note, 8,000,000 output-frame, 16,000,000
cumulative Voice-Graph node-frame, and 64 simultaneous Note limits remain CLI
safety bounds, not Project Format constraints. Voice Graphs are limited to
256 Nodes and 256 connections. Sequence Rendering remains native-only.
E3d Sequence composition is complete. DSP Suite Integration remains planned
after E3d and before E4. Allocation Verification and F-H3G8A-01 remain
paused/Open.

## E3d multi-part sequence composition

The bounded Project v1 reader now accepts multiple Sequence Definitions and
multiple top-level `sequence_renderer` Nodes in one selected Graph. Each
Renderer chooses its own Sequence and Voice Graph; multiple Renderers may
share a Voice Graph. The supported Voice subset remains the E3c mono
Sine/Gain/one-row-Mix path with NoteField arguments and the paired E3b
frame-domain envelope arguments. Top-level `gain` and `mix_matrix` Nodes can
combine Renderer outputs. A multi-row Mix Matrix can create Stereo output
from Mono parts; coefficient order follows the authored `Multiple` binding
order and the existing Runtime Mix contract.

The reader accepts up to 256 Sequence Definitions and 257 Graph Definitions,
and caps referenced Voice Graphs at 1,024 aggregate Nodes. It expands
Sequence Instances with `start`, positive rational
`time_scale`, degree `transpose`, finite `amplitude_scale`, and positive
`repeat`. It checks missing references, cycles, rational overflow, and a
32-level expansion limit across Project Sequence definitions. Expansion
preserves authored Notes before child
Instances, child Instance order, and ascending repeat order. Notes are never
cropped to Sequence length. Voice release tails and logical Sequence extent
are combined by the existing positioned-audio Mix behavior; the output range
is the union of the part extents. There is no time stretching, looping of
shorter rendered audio, normalization, or implicit fade.

Render the composition example:

```sh
nix run . -- project render examples/early_cli/multi_part_project.json \
  --graph main --output audio -o /tmp/functone-multi-part.wav
nix run . -- info /tmp/functone-multi-part.wav --json
```

The fixture has a two-repeat phrase Sequence and a shorter counterline, three
Renderers, two Voice Graph definitions (one shared by two Renderers), and a
two-row Stereo matrix. It produces 48 kHz, 192,000-frame PCM24 Stereo WAV.

The [`bach_invention_772_project.json`](../examples/early_cli/bach_invention_772_project.json)
fixture contains a simplified four-bar, two-part C-major excerpt based on the
opening subject of J. S. Bach's *Invention No. 1*, BWV 772. Bach's composition
is public domain; the historical Bach-Gesellschaft score is catalogued as
public domain in the [IMSLP Inventions collection](https://imslp.org/wiki/15_Inventions_BWV_772-786_%28Bach%2C_Johann_Sebastian%29).
The fixture uses an independently chosen fixed 96 BPM tempo, sine voices,
amplitudes, Stereo balance, and frame-domain Attack/Release. It does not use a
recording, MIDI file, or modern arrangement. Render it with:

```sh
nix run . -- project render \
  examples/early_cli/bach_invention_772_project.json \
  --graph main --output audio -o /tmp/functone-bach-invention.wav
nix run . -- info /tmp/functone-bach-invention.wav --json
```

Both examples render PCM24 Stereo at 48 kHz. The Bach excerpt's four-bar
logical extent is 480,000 frames at 96 BPM; its final upper Voice Release and
zero endpoint extend output to 480,301 frames. E3d caps the Project at 1,024
expanded Notes across all Renderers, 8,000,000 output frames, 16,000,000
cumulative Voice-Graph node-frames, aggregate Sequence Renderer frames, and
composed intermediate channel-frames, 64 simultaneous Notes, 256 selected-
Graph Nodes/connections, 1,024 aggregate referenced Voice Graph Nodes, and 32
levels of Sequence Instances. These are
Early CLI safety bounds, not Project Format constraints.

Sequence Defaults, multiple Tuning/Tempo Maps, Graph Instances, Graph Inputs,
arbitrary Operations/Bindings, polyphonic Voice Graph channel output,
complete Target semantics, and Project CLI execution on WASI/browser WASM
remain unsupported. Sequence Instance expansion is currently implemented in
the CLI projection; it does not complete the general Project Resolver or
Serializer. DSP Suite Integration remains the next planned milestone before
E4. H.3g.8b.2 Step 3 remains paused and F-H3G8A-01 remains Open.

## DSP Suite Runtime and Project integration (D1–D2)

The DSP Suite branch has been merged with its 70-commit development history.
The existing Runtime now contains its added synthesis and processing
operations, typed source/effect presets, GM-name synthesis helpers, and the
`functone-analysis` workspace crate. Runtime availability does not imply
Project or CLI support: the bounded Early CLI accepts its E1–E3d subset,
`harmonic_stack`, MP2c `oscillator`, seeded `noise`, and the D3 preset
Operations described below. Other DSP
Suite Operations remain explicitly unsupported by the Project reader/lowerer.

`harmonic_stack` is a mono Pure DSP operation that sums harmonic partials.
Its Project subset requires literal `partials` (`u32`, 1–64), `rolloff`,
`decay_rate_per_second`, and `phase_cycles`; `frequency_hz`, `amplitude`, and
`frames` may be supplied by Voice Graph Parameters/NoteFields. Project
`amplitude` is checked and quantized at the Q4.28 boundary. Project sample
rate is injected. The same ordinary operation lowering is used for a direct
Graph and a per-Note Voice Graph, so the base pitch follows each Note without
Sequence Renderer-specific instrument code.

The reader and lowerer cap one node at 8,000,000 frames, partial count at 64,
and total HarmonicStack work at 32,000,000 partial-frames per Project render.
These are temporary Early CLI resource limits, not Project Format limits.
The Runtime's analytic f64 partial calculation is classified Pure and each
output is quantized once to Q4.28. The `harmonic_stack_project.json` fixture
renders one second of 12-partial A440; `harmonic_stack_voice_project.json`
keeps the Bach Prelude fixture's note data and changes the Voice Graph to a
12-partial HarmonicStack. Both use the standard command:

```sh
nix run . -- project render \
  examples/early_cli/harmonic_stack_project.json \
  --graph main --output audio -o /tmp/functone-harmonic-stack.wav
nix run . -- project render \
  examples/early_cli/harmonic_stack_voice_project.json \
  --graph main --output audio -o /tmp/functone-harmonic-stack-voice.wav
nix run . -- project render \
  examples/early_cli/mp2c_basic_oscillator_chiptune.json \
  --graph main --output audio -o /tmp/functone-mp2c-chiptune.wav
```

## MP2c Basic Oscillator

The `oscillator` Operation exposes Triangle, Square, Sawtooth, and Pulse with
one shared schema. A `waveform` enum is required; `frequency_hz` and `frames`
are required; `amplitude` defaults to `1.0`, `phase_cycles` to `0.0`, and Pulse
`duty_cycle` to `0.5`. The operation is mono, starts at frame zero, and uses
the Project sample rate. See the complete parameter and numeric contract in
[`OPERATION_CATALOG.md`](OPERATION_CATALOG.md#oscillator-mp2c-early-cli-subset).

Example direct Graph Node:

```json
"triangle": {
  "kind": "primitive",
  "op": "oscillator",
  "parameters": {
    "waveform": { "kind": "literal", "value": "triangle" },
    "frequency_hz": { "kind": "literal", "value": 110.0 },
    "amplitude": { "kind": "literal", "value": 0.4 },
    "frames": { "kind": "literal", "value": "48000" }
  },
  "inputs": {}
}
```

Inside a Sequence Voice Graph, bind `frequency_hz`, `amplitude`, and `frames`
to the existing NoteFields. `waveform`, phase, and duty remain Voice Graph
literals. The `examples/early_cli/mp2c_basic_oscillator_chiptune.json` fixture
uses a Triangle bass, a 25% Pulse lead, GM percussion, simultaneous Notes,
and a repeated Sequence. Noise is also accepted as an existing seeded Source
(`seed` and `frames` are decimal strings) and remains deterministic/Exact.
Basic waves use an integer phase accumulator but derive its increment from
Q32.32-rounded `f64` frequency, so the operation is Pure. They are deliberately
band-unlimited; high harmonics may alias. Existing `sine` behavior and preset
waveform implementations are unchanged. Preflight checks these values and
frame budgets without generating samples.

KarplusStrong remains available through the typed source presets described in
D3; the separate `karplus_strong` Operation still has no general Project
contract. Existing DSP source references and licenses are retained in the
merged modules and preset documentation.

D0 and D1–D2 are complete, followed by D3 — Parameter Collection and Preset
Integration. Allocation Verification remains paused; H.3g.8b.2 Step 3 is not
advanced and F-H3G8A-01 remains Open.

## MP2d One-shot WAV Samples

The Early CLI accepts a narrow one-shot sample path using existing Project
Assets and Sequence timing. Declare a WAV Asset at the Project root, then add
`samples` entries to a Sequence; each entry has only an `asset` ID and rational
quarter-note `start`. A `sample_renderer` Graph node selects that Sequence.
This avoids dummy Pitch, Duration, Gate, or Voice Graph data:

```json
{
  "assets": {
    "cymbal": {
      "kind": "audio",
      "path": "assets/cymbal.wav",
      "format": "wav",
      "file_hash": "sha256:<64 hex digits>"
    }
  },
  "sequences": {
    "hits": {
      "length": "4/1",
      "notes": [],
      "samples": [
        { "asset": "cymbal", "start": "1/2" },
        { "asset": "cymbal", "start": "5/2" }
      ],
      "instances": []
    }
  },
  "graphs": {
    "main": {
      "nodes": {
        "samples": { "kind": "sample_renderer", "sequence": "hits" }
      }
    }
  }
}
```

The example is a fragment; a full Project still supplies Format v1 settings,
Tuning, Tempo Map, Graph Output, and the other required structures. Render it
with the ordinary CLI:

```sh
functone project validate examples/early_cli/one_shot/functone.json
functone project render examples/early_cli/one_shot/functone.json
functone info examples/early_cli/one_shot/functone.wav --stats
```

`start` is a Rational beat position and maps through the existing Tempo Map
`frame_at` conversion, including ties-to-even rounding. Sequence Instances
apply their existing onset, repeat, time-scale, and amplitude-scale transforms;
time-scale changes event spacing only, not playback speed. A WAV plays every
decoded frame at the Project sample rate. Its extent extends the output beyond
the Sequence's logical length if required; it is never cropped by note gate or
Sequence length, and an invalid/overflowing extent is rejected. Simultaneous
placements are summed by the existing Q4.28 Mix path. Use the graph's existing
Gain and Mix Matrix nodes to change level or pan.

The native CLI resolves `AssetPath` relative to the directory containing the
Project file, not the process working directory. It reads referenced Assets
once per render, calculates SHA-256 over raw WAV bytes, checks `file_hash` when
present, then decodes that same byte vector. If the hash is omitted, the
resolved decoded PCM content remains the source identity for that render; no
hash is written back to the Project. A 64 MiB aggregate encoded-Asset limit
and existing intermediate-channel-frame limits apply. File I/O and hashing
stay in the native CLI; immutable decoded planar Q4.28 PCM feeds the existing
one-shot Sampler at one-to-one rate, then uses existing Mix operations.
Project paths and Asset IDs do not enter the audio key independently of the
resulting PCM. The existing Sampler's `Pure` classification is preserved on
the rendered source, and cache identity follows positioned decoded PCM
content rather than the external path.

Supported input is RIFF/WAVE integer PCM16 or PCM24, Mono or Stereo, with a
sample rate exactly matching `settings.sample_rate`. Other rates, channels,
formats, missing files, hash mismatches, malformed WAVs and path escapes fail
explicitly before the output file is replaced. This Early CLI path does not
resample, pitch-shift, time-stretch, loop, or apply an envelope. One Sequence
may contain Notes and Samples; a Sample Renderer processes its sample events,
while the regular Sequence Renderer processes Note Events. Separate renderers
may feed existing Mix Matrix Nodes. The practical fixture
[`one_shot/functone.json`](../examples/early_cli/one_shot/functone.json)
uses an independently generated short PCM16 file and includes its SHA-256;
it combines repeated GM Kick/Snare/Hi-hat Notes with two one-shot placements.
The included WAV is 48 kHz Mono, 9,600 frames, PCM16, SHA-256
`caa8c94b81eeff65d25f04ce8cc08f6fa75ee4b8af903805baf9f820b16552cf`.
The fixture renders 192,000 frames of Mono PCM24 at 48 kHz. Its output SHA-256
is `33101ccbda176f6472523fbd8a58ad700c28a7aa78a5839b1d81458b290ad1fa`,
sample peak is `0.66727042` (`-3.51396251 dBFS`), RMS is `0.06672985`
(`-23.51359711 dBFS`), full-scale count is zero, and 81,646 samples are exact
zero. Repeated renders were byte-identical. Integration checks also cover
Project-relative resolution when the Project is outside the process working
directory, PCM16/PCM24 Asset decoding, hash mismatch, and preservation of an
existing output file on error.

This is a bounded Early CLI resolver, not the general Project Asset system.
Arbitrary `audio_source` and `asset_sampler` Nodes, mixed sample rates,
streaming decode, full Asset management and portable file resolution remain
unsupported. Preflight reads and decodes the needed file to establish exact
extent and resource requirements but does not render sample or effect audio.

### Preset and GM access (D3)

The CLI catalog is generated from the DSP crate's typed preset ID arrays. It
contains 128 GM instrument entries (`gm:001`–`gm:128`), 47 GM percussion
entries (`drum:035`–`drum:081`), 26 source presets, and 30 effect presets
(231 entries total). MP12d adds nine fixed guitar/Wah and saturation presets;
use `presets info effect:ID --json` to inspect their typed fixed settings.
Program numbers are one-based; drum IDs are GM percussion note numbers. These
names identify Functone's own deterministic synthesis definitions and do not
promise standard Sound Set audio compatibility.

```sh
nix run . -- presets list
nix run . -- presets list --json
nix run . -- presets info gm:025 --json
nix run . -- presets info source:karplus_nylon --json
```

Project Operations are `gm_instrument`, `gm_percussion`, `source_preset`, and
`effect_preset`. GM instrument uses `program_number` (u32 1–128), optional
literal `model_version` (u32, default 1), `frequency_hz`, `velocity`
(normalized [0,1]), and `frames`; a Voice may omit velocity to use Note
amplitude as velocity. Version 1 is the original implementation for every
Program. Version 2 is currently supported by Programs 25–29 and 33–35;
unsupported Program/version pairs are rejected, with no fallback. See the
[`gm_guitar_model_versions.json`](../examples/authoring/gm_guitar_model_versions.json)
comparison Project, the
[`gm_selected_instrument_models.json`](../examples/authoring/gm_selected_instrument_models.json)
Project and [MP10c measurements](../benchmarks/mp10c/README.md).
The Program and model version selections are typed literals. Direct Graph use of GM percussion retains fixed literal
`note_number` (u32 35–81), velocity, and frames. MP1 also supports a GM
percussion `Pitch` in Sequence Notes, encoded as
`{"kind":"gm_percussion","value":38}`. In a Sequence Voice Graph,
`gm_percussion.note_number` may bind to the typed
`gm_percussion_note_number` NoteField; the same Voice Graph can therefore
render a mixed kit. This Pitch is a Catalog note number, not a frequency or
Tuning degree; a nonzero Sequence Instance transpose is rejected. Zero
transpose and existing fixed literal selections remain valid. The
`gm_percussion_sequence_project.json` fixture demonstrates concurrent kick,
snare, and hi-hat hits, Velocity from Note amplitude, and a repeated Sequence
Instance. Drum selection does not imply MIDI Channel 10. Source presets use a
stable `preset_id`, frequency, and
frames. Effect presets use a stable `preset_id`
and one audio input, except `vocoder_talking_synth`, which requires two
ordered Audio inputs. Existing typed preset defaults, seed choices, effect
tail, channel, and length behavior are retained. Preset internals are not
individually overrideable in this subset. `stereo_fdn_reverb_small_room`,
`stereo_fdn_reverb_chamber`, `stereo_fdn_reverb_hall`, and
`stereo_fdn_reverb_plate_style` accept Mono or Stereo and always output
Stereo. Plate Style aims for a brighter decay; it does not model a physical
metal plate. These effects preserve input frame extent, so put `audio_pad`
before a Stereo FDN effect when a longer tail is required. A Stereo Voice
output still requires a Stereo Sequence Renderer and cannot use per-note Pan.

Render the practical mixed-kit example with:

```sh
nix run . -- project render \
  examples/early_cli/gm_percussion_sequence_project.json \
  --graph main --output audio -o /tmp/functone-drum-kit.wav
```

The 13 `ipa_vowel_*` Source Presets are static three-Formant `FormantSynth`
definitions. `presets info source:ipa_vowel_i --json` (substitute another ID)
exposes each IPA symbol, F1–F3 center frequencies, shared synthesis bandwidths
and gains, and a data-basis label. Twelve English-category centers are adult-
male reference means reproduced in a secondary table; `/ə/` is an explicit
estimate. They are a compact reference catalog, not complete language,
dialect, or speaker models. All 13 support the existing NoteField F0 Pitch
Curve and remain Mono. See the
[`ipa-vowel-catalog` example](../examples/authoring/ipa_vowel_catalog_comparison.json)
and [MP9a record](MP9A_COMPLETION.md).

### MP9b Formant Curve generation

To create an existing Note `formant_curve` array from any two IPA catalog
entries, use the JSON-only helper:

```sh
functone presets formant-curve \
  --from source:ipa_vowel_script_a --to source:ipa_vowel_small_i --json
```

The exact rational defaults are `transition-start=2/3` and
`transition-end=1/1`. The generated array starts with the first vowel at
`0/1`, repeats it at the transition start, and places the second vowel at the
transition end. If start is `0/1`, it is not duplicated. A transition end
before `1/1` holds the final snapshot for the rest of Gate and Release. The
helper writes JSON only and does not alter a Project. It accepts only IPA
`source:ipa_vowel_*` IDs, including the same ID at both ends.

`formant_curve` is applied only when a Note's Voice Graph contains exactly one
explicit `formant_synth`. It replaces that Source's Voice-local keyframes for
the Note. It can be combined with `pitch_curve` and `amplitude_curve`; Pitch
Curve changes glottal F0 while the Formant Curve moves resonances. The
[five-transition example](../examples/authoring/ipa_diphthong_formant_curves.json)
shows approximate `/aɪ/`, `/aʊ/`, `/ɔɪ/`, `/eɪ/`, and `/oʊ/` transitions using
one FormantSynth Voice Graph. These are synthesis approximations from the
static catalog, not complete language, dialect, or speaker models. See the
[MP9b record](MP9B_COMPLETION.md).

GM velocity is normalized intensity, not a universal equivalence between
Project amplitude and MIDI velocity. Values outside [0,1] are rejected. GM
rendering and source preset generation use deterministic existing functions
and explicit fixed seeds where needed. Their implementation and defaults are
associated with the checked-out Git revision; no cross-revision preset
compatibility or cache reuse is promised. The Runtime's content/operation
Render Key behavior is unchanged.

The D3 tests originally covered the catalog's 198-entry revision. E4c added
Preview dispatch for the then-current 21 Effect Presets. MP12d extends this
coverage to 30 effects and 231 total IDs, and checks the nine new Effect
Preset previews against their equivalent explicit Operations. Unrestricted per-operation Parameters, full
Project validation, and the other DSP Suite Operations remain unsupported.
Allocation Verification remains paused and F-H3G8A-01 remains Open.

### AI1a Operation and Preset Discovery

`operations list` continues to list only the Operations accepted by the
current Early CLI Project reader. Its human output and JSON array fields
(`id`, `summary`, `project_cli_supported`) are stable. `operations info ID`
keeps the earlier summary fields and adds a version 1 `descriptor` in JSON.
The descriptor gives typed Parameter descriptions (required/optional state
per context, default state, units, numeric bounds where expressible, enum
values and binding forms), Ports and conditional/multiple/channel contracts, execution
contexts, intrinsic reproducibility classification, limitations and a node
fragment. `catalog_defined` means the effective class depends on the selected
typed preset/runtime implementation; it is not an additional Exact/Pure/Impure
class. Parameter and Port prose calls out coupled/context-sensitive constraints
that are not represented as a complete machine-checkable schema. Always run
`validate` on the enclosing Project.

```sh
functone operations list --json
functone operations info compressor --json
functone presets list --kind gm --search piano --json
functone presets list --kind percussion --json
functone presets list --kind source --json
functone presets list --kind effect --json
functone presets info effect:vocoder_talking_synth --json
```

Preset kinds are `gm`, `percussion`, `source`, and `effect`. `--search TEXT`
matches a case-insensitive substring of stable ID or name; kind and search may
be combined, and no matches yield `[]`. The original entries retain their
relative order and per-entry structure; the four Stereo FDN IDs are appended.
Preset info extends its prior
JSON record with a factual description, related Operation, contexts, channel
notes, exposed override limits and an illustrative primitive-node fragment.
The fragment is not a complete Project; some Operation examples require graph
sources and valid output connections. Preset internals remain non-overrideable.

The descriptor table is typed but intentionally lives in `functone-cli`: the
Project/Runtime unified Operation Registry remains future work. The existing
Reader/Lowering logic remains the acceptance authority, and an integration
test sends each Operation example through actual Early CLI Preflight. This
guards supported examples and descriptor coverage without claiming exhaustive
constraint equivalence or replacing AI1b Project Format discovery.

### AI1b Capabilities, Project Schemas, and Examples

The native CLI provides a compact current-feature inventory and offline
Draft 2020-12 Schemas for the supported Early CLI subset:

```sh
functone capabilities --json
functone schema list --json
functone schema project > project.schema.json
functone schema graph
functone schema sequence
functone examples list --json
functone examples show minimal > new-project.json
```

Capabilities reports 32 supported Operation IDs, 231 Presets (128 GM, 47 GM
percussion, 26 source, 30 effect), the supported musical/audio features, range
semantics, Resource Profile discovery, and available authoring/discovery
commands. It does not embed all Operation or Preset details; use the AI1a
commands for those records. `examples list` reports metadata and byte length
without including the Project bodies. `examples show` writes one complete
embedded Project. Shell redirection can overwrite existing files, so use a new
target path.

`schema project`, `graph`, and `sequence` emit ordinary Schema JSON, not a CLI
envelope. Operation IDs and Parameter names/types are drawn from the AI1a
descriptors. The schemas cover structural Project v1 forms accepted by the
Early CLI, but are deliberately not a complete M5.1 schema: Reader-selected
paths differ, and Schema does not resolve references, enforce all Binding or
topology conditions, inspect files, run Preflight, or prove Render success.
Always run `validate`. See [`PROJECT_SCHEMA.md`](PROJECT_SCHEMA.md) for the
schema scope and responsibility boundary.

The eight embedded examples are `minimal`, `melody`, `polyphonic`,
`arrangement`, `percussion`, `effects`, `tempo`, and `afterglow`. They are
self-contained Projects with no external asset dependency and are exercised
through validate and render by the AI1b CLI integration tests.

### AI1c Discovery-driven authoring trial

AI1 is complete. The new
[`Frequency of Blue` trial](../examples/ai1c_trials/README.md) demonstrates a
short Project generated by starting with CLI Examples, narrowing Preset
searches, inspecting only selected Operation/Preset records, consulting the
Sequence Schema for Swing/Ramp shape, then validating and rendering under the
standard profile. The full Project Schema and full Preset list are useful
reference outputs but are not recommended as unconditional first-step inputs;
the Graph Schema is large enough that Example Discovery is a better default
graph reference.

The trial's complete Project and the eight public Examples pass an independent
Draft 2020-12 Validator. At the time of the trial, all 25 Operation and 222
Preset node examples also passed Project Schema validation when embedded in complete Project/Graph
documents; existing descriptor/catalog tests separately exercise their
Reader/Preflight acceptance. Those fragments are not complete standalone
Projects, and structural Schema conformance does not replace Preflight. The
trial's current-agent authoring limitation, validation iterations, standard
Resource use, hashes and one-run timings are recorded with the Project.
AI2a–AI2c and AI2 are complete. AI3a Project Structure, AI3b Musical
Timeline Inspection, AI3c Semantic Project Editing, AI3d Editing Integration,
and AI3 are complete for the bounded Early CLI workflow. AI4a time-domain WAV
analysis, AI4b.1–AI4b.3 analysis, AI4c.1–AI4c.3, and AI4d are complete for
the bounded CLI workflow. AI5 is complete for its current scope (AI5d remains
deferred); AI6a is complete and AI6b is in progress.
H.3g.8b.2 Step 3 remains unstarted, F-H3G8A-01 remains Open, and H.3g,
H.3 and M5.1 remain incomplete.

# AI3a Project Structure Inspection

`project info` remains the compact Project summary and optional selected
render-plan/Preflight view. The new inspection commands are read-only queries
over the bounded JSON parser. They do not lower a Runtime Graph, execute DSP,
run Preflight, modify the input, or guarantee that the Project can render.

```sh
functone project inspect song.json --json
functone project inspect song.json --graph composition --json
functone project inspect song.json --graph composition --node reverb --json
functone project inspect song.json --sequence melody --json
functone project references song.json --sequence melody --json
functone project references song.json --node chorus --json
```

Reports use `inspection_report_version: 1`; reference queries use
`reference_report_version: 1`. Project reports list Definition IDs and
Pointers with counts, plus authored metadata/settings/defaults. Graph reports
include input/output JSON and Node IDs/kinds; a selected Node additionally
includes its authored definition and explicit fields, without applying
Operation defaults. Sequence reports include the authored `length`, `defaults`,
and Note/Instance/Sample definitions in source order. These are Definitions,
not repeat-expanded musical-time Occurrences. No implicit transpose, tempo,
swing, ramp, or repeat expansion is applied.

`project references` reports direct incoming references for Graph, Node,
Sequence, Asset, Tempo Map, or Tuning targets. Supported direct links are
Sequence Instance and Sequence Renderer links to Sequences, Sample placements
to Assets, Renderer links to Voice Graphs/Tempo Maps/Tunings, and Graph
Node-output links. It does not enumerate transitive dependencies or expanded
Occurrences. Duplicate Node IDs across Graph scopes cause an ambiguity error;
select a Node within its Graph with `project inspect --graph ID --node ID`.

Pointers are RFC 6901 locations in the current input JSON, including escaped
keys and array indices. They are navigation aids for the current file, not
persistent IDs. Unknown selectors and incompatible selector combinations
fail explicitly. A structurally readable Project with unresolved references
or excessive render work may still be inspected; the report explicitly says
`renderability: "not_assessed"` and `preflight_run: false`. Parser/structure
errors return an H.1 Diagnostic where available. Inspection does not attempt
recovery after malformed JSON or a malformed required summary structure.

Only the bounded Early CLI Project root is inspected. Reference discovery
currently scans recognized reference field names in that structure; it is not
a general-purpose Project graph query language. Project overview omits full
definitions; request a Graph, Node, or Sequence separately to limit output.
The Frequency of Blue report sizes in the development build were 1,257 bytes
for Project overview, 876 for `main` Graph, 2,073 for `main/room` Node, 16,255
for `piano_phrase` Sequence, and 858 for its direct References. For the
32-bar Jazz fixture, the corresponding selected reports were 2,176 bytes
(overview), 1,114 (`main` Graph), 3,151 (`main/piano` Node), 14,395
(`piano_a` Sequence), and 665 (direct references to `piano_a`). Byte counts
include raw source whitespace retained in selected authored definitions.

# AI3b Musical Timeline Inspection

`project timeline` performs bounded read-only expansion of Note occurrences
using the same Sequence expansion, Swing, amplitude transform, Tuning, and
Tempo Map conversion used by rendering. It does not run Preflight, DSP, or
write files; `renderability` remains `not_assessed`. Without selectors it
returns a summary. Add a range, Renderer, Sequence, or `--all` to return Note
occurrences:

```sh
functone project timeline song.json --json
functone project timeline song.json --range 8s:12s --renderer bass --json
functone project timeline song.json --beats 16:24 --sequence bass_phrase --json
functone project timeline song.json --renderer drums --all --limit 512 --json
```

Seconds/frame ranges reuse render's half-open `[start,end)` conversion and
ties-to-even endpoint rounding. `--beats` accepts integer or Rational
quarter-note beat endpoints, is also half-open, and filters post-Swing
musical positions. `--match overlap` is the default; `--match onset` selects
Notes whose start lies in the range. Occurrence start/end are never clipped to
the query range. `--limit` defaults to 256 and is capped at 8,192; Sequence
expansion additionally remains bounded by the selected Resource Profile's
expanded-note limit. A truncated result has `status: "partial"`, the exact
matching count, and `truncated: true`.

Each Note occurrence includes its source Sequence/Note IDs and exact source
JSON Pointer, the nested Instance path, zero-based `repeat_index`, authored
relative onset, post-transform onset/duration/gate beats, frame endpoints,
and effective frequency or GM percussion number, amplitude, and pan. The
path identifies repeat occurrences within the current Project; it is not a
persistent ID. The summary reports logical Sequence extent and latest Note
duration endpoint separately; it does not claim actual output length including
release tails, effects, or Samples. Sample Placement occurrence listing is
not yet supported. Inspection errors stop expansion and return a failed
versioned report in JSON mode. `project inspect` remains the Definition view;
`project references` reports direct references; `project timeline` is the
bounded performance-time view. None guarantees successful rendering.

AI3a–AI3d and AI3 are complete for the bounded Early CLI workflow. AI4a
time-domain WAV analysis, AI4b.1–AI4b.3 analysis, AI4c.1–AI4c.3, and AI4d
are complete for the bounded CLI workflow. AI5 is complete for its current
scope (AI5d remains deferred); AI6a is complete and AI6b is in progress.
H.3g.8b.2 Step 3 remains unstarted, F-H3G8A-01 remains Open, and H.3g,
H.3, and M5.1 remain incomplete.

## AI4a Time-domain WAV Analysis

`functone analyze FILE` reads one standalone PCM16 or PCM24 RIFF WAV without
changing it. It does not require a Project, decode another WAV format, or
resample. JSON mode returns `analysis_report_version: 1`, the SHA-256 of the
whole input WAV, its metadata, the selected half-open WAV-frame range,
decoded-Q4.28 measurements, silence regions, and optional windows. Whole-file
statistics are calculated over all channels and samples (not a mono downmix).
Peak positions are absolute frame offsets in the input WAV; ties select the
earliest frame, then the lowest channel index. Full-scale count means samples
that encode back to a PCM rail; it is not a clipping diagnosis.

```sh
functone analyze song.wav --json
functone analyze song.wav --window 1s --json
functone analyze song.wav --range 8s:12s --window 0.1s --json
functone analyze song.wav --range 384000f:576000f --window 4800f \
  --silence-threshold-dbfs -50 --min-silence-duration 0.2s --json
```

Range endpoints and lengths accept decimal seconds with `s` or nonnegative
integer frame counts with `f`. Range is `[start,end)` and must fit the WAV;
endpoint seconds use the existing ties-to-even conversion. Windows are
contiguous, non-overlapping and anchored at the selected range start; a short
last window uses its actual frames without padding. `--window` omitted means
`windows: []`. Exact and threshold silence share a minimum duration (default
100 ms, rounded upward to frames). Threshold defaults to -60 dBFS and is
converted to the decoded Q4.28 magnitude using nearest ties-to-even. Silence
regions are clipped to the selected range and remain observations, not
diagnostics or musical judgments.

Analysis is bounded to 64 MiB of whole-file WAV input, 64 channels, 16,000,000
aggregate channel-frames in the analyzed selection, 4,096 windows and 4,096
regions of each silence kind; window channel-statistics records are capped at
32,768. With no `--range`, the whole WAV is the selection and the historical
full-file frame limit applies. With `--range`, only its selected PCM frames
are decoded to Q4.28 and the frame limit is applied to
`(end_frame - start_frame) * channels`. The complete RIFF structure, format,
channel count, sample rate and total frame count are still validated, the
whole file remains subject to the 64 MiB input limit, and the reported SHA-256
is still over the complete WAV bytes. Limits are rejected, never silently
truncated. `functone analyze` reports WAV-local frames only; a
Preview WAV begins at its own frame zero, and no Project-time mapping is
inferred. RMS is not LUFS, Sample Peak is not True Peak, and full-scale count
is not clipping. Numeric analysis alone is not a listening assessment. The
full report contract and earlier bounds are in
[`AI4A_COMPLETION.md`](AI4A_COMPLETION.md); range decode behavior and
compatibility evidence are in [`AI5E_COMPLETION.md`](AI5E_COMPLETION.md).

## AI4b.1 FFT and Band Energy

Spectral analysis is explicitly opt-in and extends Analysis Report v1 without
changing its existing fields:

```sh
functone analyze mix.wav --spectral --json
functone analyze mix.wav --spectral --fft-size 16384 --fft-hop 8192 --json
functone analyze mix.wav --range 8s:12s --spectral --json
functone analyze mix.wav --spectral --spectrum-bins --json
```

FFT sizes are powers of two from 256 to 32,768; Hop is from one quarter to
one FFT size (defaults are 4096 and 2048). `--spectral-peaks` selects 0–64
bin-centered local peaks (default 10). `--spectrum-bins` requests the full
one-sided power arrays; without it, only summaries, bands and peaks are
returned. FFT-specific options without `--spectral` are rejected. The
time-domain `--window` remains independent; it does not request per-window
Spectrum. `--range` selects both analyses.

Each channel uses a periodic Hann window and an unnormalized f64 forward FFT.
Full windows start at the range beginning and advance by Hop; incomplete tail
windows are omitted and reported. A non-empty range shorter than FFT size uses
a periodic Hann of the observed length then zero pads; a one-frame range uses
a unit coefficient to avoid a zero window. Zero padding does not improve
frequency identification. Empty ranges have zero FFT windows and undefined
(`null`) total power. Power is one-sided bin power, not PSD or amplitude
spectrum, normalized by `fft_size * sum(window^2)` and averaged linearly over
windows. The overall channel summary averages channel Power; no mono downmix
is performed. Time-domain RMS need not match spectral Power because coverage,
Hann weighting and overlapping FFT windows differ.

Fixed bands use half-open bin-center membership at 0–20 Hz, 20–60 Hz,
60–250 Hz, 250–500 Hz, 500–2000 Hz, 2000–4000 Hz, 4000–6000 Hz,
6000–20000 Hz and above 20000 Hz. Reports distinguish full, partial and
unavailable coverage; no-bin/above-Nyquist measurements are null rather than
zero. Peak candidates exclude DC; equal-power plateaus use their lowest Bin,
then results sort by descending Power and ascending Bin. Peaks are not pitch,
fundamental-frequency or instrument recognition.

Spectral protections cap FFT windows at 16,384, estimated work at 250 million
`channels * windows * FFT_size * log2(FFT_size)` units, and explicitly
requested total output bins across overall and per-channel arrays at 65,536.
The estimate is a bounded work proxy, not a runtime or memory measurement.
Limits fail instead of silently shrinking FFT size, reducing channels or
truncating data. Full method and regression results are in
[`AI4B1_COMPLETION.md`](AI4B1_COMPLETION.md).

## AI4b.2 Spectral Features and Temporal Spectrum

AI4b.2 extends the opt-in `spectral` section only when requested. It reuses
AI4b.1's per-window FFT powers; it does not run a second FFT pass. Features
come from the average linear-power spectrum across the selected range:
Power-weighted centroid and bandwidth (Hz), 85%/95% rolloff (first bin center
to reach the cumulative Power threshold, no interpolation), and flatness
(geometric mean / arithmetic mean). DC and Nyquist are included. Zero Power
or an undefined spectrum produces `null`; a positive spectrum containing an
exact zero bin has flatness 0.

```sh
functone analyze mix.wav --spectral --spectral-features --json
functone analyze mix.wav --spectral --spectral-window 1s --json
functone analyze mix.wav --spectral --spectral-window 48000f --spectral-detail detailed --json
functone analyze mix.wav --range 8s:12s --spectral --spectral-window 0.1s --json
```

`--spectral-window` partitions the selected half-open WAV range into
non-overlapping intervals. It assigns each existing FFT window by the center
of its observed samples (`start + floor(observed_frames/2)`); padding is not
counted. The FFT window may cross interval boundaries, and interval coverage
reports the hull of its observed samples. Use `--range` for strict bounds.
The last interval can be shorter. An interval with no assigned FFT window is
unmeasured (`null`), not zero. `--window` remains the separate time-domain
envelope partition.

The `temporal.detail` defaults to `compact`, with fixed column names and
numeric rows. `detailed` reports object fields and per-channel measurements;
common measured values have the same results. Spectral Flux is the
normalized-power Total Variation distance between adjacent FFT-window power
distributions. Its range is 0–1; a transition touching a zero-power window is
undefined and is not skipped. Flux is not onset detection. Flux is grouped by
the later window's center interval, without resetting history at interval
boundaries.

Temporal output is bounded to 4,096 intervals, 32,768 channel records, and
262,144 conservative numeric cells. Measured-bin summary scans have a
separate 250,000,000-unit estimate:
`min(interval_count, fft_window_count) * output_record_count * bin_count * 16`
estimated passes. Empty intervals do not incur the per-bin summary estimate.
These are checked output/work proxies, not memory or instruction counts. The
AI4b.1 FFT work estimate remains in force and does not count every Flux or
summary operation. Limits reject requests rather than coarsening intervals,
changing FFT settings, dropping channels or truncating rows. No interval bin
arrays are returned. Feature values describe spectra; they do not identify
pitch, instruments, brightness as perceived, or musical quality. Align Sample
Rate, range, FFT size and Hop for comparisons. Full contracts and measurements
are in [`AI4B2_COMPLETION.md`](AI4B2_COMPLETION.md).

## AI4b.3 Loudness and True Peak

The native `analyze` command adds opt-in `--loudness`, `--true-peak`, and
`--loudness-step LENGTH`. Existing reports do not gain either section unless
the corresponding option is requested. The selected decoded PCM16/PCM24 WAV
range is analyzed independently with filter/interpolator state initialized at
the range start; samples outside the half-open range are not supplied to the
meter.

```sh
functone analyze mix.wav --loudness --json
functone analyze mix.wav --true-peak --json
functone analyze mix.wav --loudness --true-peak --json
functone analyze mix.wav --loudness --loudness-step 1s --json
functone analyze mix.wav --range 8s:12s --loudness --true-peak --json
```

Loudness supports mono or stereo only; multichannel layout is not guessed.
Supported Sample Rates are 44.1, 48, 88.2 and 96 kHz. `--loudness-step` must
be an integer multiple of the 100 ms measurement grid. It changes output row
boundaries only; Integrated gating, complete 400 ms Momentary windows,
complete 3-second Short-term windows, and summary maxima use the same
internal grid. No partial loudness window is padded. Temporal positions are
WAV-local exclusive end frames; rows are emitted only at complete requested
steps inside the selected range.

The implementation pins Rust `ebur128` 0.1.11 (MIT, safe Rust API, C API
feature disabled) as an optional `functone-analysis` feature. It computes
Integrated, Momentary, Short-term, sample peak and a custom 48-tap polyphase
True Peak estimate. The meter exposes the final relative-gate passing block
count, but not the number passing only the absolute gate; that field is null
with an explicit explanation. The meter recalculates K-weighting for the
selected supported rate. True Peak uses 4x oversampling below 96 kHz and 2x at
88.2/96 kHz; its interpolation coefficients and arithmetic are f32, its
filter state and edge treatment are library-defined, and it exposes no
defensible peak position. The returned peak is at least the decoded sample
peak. This estimate is not a mathematical continuous-peak guarantee.

Report v1 adds `loudness` and/or `true_peak` only on request. Nulls distinguish
undefined values from measured zero. Loudness status distinguishes too-short
Integrated input from a range with complete blocks but no finite Integrated
result. Momentary/Short-term maxima are sampled on the 100 ms grid. The meter
does not expose absolute-gate passing block count, which remains null rather
than being inferred from a message or final pass count.

Resource checks retain AI4a's 64 MiB input, 64-channel and 16,000,000
decoded channel-frame limits. Loudness temporal output is capped at 4,096
records. True Peak work is estimated as channel-frames × oversampling factor
× 12 taps, capped at 1,000,000,000 work units. This is an algorithmic work
proxy, not an instruction or memory measurement. Requests fail rather than
silently reducing channels, changing Sample Rate or coarsening the report.
Full numeric, interoperability and standards-scope evidence is in
[`AI4B3_COMPLETION.md`](AI4B3_COMPLETION.md).

## AI4c.1 DAG Node Output Render

Render one top-level Audio Node Output by its Project Graph, Node, and Output
Port IDs. Use `project inspect` to discover these IDs and Operation IDs without
rendering first. The current Early CLI Audio Output Port ID is `audio`.

```sh
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --json
functone render examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --port audio -o piano-node.wav --stats --json
functone render examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --port audio --range 8s:12s -o piano-node-range.wav --json
functone analyze piano-node.wav --spectral --spectral-features --loudness --true-peak --json
```

Node selection requires both `--node` and `--port`, conflicts with Graph
`--output`, requires an explicit new `-o` destination, and rejects `--preview`.
Full and Exact Range are supported; Exact Range evaluates the Node Output in
full and encodes the half-open Frame interval directly from Q4.28, after
checking the Node's own extent. The exact slice uses the same PCM encoding as the full output. The
output keeps the Node's Sample Rate, channel count and native Frame extent;
there is no format conversion to match the final Graph Output. Current
top-level Primitive, Sequence Renderer and Sample Renderer Audio Outputs are
available as `audio`; Graph Instance and non-Audio taps are outside the Early
CLI subset.

The Runtime evaluates the selected node as a DAG Root, retaining the upstream
Audio/Control/Sidechain dependencies. This observes the graph's signal; it is
not Solo Render, Source Separation, or Mix Contribution. The Sequence path
materializes the configured Sequence/Sample source buffers before Root
evaluation, and reports the existing full Project Preflight Resource plan.
Node Output time origin is frame zero in this subset. Output statistics from
`--stats` describe the encoded WAV. `node_output.internal_sample_peak` and
`pcm_out_of_range_count` describe the pre-encoding Q4.28 samples for the actual
output range. The latter counts samples whose ties-to-even PCM conversion
would exceed a PCM rail before the existing encoder's clamp; it is not the
time-domain Full-scale Count and does not indicate prior DSP saturation.

Node Output and final Output WAVs need not sum back to the mix: downstream
effects, nonlinear processing, shared dependencies, fixed-point arithmetic,
and PCM conversion affect their relationship. This milestone adds no fixed
Track model. Multiple outputs, shared-work semantics and manifests are AI4c.2.
Full details and measurements are in
[`AI4C1_COMPLETION.md`](AI4C1_COMPLETION.md).

## AI4c.2 Multi-output Node Tap Render

Submit an offline, versioned Stem Request to evaluate several top-level Audio
Node Outputs within one CLI invocation. Project preparation, Composition
source buffers, graph lowering, and Runtime cache are shared where applicable.
Request order determines output and Manifest order. Each result is a `node_tap`
of the original DAG, not Solo Render, Mix Contribution, or a fixed Track.

```sh
functone schema stem-request
functone stems render examples/ai1c_trials/frequency_of_blue.json \
  --request stems.json --output-dir stems-output --format pcm24 --stats --json
functone stems render examples/ai1c_trials/frequency_of_blue.json \
  --request stems.json --range 8s:12s --output-dir stems-range --json
functone analyze stems-output/piano.wav --spectral --loudness --true-peak --json
```

The Request schema is CLI-only and is not part of Project Format. IDs are
restricted to 1–64 ASCII letters, digits, underscore, or hyphen; paths are
derived as `<id>.wav`. Output directories must be new. The command supports
Full or common Exact Range renders, PCM16/PCM24, standard/large profiles, and
optional encoded-WAV statistics. Preview is rejected. A Version 1
`manifest.json` records request order, hashes, output shapes, internal Q4.28
peak and pre-clamp PCM out-of-range counts. It is published last as the
completion marker. This prevents ordinary failed runs from appearing complete,
but does not claim whole-directory crash atomicity or durable publication.

Outputs retain each Node's channel count and frame extent. They may differ in
length; no padding, resampling, alignment, gain, or normalization is applied.
The Manifest marks reconstruction `not_guaranteed`: arbitrary Node Taps may
overlap, include shared effects or dependencies, and undergo nonlinear DSP,
fixed-point quantization, saturation, and PCM conversion. A stem ID or Node
name does not imply musical role.

## AI4c.3 Stem Manifest Analysis

Analyze completed `manifest.json` artifacts into a new directory. The command
validates the strict Manifest v1 structure and, for each selected WAV, verifies
its Manifest-relative filename, file size, SHA-256, PCM encoding, sample rate,
channel count, and frame count before passing the same bytes to the existing
analysis pipeline. `--stem` may be repeated; results follow Manifest order.
Unselected WAV files are not opened or hash-checked. Analysis Range coordinates
remain WAV-local. Each report separately records the corresponding Node-local
range using the source Stem Manifest's `start_frame`; effect delay and tail do
not identify the originating Note.

```sh
functone stems analyze stems-output/manifest.json \
  --output-dir stem-analysis --spectral --spectral-features \
  --loudness --true-peak --json
functone stems analyze stems-output/manifest.json --stem piano --stem bass \
  --range 8s:12s --spectral --spectral-window 0.1s \
  --output-dir stem-analysis-range --json
functone schema stem-analysis-manifest
functone stems render song.json --request stems.json \
  --output-dir stems-with-analysis --analyze --analysis-domain both \
  --spectral --spectral-features --json
```

Standalone `stems analyze` defaults to the same time-domain measurements as
`analyze FILE`; FFT, Loudness and True Peak remain opt-in. Render-time analysis
defaults to `wav`, which measures the encoded PCM artifact after decoding. The
`internal` domain analyzes the selected pre-PCM Q4.28 Node Output directly and
preserves values above 1.0; it never clamps or normalizes. `both` writes two
separate reports. Internal `full_scale_count` is null because no PCM encoding
is involved. Internal Loudness and True Peak are rejected explicitly until the
meter range contract is validated for out-of-PCM-range input. Existing WAV
Loudness and True Peak behavior is unchanged.

Analysis Manifest v1 references each detailed report by relative path, byte
size, and SHA-256, and includes compact measured summaries and source Manifest
hash. Its own file is the completion marker for `stems analyze`; render-time
analysis publishes it before the final Render Manifest. WAV Domain reports can
be compared with ordinary `analyze` outputs; the additional Stem/provenance
and timeline metadata do not alter measured values. Stem measurements are
observations of arbitrary DAG taps, not Mix Contribution or percentages of
Final Output. Power ratios, LUFS, and other measurements do not determine
musical quality or justify an automatic EQ/Gain correction.

Analysis uses a 4 MiB Manifest input limit, 64 MiB per WAV, 32 Stem maximum,
64,000,000 selected decoded channel-frames cumulatively for standalone Stem
analysis, and 32 MiB cumulative report output. Render-time reports are limited
to 32 MiB. Publication uses a new-only destination, staged files, no-replace
hard links, and a final Manifest completion marker. This protects ordinary
failures, but does not promise crash durability or whole-directory atomicity.

## AI4d Analysis-driven Editing

Use existing Inspection, References, Timeline, Node Tap rendering, Analysis,
and Edit Request commands as a staged feedback loop. Start with a declared
production objective and matching full-file measurements. Narrow to the Stem
and time range that the evidence warrants; inspect the source Definition and
its direct references before editing. Use an `input_sha256` precondition,
`--dry-run`, and a new Project destination, then validate, rerender and analyze
with matching settings. Compare linear values with linear values, dBFS with
dBFS, LUFS differences as LU, and band Power separately from Power Ratio.
Do not infer a causal Note from a post-Effect tap or an arbitrary Stem's power.

```sh
functone capabilities --json
functone project inspect song.json --graph main --json
functone project references song.json --sequence bass_phrase --json
functone render song.json --stats --json -o before.wav
functone analyze before.wav --json
functone project timeline song.json --renderer bass --range 8s:12s --json
functone project edit song.json --edits changes.json --dry-run --json
functone project edit song.json --edits changes.json --output song-edited.json --json
functone validate song-edited.json --json
functone render song-edited.json --stats --json -o after.wav
functone analyze after.wav --json
```

For multiple taps, use `stems render` and `stems analyze`; compare only
matching Domain, Sample Rate, Channels, Range, and FFT/Loudness settings. The
PCM WAV domain measures encoded audio. Internal Q4.28 analysis is unclamped
but currently does not support Loudness or True Peak. WAV-local frames map to
Node-local frames only through Stem Manifest mapping. Preview frame zero is
local to that Preview; it is not automatically Project time. A measurement
may support a hypothesis but does not prove musical quality or cause. Record
`accept`, `reject`, `inconclusive`, or `no_edit_required` against the explicit
objective. The integration measurements and limitations are in
[`AI4D_COMPLETION.md`](AI4D_COMPLETION.md).

AI4a–AI4d and AI4 are complete for the bounded Early CLI workflow. AI5 is
complete for the current bounded scope; AI5d Persistent Render Cache is
deferred. AI6a baseline evaluation is complete; AI6b authoring usability and
workflow improvements are in progress. Later AI6 stages remain planned.
No automatic Gain, EQ, Compressor, Mix, or quality judgment is implied.

# AI3c Semantic Project Editing

`project edit` applies a versioned Edit Request to a bounded Early CLI Project.
It preserves untouched JSON source text by patching only selected value spans
or inserting a copied definition; it is not a general serializer. Dry run
executes the same edit and Reader/Preflight checks without writing either the
input or the requested output. A saved edit requires a new, non-existing
destination. Batch edits are sequential and atomic at the output-file level:
any operation or final validation failure publishes no candidate.

```sh
functone project edit song.json --edits changes.json --dry-run --json
functone project edit song.json --edits changes.json --output song-edited.json --json
```

Edit Request Version 1 supports `transpose_notes`, `scale_note_amplitude`,
`set_note_pan`, `shift_notes`, `clone_sequence`, and `detach_instance`. Note
selection is Definition-scoped using a `sequence_id` and optional `note_ids`;
omitting `note_ids` selects every authored Note in that Sequence. The report
lists selected Note IDs, action parameters, generated IDs, input/candidate
SHA-256, and candidate Preflight Resource use.

```json
{
  "edit_version": 1,
  "operations": [
    {"action":"transpose_notes","selection":{"sequence_id":"bass_phrase","note_ids":["n0"]},"semitones":-12},
    {"action":"set_note_pan","selection":{"sequence_id":"piano_phrase","note_ids":["n1"]},"pan":0.25}
  ]
}
```

Transpose currently supports degree Pitch in equal 12-division tuning only;
GM percussion, Hertz Pitch, and ratio tunings are rejected. Amplitude scaling
requires an explicit authored Note amplitude and keeps the result in [0,1];
it does not materialize inherited defaults or adjust an Amplitude Ramp. Pan
uses the existing [-1,1] Note Pan contract. `shift_notes` takes an exact
Rational string in quarter-note beats and modifies the authored start before
Swing. Clone is shallow: nested Sequence references remain shared. Detach
copies the referenced Sequence and retargets one authored Instance, preserving
the original definition and its other references; it refuses to detach when
the parent Sequence is itself shared. This action targets the Instance
Definition, not one repeat occurrence. Occurrence selection and Repeat
splitting are not supported; no Timeline effective value is written back as
an authored value.

The Edit Request may include `input_sha256` as a stale-source precondition.
Operations apply in array order, each resolving against the preceding
candidate. The final candidate must pass the existing Reader and Preflight
under `--profile standard|large`. Asset Projects must be written beside the
source so relative paths retain meaning. Publication uses atomic no-clobber
file creation. Reports do not imply unsupported edits or a complete M5.1
Serializer. For arbitrary JSON fields, use a general JSON editor and then
validate. AI3c and AI3d are complete. H.3g.8b.2 Step 3 remains
unstarted, F-H3G8A-01 remains Open, and H.3g, H.3, and M5.1 remain incomplete.
AI3d exercised natural-language edits through Inspection, References, Timeline,
Edit Request dry-run/save, validation and rendering. The trial confirmed the
current one-repeat-occurrence and shared-parent detach limits; neither is
silently converted into a broader Definition edit. See the AI3d trial record
in `examples/ai3_trials/README.md`. These limits remain future improvements,
not claims of completed occurrence-level editing.

# AI3d Editing Integration

AI3d completed an integration trial of the existing Inspection, References,
Timeline, semantic Edit Request, Validation/Preflight, Resource Summary and
Render Summary commands. The eight cases covered transpose, percussion
amplitude, Pan, rational time shift, shared Instance detach, batch edit,
failure/file protection, and a one-Repeat-occurrence request. Supported edits
were applied to new files and validated; the unsupported occurrence request
was explicitly rejected instead of widened to a Definition edit. A detached
shared Sequence rendered byte-identically before any musical edit. Full
commands, hashes, Resource figures and limitations are recorded in
[`examples/ai3_trials/README.md`](../examples/ai3_trials/README.md).

The trial used the same agent that knew the implementation, so it is not an
independent or blind usability evaluation. It required no Rust source or
detailed design document during CLI trial steps. No listening assessment was
performed. AI3 is complete for the bounded Early CLI feature set; this does
not add Repeat splitting, nested shared-parent detachment, or arbitrary
Occurrence editing. AI4 was the next stage at the time of this AI3d record and
has since completed for the bounded CLI workflow; see
[`AI4D_COMPLETION.md`](AI4D_COMPLETION.md). H.3g.8b.2 Step 3 remains
unstarted, F-H3G8A-01 remains Open, and H.3g, H.3 and M5.1 remain incomplete.

# MP2a Biquad, Compressor, and Limiter

The bounded Early CLI supports the existing `biquad`, `compressor`, and
`limiter` Runtime Operations in composition Graphs, including the top-level
render Graph around Sequence Renderer nodes. They use the existing DSP
algorithms, typed Audio/Control Ports, and deterministic Render Key inputs;
no effect is available inside the restricted per-note Voice Graph.

```json
"eq": {
  "kind": "primitive",
  "op": "biquad",
  "parameters": { "kind": { "kind": "literal", "value": "low_pass" } },
  "inputs": {
    "audio": { "kind": "node_output", "node": "drums", "port": "audio" },
    "frequency_hz": { "kind": "constant", "value": { "kind": "literal", "value": 1800.0 } },
    "q": { "kind": "constant", "value": { "kind": "literal", "value": 0.7071067811865476 } }
  }
}
```

Biquad `kind` accepts `low_pass`, `high_pass`, `band_pass`, `notch`,
`peaking`, `low_shelf`, `high_shelf`, and `all_pass`. `frequency_hz` is
required; `q` defaults to `0.7071067811865476`, `gain_db` to `0`, and `slope`
to `1`. These are constant Control Port bindings in this Early CLI subset;
non-constant bindings and Control curves are rejected. Frequency is in Hz and
must be between zero and Nyquist. Q must be positive for non-shelf filters;
shelf slope is in `(0, 1]`. Gain is in dB and is used by peaking/shelf kinds.

Compressor requires literal `ratio` (finite and at least 1), `attack` and
`release` (`frame_count` decimal strings). `knee` defaults to the structured
hard knee; a soft knee uses `{ "kind": "soft", "width_db": 6.0 }`.
`lookahead` defaults to frame count zero and `external_sidechain` defaults to
false. Required `threshold_dbfs` and optional `makeup_db` (default zero) are
constant Control inputs in dB. When `external_sidechain` is true, connect the
Audio `sidechain` input; when false, that input is rejected. The sidechain is
positioned on the same absolute frame timeline. Lookahead changes detector
analysis only; it does not shift output.

Limiter requires literal `ceiling_dbfs` and `release` (frame count); optional
`lookahead` defaults to zero frames. It is the existing Sample Peak Limiter,
not a True Peak limiter. All three operations preserve the input frame extent
and output position. Preflight checks supported structure, constant values,
typed Runtime Port connections, cycles, and existing Resource Profile limits
without rendering DSP audio. Runtime Operations remain Pure and retain their
existing Q4.28 boundary behavior. See `OPERATION_CATALOG.md` for the full
Runtime contracts and `mp2a_effects_project.json` for a runnable example.

# MP2b Delay, Reverb, and explicit tail padding

The bounded Early CLI supports the existing `delay`, `reverb`, `fdn_reverb`,
and `audio_pad` Operations in composition Graphs. Each takes a single `audio`
Node Output input. The effects use required literal parameters, project sample
rate, existing Runtime DSP and same-length output contracts. Unknown
parameters and unsupported bindings are rejected.

```json
"pad": {
  "kind": "primitive",
  "op": "audio_pad",
  "parameters": {
    "tail_frames": { "kind": "literal", "value": "96000" }
  },
  "inputs": {
    "audio": { "kind": "node_output", "node": "source", "port": "audio" }
  }
},
"echo": {
  "kind": "primitive",
  "op": "delay",
  "parameters": {
    "delay_seconds": { "kind": "literal", "value": 0.25 },
    "feedback": { "kind": "literal", "value": 0.35 },
    "mix": { "kind": "literal", "value": 0.3 }
  },
  "inputs": {
    "audio": { "kind": "node_output", "node": "pad", "port": "audio" }
  }
}
```

`delay` requires finite positive `delay_seconds` (at least one frame after
conversion at the Project rate), `feedback` in `[0, 1)`, and `mix` in `[0, 1]`.
The Runtime retains its seconds-to-frame conversion, fractional linear delay
interpolation, per-channel behavior, and same-length output. `reverb` requires
`room_size`, `damping`, and `mix`, each in `[0, 1]`. `fdn_reverb` requires
positive finite `decay_seconds`, `damping` in `[0, 1)`, and `size` and `mix` in
`[0, 1]`. Both reuse existing Runtime contracts and preserve the input frame
and channel extent. No automatic gain compensation or normalization is
applied; use an explicit `gain` Operation if needed. Existing effect preset
IDs, defaults, and behavior are unchanged.

MP8b adds the separate `stereo_fdn_reverb` Operation. It accepts one Mono or
Stereo input and always outputs Stereo while preserving the input start frame
and frame count. Its six required finite `f64` parameters are `decay_seconds`
(positive; derived feedback must remain below 1), `damping` `[0,1)`, `size`
`[0,1]`, `mix` `[0,1]`, `width` `[0,1]`, and `predelay_seconds` `[0,0.25]`.
Predelay affects only the Wet input; Width affects only Wet Side. It has no
automatic tail extension: place `audio_pad` before it. The small runnable
[`stereo_fdn_reverb_project.json`](../examples/early_cli/stereo_fdn_reverb_project.json)
shows Mono-to-Stereo conversion and an explicit 24,000-frame tail window.
`functone operations info stereo_fdn_reverb --json` exposes its descriptor.
An optional `early_reflections_mix` in `[0,1]` (default `0`) blends a fixed
eight-tap feedforward early-reflection path with the late FDN Wet Mid/Side
signal. Taps read prior input frames directly, run in parallel with the FDN,
and never feed the feedback network. Tap delays are independently ties-to-even
converted after Size scaling and then added to Predelay. Early Mix zero lowers
to the unchanged MP8b Runtime Graph operation. See the
[Early Reflections example](../examples/early_cli/stereo_fdn_reverb_early_reflections_project.json)
and [MP8c completion record](MP8C_COMPLETION.md). The `effect_preset`
catalog also includes `stereo_fdn_reverb_small_room`,
`stereo_fdn_reverb_chamber`, `stereo_fdn_reverb_hall`, and
`stereo_fdn_reverb_plate_style`. These accept Mono/Stereo and always output
Stereo, preserve the supplied extent, and have fixed parameters. Plate Style
is not a physical metal-plate simulation. Preview adds a deterministic
`audio_pad` before each of these effects; ordinary Project rendering must pad
the input explicitly if a tail interval is needed.
The MP8a standalone specification is summarized in
[`MP8A_COMPLETION.md`](MP8A_COMPLETION.md); the four presets are recorded in
[`MP8D_COMPLETION.md`](MP8D_COMPLETION.md).

## MP11a Modulated Delay

The `modulated_delay` Operation exposes the existing `ModulatedDelaySpec`
through the bounded Early CLI. It requires one Audio input and all six literal
parameters below; the Project Sample Rate is injected by lowering.

| Parameter | Contract |
| --- | --- |
| `base_delay_seconds` | finite and positive; center delay |
| `depth_seconds` | finite and nonnegative; LFO delay excursion |
| `rate_hz` | finite in `[0, sample_rate / 2)` |
| `phase_cycles` | finite; LFO phase at the input Buffer's first frame |
| `feedback` | finite in `[0, 1)` |
| `mix` | finite in `[0, 1]`; zero is dry-only |

The minimum modulated delay must be at least one sample frame. The effect
preserves input channel count, start frame, and frame count. One LFO phase is
shared by all channels; the delay-line state is independent per channel. The
effect has no automatic tail extension, so put `audio_pad` before it when a
longer processing interval is desired. A range render begins from the full
input Buffer's frame-zero LFO phase, matching the existing DSP operation.

Preflight uses the same checked ring plan as the DSP. Its frame count is
`floor((base_delay_seconds + depth_seconds) * sample_rate) + 2`; one `f64`
ring is reused sequentially across channels. The fixed safety ceiling is
1,048,576 ring frames (8 MiB of auxiliary `f64` storage). This auxiliary
allocation is distinct from PCM `intermediate_channel_frames`; Project
Resource Profile limits are unchanged. Parameter checks still apply when
`mix` is zero. `modulated_delay` is Pure and all six parameters plus Sample
Rate contribute to the Render Key.

Chorus-, Vibrato-, and Flanger-style explicit settings are shown by the
[`modulated-delay example`](../examples/early_cli/modulated_delay_project.json)
and discovered with `functone examples show modulated-delay` or
`functone operations info modulated_delay --json`.

## MP11b Stereo Chorus

The `stereo_chorus` Operation reuses the existing Modulated Delay fractional
delay renderer and sets feedback to zero. It requires one Mono or Stereo Audio
input and six finite parameters: `base_delay_seconds`, `depth_seconds`,
`rate_hz`, `phase_cycles`, `phase_offset_cycles`, and `mix`. The Project
Sample Rate is injected. `phase_offset_cycles` is in `[0, 1]`; the right
channel uses the normalized left phase plus this offset. Input channels are
processed independently (no crossfeed), and a shared f64 delay ring is reused
sequentially. The operation always outputs Stereo while preserving start
frame and frame count. `mix=0` exactly duplicates Mono to Stereo or preserves
the Stereo samples; Parameter validation still runs. There is no automatic
tail extension, so place `audio_pad` before the operation when the desired
processing extent is longer than the source.

Its Ring plan is shared with DSP and uses the MP11a formula
`floor((base_delay_seconds + depth_seconds) * sample_rate) + 2`, with the
same finite ceiling of 1,048,576 f64 frames (8 MiB). This auxiliary delay
storage is separate from PCM channel-frame accounting; existing Resource
Profiles are unchanged. The operation is Pure, and every parameter plus
Sample Rate is part of its Render Key. The
[`stereo-chorus example`](../examples/early_cli/stereo_chorus_project.json)
compares Dry, Mono Modulated Delay, and Stereo Chorus phase offsets 0, 0.25,
and 0.5. Discover it with `functone examples show stereo-chorus` or inspect
`functone operations info stereo_chorus --json`.

### Tremolo and Auto Pan

The Pure `tremolo` and `auto_pan` Operations use a deterministic sine LFO
whose phase starts at frame zero of the input Buffer. Both require finite
`rate_hz` in `[0, sample_rate / 2)`, `depth` in `[0, 1]`, and finite
`phase_cycles`; the Project Sample Rate is used. A zero rate holds the LFO at
the requested phase. No full-length LFO buffer or automatic tail is added.

`tremolo` preserves input channel count and applies
`gain = 1 - depth * (1 - sin(phase)) / 2` to every channel. It never boosts;
gain stays in `[1-depth, 1]`, and depth zero is PCM-identical.

`auto_pan` accepts Mono or Stereo and always outputs Stereo. Mono uses
equal-power panning, so depth zero places the signal at center with about
−3.01 dB on each output channel. Stereo uses attenuation-only Auto Balance:
positive modulation attenuates only Left and negative modulation attenuates
only Right. It never crossfeeds, folds to Mono, or boosts. This polarity is
opposite to `stereo_balance`. With depth zero, Stereo input is PCM-identical.

Both preserve start frame and extent, are Pure, and quantize through the
existing Q4.28 path. Tremolo works on any positive channel count; Auto Pan
rejects more than two channels. For Sequence Voice Graphs, Auto Pan requires a
Stereo Renderer, while Tremolo preserves the Voice channel count. These
effects do not alter Note Pan semantics. Render Resource accounting follows
the output channels, so Auto Pan output is always budgeted as Stereo.

The [Tremolo and Auto Pan example](../examples/early_cli/tremolo_auto_pan_project.json)
provides Dry, Tremolo, and Auto Pan outputs from the same GM Electric Piano
source.

`audio_pad.tail_frames` is a required nonnegative decimal frame-count string.
It appends exactly that many digital-zero frames to every planar channel while
preserving the input audio. Connect the pad before an effect when that effect
should process the longer input. The Effect still returns exactly its input
extent. Padding zero leaves the extent unchanged. Preflight checks frame-count
addition for overflow and applies output and aggregate intermediate-frame
limits before rendering. The pad extent is part of the Runtime operation and
cache identity. Padding can retain effect output in the added interval, but it
cannot restore a Voice release already truncated by its own frame length.
Automatic tail estimation and effect-state continuation are not provided.

The runnable [`mp2b_delay_reverb_project.json`](../examples/early_cli/mp2b_delay_reverb_project.json)
combines an MP1 drum Sequence, explicit padding, Delay, Reverb, and FDN Reverb.
Its 48 kHz mono PCM24 render is 288,000 frames (6 s). The dry drum signal is
96,000 frames with peak `-0.000001 dBFS`, RMS `-17.200054 dBFS`, and four
full-scale samples. Padding the dry signal to 288,000 frames gives RMS
`-21.971267 dBFS`; after Delay, Reverb, and FDN Reverb the result has peak
`-7.262274 dBFS`, RMS `-29.460344 dBFS`, no full-scale samples, and 60,464
zero samples. With padding set to zero, the same effect graph is 96,000 frames
and has RMS `-24.744783 dBFS`, confirming that effect output length does not
extend implicitly. These values demonstrate the existing wet processing and
its level change; no gain compensation is applied. The padded tail contains
nonzero effect output. Full Operation contracts are in
[`OPERATION_CATALOG.md`](OPERATION_CATALOG.md).
# E4a CLI defaults and preflight

E4a Help, Project Info, Project Validate, default paths, shortcut commands,
resource report fields, and their limits are documented in
[`E4A.md`](E4A.md). The short `functone render` and `functone validate`
commands share the existing `project` implementations. The input defaults to
`./functone.json`, Graph to `main`, Output to `audio`, and the WAV destination
to the input path with `.wav`; omitted WAV info input means `./functone.wav`.
`project info` without a Graph/Output selection remains a whole-Project
summary. Validation uses the bounded reader, Sequence/Voice preflight and
Graph dimension checks without rendering audio.

# E4b Resource Profiles

The default `standard` profile preserves E4a render budgets. Select
`--profile large` for larger bounded workloads. Native builds also offer the
explicit `native_authoring` and `native_longform` profiles. The latter has
finite limits for longer projects and is available only on Native targets;
WASI/WASM retain their existing profile choices. No profile promises a memory
footprint or admits every project of a given duration. Use bounded
`--limit KEY=VALUE` overrides only when needed. `functone limits --json`
reports profile values, overrides, units and fixed non-overridable parser and
graph limits. The same effective settings apply to Validate, selected Info,
and Render. Profiles govern whether work is admitted; they do not alter
successful audio semantics. See [`E4B.md`](E4B.md) for limits and
[`AI6B4C_NATIVE_AUTHORING_PROFILE.md`](AI6B4C_NATIVE_AUTHORING_PROFILE.md) for
calibration details.

# E4c Init, Preview, Stats, and Export

`functone init` creates an exclusive `functone.json` from `minimal`, `piano`,
or `jazz`; see [`E4C.md`](E4C.md) for templates and workflow. `presets preview`
supports GM instruments, GM percussion, and source presets through Project
Lowering. `info --stats [--json]` reports sample-domain WAV metrics. `render`
and Preview support `--format pcm16|pcm24`, defaulting to PCM24. Effect
previews, preset overrides, and a streaming stats decoder are deferred.

# MP3a Tempo Maps

The Early CLI now lowers the Project's single shared Tempo Map, including its
ordered piecewise-constant changes, to the existing `functone_seq::TempoMap`.
The Project Format v1 shape is unchanged:

```json
"tempo_maps": {
  "performance": {
    "base_bpm": "120/1",
    "changes": [
      { "at": "4/1", "bpm": "144/1" },
      { "at": "12/1", "bpm": "80/1" },
      { "at": "14/1", "bpm": "60/1" }
    ]
  }
}
```

`base_bpm` and every change `bpm` are positive Rational quarter-note BPM
strings. Each Rational `at` is an absolute quarter-note beat; the change takes
effect at that beat. Positions must be strictly increasing. The Early CLI
currently resolves the renderer reference to the Project's one shared
`tempo_maps` entry; unresolved references and multiple Tempo Map definitions
are rejected by its bounded reader. It does not sort, merge or replace invalid
changes.

Notes map absolute start, start-plus-duration and start-plus-gate endpoints
independently through `TempoMap::frame_at`. Sequence Instance offsets, nested
instances, time scale and repeat are expanded in Rational beat space first,
then mapped by the same Tempo Map. This preserves ties-to-even at absolute
endpoints and avoids accumulating per-segment rounded frame counts. Samples
use that same onset conversion; tempo changes do not resample or alter WAV
playback length. Seconds-based Delay/Reverb parameters and frame-based
`audio_pad.tail_frames` retain their existing units and meanings.

Preflight and render use the same lowered Tempo Map for Note/Gate/Sample
positions, extents and Resource estimates. Tempo changes therefore alter
audio timing and frame ranges, which naturally changes positioned source and
render cache identities; display names and Tempo Map IDs are not injected into
audio keys. Hash omission for WAV Assets retains MP2d behavior: changing the
file can change audio; specify `file_hash` for content verification and
reproducible project inputs.

The runnable [`tempo_map_one_shot_project.json`](../examples/early_cli/tempo_map_one_shot_project.json)
combines GM drums and a hashed generated cymbal Sample. Its base tempo is 120
BPM; it changes to 144 BPM at beat 4, then steps down to 96, 80 and 60 BPM
through the closing section. Render and inspect it with:

```sh
functone project validate examples/early_cli/tempo_map_one_shot_project.json --json
functone project render examples/early_cli/tempo_map_one_shot_project.json
functone info examples/early_cli/tempo_map_one_shot_project.wav --stats --json
```

Continuous Tempo Ramp, Swing, amplitude automation and multiple independently
selected Tempo Maps remain outside MP3a.

For the included example, absolute beat boundaries map to frames `0`, `96000`
(beat 4), `176000` (beat 8), `296000` (beat 12), `368000` (beat 14), and
`464000` (beat 16). The eight repeated Sample placements start at frames
`12000`, `60000`, `106000`, `146000`, `191000`, `251000`, `314000`, and
`392000`; each source remains 9,600 frames. Validate reports 464,000 output
frames and eight placements, matching the rendered 464,000-frame Mono PCM24
WAV. The WAV SHA-256 is
`926ee6ec43b9fe8688cc49d733edea7c546556a0eded0846ea43f4d8c369b457`; peak is
`-3.51396251 dBFS`, RMS is `-24.33324032 dBFS`, and full-scale count is zero.

## MP3b Swing and Note Amplitude Ramp

The Early CLI accepts optional transforms on a Sequence Instance:

```json
{
  "id": "phrase",
  "sequence": "pattern",
  "start": "0/1",
  "repeat": 4,
  "swing": { "subdivision": "eighth", "ratio": "2/3" },
  "amplitude_ramp": { "start": 0.35, "end": 0.9 }
}
```

`subdivision` supports `eighth` (paired eighth notes across one quarter-note
beat) and `sixteenth` (paired sixteenths across half a beat). The Rational
`ratio` is the first subdivision's share of each pair, in `[1/2, 1)`; `1/2`
is straight timing and `2/3` is triplet swing. The map is anchored at the
instance start, acts over its repeated phrase and maps starts, Note Duration
endpoints, Gate endpoints and Sample onsets. Time scale and repeat expansion
are first expressed in Rational beat coordinates, Swing is applied next, and
the absolute endpoints are then converted by the shared Tempo Map with its
ties-to-even rule. Nested non-straight Swing is rejected to prevent accidental
double application. An omitted or straight child inherits a parent's Swing.
Sample source PCM, playback rate and frame count are unchanged.

`amplitude_ramp.start` and `.end` are finite linear multipliers. The ramp spans
the referenced Sequence length times its repeat count in local musical time,
so it does not restart at each repeat. It is sampled at each Note's swung
onset (and at Sample onsets), clamps at the two ends, and multiplies the
existing Note amplitude/velocity or Sample placement gain. The instance's
existing `amplitude_scale` is applied before its Ramp; nested transforms
compose from inner to outer. Tempo changes do not alter ramp progress, while
Swing changes the musical onset where it is sampled. It is not an in-note
envelope and does not alter pitch, Duration, Gate, or Sample length. A zero
multiplier keeps the event present with silence. Non-finite arithmetic,
invalid Swing ratios, unsupported subdivisions, nonpositive ramp spans and
overflow fail during preflight; no synthesis is done for validation.

The runnable [`mp3b_swing_amplitude_ramp_project.json`](../examples/early_cli/mp3b_swing_amplitude_ramp_project.json)
combines swung GM drums, repeated generated cymbal samples, a continuous
amplitude ramp and stepped Tempo Map changes. Check and render it with:

```sh
functone project validate examples/early_cli/mp3b_swing_amplitude_ramp_project.json --json
functone project render examples/early_cli/mp3b_swing_amplitude_ramp_project.json
functone info examples/early_cli/mp3b_swing_amplitude_ramp_project.wav --stats --json
```

Preflight and render share the same Rational expansion and transformed
endpoints, so Swing positions and ramp values are reflected in resource
estimates and rendered input/cache identity. Renderer names and instance IDs
do not become audio inputs. MP3b supports these transforms in the bounded
Early CLI; a general groove engine, Humanize and in-note automation remain
unsupported. For the example, the eight sample onsets map to frames `16000`,
`64000`, `109333`, `149333`, `196000`, `256000`, `320000`, and `400000`;
each source remains 9,600 frames. The ramp multipliers at those swung musical
positions are approximately `0.3729167`, `0.4416667`, `0.5104167`,
`0.5791667`, `0.6479167`, `0.7166667`, `0.7854167`, and `0.8541667`.
Preflight and the rendered Mono PCM24 WAV both report 464,000 frames. The WAV
SHA-256 is `9de3539c0f02abdd200e3eb1a858ecc7bccc2960bae721e39ef38a7da520f346`;
sample Peak is `-5.11932923 dBFS`, RMS is `-28.75619824 dBFS`, and full-scale
sample count is zero.

## MP4b Per-note Stereo Positioning

Add an optional numeric `pan` to any Note Event. It is fixed for the whole
Note, finite, and in `[-1, 1]` (`-1` left, `0` center, `+1` right). Select
stereo explicitly on the Sequence Renderer with `output_channels: 2`:

```json
{
  "id": "hat",
  "start": "1/2",
  "duration": "1/4",
  "gate": "1/4",
  "pitch": { "kind": "gm_percussion", "value": 42 },
  "amplitude": 0.45,
  "pan": -0.4
}
```

In a two-channel Renderer, Mono Voice output is placed per Note using the same
equal-power coefficients as `pan_mono`:
`left=sqrt((1-pan)/2)`, `right=sqrt((1+pan)/2)`. Thus the omitted `pan` is
center, with each side approximately `1/sqrt(2)`. At the hard endpoints the
opposite channel coefficient is exact digital zero. The coefficient generator
and Q4.28 conversion are shared with MP4a; the existing `mix()` sums products
in i128 and quantizes/saturates once per output sample after all overlapping
Notes are summed. A single Note uses the same coefficient and Mix operation
as `pan_mono`; overlapping Notes can differ by a few Q4.28 least-significant
units from separately panning each Note first, because this path rounds after
the sum rather than before it. Existing `output_channels: 1` with no Note Pan
follows the same Mono mix path as before. Pan on that Renderer is an error.
The bounded Early CLI Voice subset produces Mono output; two-channel Voice
Graphs are not supported by its Voice Matrix reader. A channel mismatch fails
rather than being folded down or duplicated. Stereo processing remains
available after the Sequence Renderer in the composition Graph.

The transform runs after Voice rendering and does not change pitch, note
timing, duration, Gate, amplitude, swing, tempo mapping, or generated Voice
PCM. It survives Sequence expansion, Repeat, and nested Instances. Sequence
Renderer Preflight reports the configured output channel count and includes
the Stereo accumulation buffer in graph channel-frame resource estimates. It
validates Voice output channels without synthesizing during validation. Pan
affects the final render input but not the Voice's generated audio. No
per-note Voice Cache was introduced. This Early CLI Sequence path does not use
RenderKey/RenderCache; Pan is an input to the final composition only, and the
existing cache contracts elsewhere are unchanged. MP2d one-shot Sample
placements are a distinct event type and remain unpanned in MP4b; Sample Pan
is deferred.

`mp4b_stereo_drum_kit.json` keeps Kick centered by omission, places Hi-hat
left, Ride right, Crash left, and a Tom between center and left in one GM Drum
Sequence/Renderer. Validate, render, and inspect with:

```sh
functone project validate examples/early_cli/mp4b_stereo_drum_kit.json --json
functone project render examples/early_cli/mp4b_stereo_drum_kit.json
functone info examples/early_cli/mp4b_stereo_drum_kit.wav --stats --json
```

The example's Preflight reports 14 expanded Notes, maximum Gate polyphony 3,
138,000 output frames, two channels, and an estimated 276,000 intermediate
channel-frames. The Nix CLI rendered PCM24 with SHA-256
`a66249e1e3df97794fd8a15b2e7fa8d5a5c09ec9394c0508110a6c4bbc96b89a`;
duration is 2.875 s, sample Peak -1.35333324 dBFS, RMS -20.01494508 dBFS,
zero full-scale samples, and L/R correlation 0.92778746. Channel peaks are
0.83958197 left and 0.85572326 right. PCM16 rendered the same 138,000 stereo
frames with SHA-256
`0934acbb32282d19339a3f1ef2345506dc740a6020490edb6d49f7ef97bd950f`;
statistics match the PCM24 signal within expected integer quantization.

MP4a `operations info` still provides a bounded, partial description of
supported operations; exposing complete structured parameter detail for every
accepted operation remains an improvement candidate. MP4b completes the
planned Early CLI authoring usability work.

## MP5 Render efficiency and Range Render

Render a half-open interval with exact decimal seconds or integer frame
endpoints:

```sh
functone render song.json --range 45s:60s --preview -o preview.wav
functone render song.json --range 2160000f:2880000f --preview --format pcm16
functone render song.json --range 45s:60s -o exact-excerpt.wav
```

Both endpoints require `s` or `f`. Decimal seconds allow up to nine fractional
digits, convert with exact decimal arithmetic, and round to the nearest frame
with ties-to-even. The interval is `[start, end)`, must be non-empty, and must
fit within the Project's preflight output extent. The output WAV begins at
frame zero and contains exactly `end-start` frames. `--preview` requires a
range. Without `--preview`, Exact Range completes the normal full render and
then converts only the requested interval from the full-render Q4.28 buffer.
The resulting PCM bytes equal a crop of the Full Render, while avoiding
full-length WAV encoding and decoding. DSP work still covers the full Project.

Preview Range is supported by the bounded Sequence/Composition renderer. It
omits Notes whose complete rendered Voice lies outside the interval. An
overlapping Note is synthesized from its original onset and its Voice
Envelope is evaluated from that onset, so phase and envelope are not reset at
the crop boundary. One-shot Samples preserve their original source position
and playback rate, but are decoded and rendered in full before the Mix crops
the selected frames. Composition `Reverse` is rejected for Preview because
its output depends on future input. Other stateful composition Effects run
with fresh history at the Preview boundary; their tails/lookahead context may
differ from Full Render. The CLI prints this limitation. Preview output is
intended for fast listening, not PCM identity with a Full Render slice.

Preflight still validates the whole Project and uses its existing conservative
resource estimate. Runtime range selection reduces Note work and output Mix
extent, but does not change the Project's resource limits. Errors occur before
atomic output publication, preserving any existing destination.

### MP5 performance record

The unchanged 32-bar Jazz Project (SHA-256
`39ea2c53b1f7aef1bd205085f5c357102d80c209c9cd4d4beb3e2a3f6fb24ad0`) took
19.113 s wall / 18.484 s user / 0.315 s system before the MP5 changes and
10.701 s wall / 10.134 s user / 0.437 s system after them, on the same NixOS
host and Release CLI. Both outputs contain 3,072,000 stereo frames and retain
WAV SHA-256 `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`. These
are single render observations, and background load was not measured. A
20 ms `/proc` sampler observed 245,672 KiB peak RSS after the change; MP0's
272,952 KiB used a different method, so the values are not a strict comparison.

The sparse Mix path processes only each positioned input's overlap with
2,048-frame blocks. It retains input/channel accumulation order, i128 Q4.28
products, and the existing ties-to-even quantization and saturation. Sequence
rendering no longer clones un-enveloped Voice PCM or builds a full-duration
silence buffer for a second Mix. The 32-bar output hash verifies unchanged
full-render audio. Early CLI Sequence Voice Cache remains absent; no Cache
Hit/Miss counts or per-stage timings were collected.

A temporary 96-bar benchmark repeats the tracked 32-bar sequence twice. It is
not the historical MP0 96-bar Project. It rendered 9,213,600 stereo frames in
31.908 s wall; preflight counted 2,496 Notes and 92,112,000 intermediate
channel-frames. Sampled peak RSS was 725,380 KiB and WAV SHA-256 was
`280c16a0a9768f38b8b2fd2138b87add8c0274e1d8074a02368fe60c6a04a938`. The
historical 96-bar render is not identical enough for a performance claim. Its
large memory footprint motivates future measurement of full composition
buffers; this milestone does not assert a specific cause or resume H.3g
Allocation Verification.

MP5's bounded render-efficiency and Preview Range work is complete. Exact
Range is currently a correctness-first full-render fallback. Persistent or
Sequence Voice Cache, partial Sample synthesis, stateful-effect preroll,
per-stage profiling, and memory-bounded streaming remain candidates for later
work. H.3g.8b.2 Step 3 remains unstarted, F-H3G8A-01 remains Open, and H.3g,
H.3, and M5.1 remain incomplete.

## MP7a per-note Release override

The Early Sequence Composition Reader accepts an optional positive decimal
string `release_frames` on an authored Note. It is a sample-frame count and
overrides only the Release value of that Note's Sequence Renderer. A valid
positive Renderer Attack/Release pair is required; when the Note field is
absent, the Renderer Release is inherited. Attack, Gate, and Duration retain
their existing meanings, and Attack must not exceed the Note's resolved Gate.

For a paired Envelope, the per-Note Voice extent is `Gate + effective Release
+ 1`; the final frame is the zero endpoint. Gate-following GM Instrument, GM
Percussion, Sine, Oscillator, HarmonicStack, and supported Source Preset paths
use that same extent in validation, Resource Preflight, Source generation,
Envelope application, sequence placement, Full Render, and Range Render.
Instance, Repeat, and Swing expansion retain the authored override. Other
Voice Graph extent mismatches remain errors. Different Source generation
lengths are distinct Cache inputs; same-source reuse does not share the
per-Note Envelope result.

`project timeline --all --json` reports the effective per-Note
`release_frames`, or `null` when the Renderer has no Envelope. Semantic Edit
accepts `set_note_release_frames` with a positive decimal-string
`release_frames`. MIDI Export reports this setting as unrepresented loss and
requires `--allow-lossy`, as it already does for the Renderer Envelope.
Envelope-free Notes without the new field retain their prior audio behavior.
See the runnable [`per-note-release` example](../examples/authoring/gm_percussion_per_note_release.json).

## MP7b per-note Attack override

The Early Sequence Composition Reader accepts an optional positive decimal
string `attack_frames` on an authored Note, alongside MP7a's
`release_frames`. Both independently override the corresponding value in the
Sequence Renderer Envelope; omitted fields inherit their Renderer defaults.
The Renderer must still declare a valid positive Attack/Release pair.
Effective Attack is checked against each Note's Gate after Instance, Repeat,
Swing, and tempo mapping, so a shorter Note override can make a Note valid
when the Renderer Attack would be too long.

Attack changes the Envelope curve but not Voice extent or Source generation
frames. Release retains the existing `Gate + effective Release + 1` extent and
zero endpoint. Attack-only differences with otherwise identical Source
generation inputs may share the raw Source Cache entry; Envelope application
remains independent per Note. The Timeline reports effective
`attack_frames` and `release_frames`. Semantic Edit supports
`set_note_attack_frames`, and MIDI Export reports Attack overrides as lossy
information requiring `--allow-lossy`. See the runnable
[`per-note-envelope` example](../examples/authoring/gm_percussion_per_note_envelope.json).

## MP7c per-note Pitch Curves

The Sequence Composition Reader accepts an optional `pitch_curve` on a Note.
It contains 1–256 `{ "at_gate_fraction": "n/d", "ratio": number }` points.
Fractions are rational strings in `[0,1]`; the first is exactly zero and
subsequent values strictly increase. Ratios are finite and positive. The CLI
maps each fraction against that expanded Note's resolved Gate Frames with
ties-to-even rounding and rejects points that become coincident after this
conversion. Between points the frequency multiplier is linear; the last ratio
continues through the remaining Gate and any Release.

Curve Notes use the resolved Tuning/Transpose frequency multiplied by the
ratio. Each supported frequency source in their Voice graph must have
`frequency_hz` following Note Field `frequency_hz` (directly or through a
Graph Parameter). Sine uses the existing Controlled Sine path. Basic
Oscillator supports Triangle, Square, Sawtooth, and Pulse with the existing
integer phase accumulator, waveform calculation, and Pulse Duty validation;
the phase remains continuous across points. Every Oscillator curve frequency
must fit that phase accumulator's resolution. HarmonicStack integrates one
fundamental phase and derives each partial's phase from it. Its active partial
set is selected once from the maximum effective fundamental frequency over the
whole Voice extent; partials at or above Nyquist are omitted, including those
exactly at Nyquist, and the set is held constant through Release. Notes without
Notes without `pitch_curve` retain their existing fixed-frequency source path. Curve use with a
fixed-frequency source, unsupported Voice graph/source, GM Instrument other
than Program 39 (Synth Bass 1), unsupported Source Preset, or GM Percussion is
rejected; no fixed-pitch fallback is used. GM Program 39 reuses the Controlled HarmonicStack and keeps
the preset's 16 partials, rolloff, decay, velocity scaling, internal Envelope,
and Waveshaper. Its effective frequency Control content participates in the
existing GM Source Cache key. Each expanded Note
gets its own curve, including under Instance, Repeat, Swing, and Transpose.
Existing expanded-Note and render-work limits apply. HarmonicStack's
`harmonic_stack_partial_frames` estimate remains based on the configured
partial count and Voice frames, even if fewer partials are emitted. Timeline
reports rational fractions, resolved frame offsets, ratios, and frequencies.
MIDI Export reports Pitch Curve loss through the existing strict diagnostic
and `--allow-lossy` option.

The runnable [Sine Pitch Curve example](../examples/authoring/sine_pitch_curve.json)
is listed by `functone examples show sine-pitch-curve`. Its structure is
covered by `functone schema project` and `functone schema sequence`. The
[four-waveform Oscillator example](../examples/authoring/oscillator_pitch_curves.json)
is discoverable as `oscillator-pitch-curves`; select Graph Outputs `audio`,
`square`, `sawtooth`, or `pulse` with `project render --output ID`.
The [HarmonicStack example](../examples/authoring/harmonic_stack_pitch_curve.json)
is discoverable as `harmonic-stack-pitch-curve`; it demonstrates independent
rising and falling fundamental curves with a fixed partial set per Note.
The [GM Synth Bass 1 example](../examples/authoring/gm_synth_bass_pitch_curve.json)
is discoverable as `gm-synth-bass-pitch-curve`; it includes repeated and
transposed curves with Swing. Other GM Programs remain unsupported.
The five `formant_vowel_a`, `formant_vowel_i`, `formant_vowel_u`,
`formant_vowel_e`, and `formant_vowel_o` Source Presets also follow NoteField
frequency with a Pitch Curve. Curves change Rosenberg glottal F0 only: each
preset's formant frequencies, bandwidths, and gains stay fixed. The external
curve cannot be combined with an active Vibrato LFO. See the runnable
[five-vowel example](../examples/authoring/formant_vowel_pitch_curves.json),
discoverable as `formant-vowel-pitch-curves`. The 13 static `ipa_vowel_*`
Source Presets added by MP9a are also supported. Other Source Presets are
rejected for Pitch Curve use. MP7c.4b now provides configurable FormantSynth.

### MP7c.4b Configurable FormantSynth

`formant_synth` is available as a normal Early CLI Primitive Operation and
inside Sequence Renderer Voice Graphs. The Project parameters are
`frequency_hz`, `amplitude`, `open_quotient`, `skew`, `frames`, `keyframes`,
`vibrato_rate_hz`, and `vibrato_depth`. `frames` and each keyframe's
`at_frame` are non-negative decimal strings. `keyframes` is a typed literal
array with 1–256 entries. Each entry contains `at_frame` and 1–32 Formants;
each Formant contains finite `frequency_hz`, `bandwidth_hz`, and `amplitude`.
All snapshots have the same nonzero Formant count, the first position is zero,
and later frame positions strictly increase. DSP validation enforces the
frequency/Nyquist, bandwidth, Rosenberg, and Vibrato contracts. Between
snapshots, frequency uses logarithmic interpolation; bandwidth and amplitude
use linear interpolation.

In Voice Graphs only `frequency_hz`, `amplitude`, and `frames` accept existing
NoteField/Voice Parameter bindings. A Gate-following `frames` source
participates in Attack/Release extent resolution. Formant keyframes are
relative to Voice start and remain literal. Pitch Curve can control the
NoteField-following glottal F0 without shifting Formant frequencies. An active
Vibrato LFO cannot be combined with Note Pitch Curve. The `formant_frames`
Resource budget counts rendered Voice frames times Formant count, accumulated
across Graph Sources or expanded Notes. Standard and large defaults are
32,000,000 and 256,000,000 formant-frames; the bounded override ceiling is
512,000,000. Validate and Preflight estimate this work without rendering.

The runnable [Configurable FormantSynth example](../examples/authoring/configurable_formant_synth.json)
demonstrates arbitrary Formant values and frame-positioned vowel-like
transitions. Existing five vowel Source Presets and earlier Pitch Curve
examples retain their output. MIDI Export classifies FormantSynth as
unrepresented DSP and requires the existing `--allow-lossy` opt-in.
The [`formant-synth-pitch-curve-voice` example](../examples/authoring/formant_synth_pitch_curve_voice.json)
combines a NoteField-bound F0 curve, Voice Envelope, and separate Formant
keyframes.

### MP7c.4c Per-note Gate-relative Formant Curve

Sequence Notes may optionally contain `formant_curve`, an array of 1–256
points with `at_gate_fraction` and `formants`. Fractions use the existing
rational string representation, start at zero, increase strictly, and end at
or before one. The renderer converts each fraction against the expanded Note
Gate frames using ties-to-even; collisions after conversion are rejected.
Each point reuses the `formant_synth` Formant fields and all points on a Note
must have the same 1–32 Formants. Existing Formant interpolation is retained:
center frequency is logarithmic, bandwidth and amplitude are linear. The last
snapshot holds through Release.

When a Note has this field, it replaces the Voice-local keyframes for the one
`formant_synth` in its Voice Graph. A Voice Graph with zero or multiple
`formant_synth` sources is rejected for that Note. Notes without the field
inherit the Voice-local keys unchanged. Pitch Curve is independent and may
coexist. The effective keyframes are checked during Validate/Preflight and
used for the per-Note render; `formant_frames` accounts for the Voice extent
times effective Formant count. MIDI Export reports the information loss.
See [`formant_synth_note_formant_curves.json`](../examples/authoring/formant_synth_note_formant_curves.json)
and [MP7c.4c completion](MP7C4C_COMPLETION.md).

### MP7d Per-note Gate-relative Amplitude Curve

Sequence Notes may optionally contain `amplitude_curve`, an array of 1–256
`{at_gate_fraction, gain}` points. Fractions use the same rational range and
ordering contract as Pitch Curve: start at `0/1`, increase strictly, and end
at or before `1/1`. The expanded Note's Gate Frame count maps fractions with
ties-to-even; points that collide after conversion are rejected. Gain is
finite, nonnegative, and linearly interpolated. The existing `ControlGain`
contract has no project-level finite upper bound, so values above 1 are
allowed; a non-finite sample product is rejected during rendering.

The curve is evaluated in Voice-local frames after the Voice Attack/Release
Envelope (when present), and before Note Pan and Sequence mixing. It does not
replace Note amplitude or GM Velocity and does not change Gate, Duration, or
Voice extent. The final gain is held through Release. It works without an
Attack/Release Envelope and can coexist with Pitch and Formant Curves. A
curve-free Note follows the prior render path; unity gain is PCM-identical.
Each expanded curve-bearing Note adds one Voice-sized output to the existing
`intermediate_channel_frames` plan. The bounded curve has at most 256 points.
MIDI Export reports this information loss and accepts it with the existing
`--allow-lossy` option.

Timeline includes effective Gate-relative fractions, mapped Voice-local
frame offsets, and gains. Semantic edits that change other Note fields retain
the curve as an untouched JSON field. The public
[`per-note-amplitude-curve` example](../examples/authoring/per_note_amplitude_curve.json)
demonstrates GM Instrument, FormantSynth, and un-enveloped Sine Notes with
crescendo/diminuendo shapes, stereo Pan, and Pitch/Formant Curve combinations.
Discover it with `functone examples show per-note-amplitude-curve`.

### MP12a Wah Effects

`wah`, `auto_wah`, and `lfo_wah` are Pure, same-channel effects. They preserve
the positioned input extent and do not add a tail. All three use the existing
unity-at-center Band-pass response, exponential mapping from
`min_frequency_hz` to `max_frequency_hz`, and a 2 ms one-pole smoothing of
filter position. `q` is finite in `[0.5, 12]`, `mix` is in `[0, 1]`, the
minimum frequency is at least 20 Hz, and the maximum is below Nyquist.

Manual `wah` takes `audio` and normalized `position` Control inputs. Position
0 is heel and 1 is toe. The Control is evaluated in absolute frame
coordinates; the bounded Early CLI subset accepts constant bindings and
`control_source` frame curves or samples. Every supplied Control value must be
in `[0, 1]`; invalid values are rejected in Preflight. Seconds- and
beat-domain Control Curves are not currently lowered by this Early CLI path.

`auto_wah` derives one linked peak envelope from all input channels, starts
from zero, and applies separate attack/release one-pole smoothing. Its dBFS
low/high bounds map the envelope into the sweep range; `sweep_direction` is
`up` or `down`. `lfo_wah` uses the existing deterministic sine LFO, with phase
relative to the input's first frame; rate zero holds the phase's static
position. Filter states remain independent per channel, with no crossfeed.

Wah has no pedal-device or MIDI CC runtime control. It is a time-varying
filter, so output peaks may exceed input peaks. The comparison
[`wah` example](../examples/early_cli/wah_comparison_project.json) uses GM
Program 29 Version 2 and exposes Dry, Manual, Auto Up/Down, and LFO outputs.
Inspect `functone operations info wah --json`,
`functone operations info auto_wah --json`, or
`functone operations info lfo_wah --json`.

### MP12b Drive Effects

`waveshaper` exposes the existing un-oversampled Tanh, Cubic, and Hard Clip
curves with required linear `drive` and `[0,1]` `mix`. Nonlinear harmonics can
alias. `distortion` exposes the existing oversampled path, adding `[0,1]`
`tone` and `oversample_factor` in `{1,2,4,8}`. Tone retains the DSP's
logarithmic cutoff mapping. Both Operations preserve channels and frame extent,
are Pure, and do not auto-compensate gain or extend tails. Explicit `gain` may
be placed afterwards as needed.

Distortion Preflight uses the same checked plan as the DSP for sample-rate and
frame oversampling, both live auxiliary PCM buffers, kernel storage, and
platform dimensions. Combined auxiliary storage is capped at 128 MiB for the
explicit Operation and Distortion Effect Presets; the ordinary Resource Profile
limits are unchanged. See the [drive comparison example](../examples/early_cli/drive_effects_project.json)
or run `functone examples show drive-effects`.

### MP12c Guitar Amp and Cabinet

`guitar_amp` is a generic algorithmic tone model. Its required parameters are
`kind` (`clean`, `tanh`, `cubic`, or `hard_clip`), linear `drive` in `[0,12]`,
`bass_db`, `mid_db`, and `treble_db` in `[-12,12]`, `master_db` in `[-24,12]`,
and `oversample_factor` in `{1,2,4,8}`. Clean is linear and requires factor 1;
other kinds reuse the existing Distortion shaper at maximum Tone and wet-only,
then apply the EQ. Fixed centers are 75 Hz input HPF, 120 Hz Low Shelf, 750 Hz
Peaking EQ, and 3 kHz High Shelf. Clean does not run oversampling.

`guitar_cabinet` requires `low_cut_hz`, `resonance_hz`,
`resonance_gain_db`, `mid_hz`, `mid_gain_db`, and `high_cut_hz`. Frequencies
must be finite, positive, and below Nyquist; `low_cut_hz < high_cut_hz` and
both EQ gains are in `[-12,12]` dB. The chain is HPF, Q=1 resonance Peaking,
Q=0.9 mid Peaking, and two cascaded second-order Low-pass sections, each
Q=1/sqrt(2). The two sections do not form a fourth-order Butterworth
alignment.

Both Pure Operations preserve the input channel count, start, and frame count.
Neither adds a tail; put `audio_pad` before them if filter history needs more
rendered frames. They do not normalize, limit, or add noise. The amp's
nonlinear path and its transient Biquad scratch share a checked 128 MiB
auxiliary-memory ceiling with the existing Distortion plan. Resource Profile
PCM budgets remain separate. The [five-output comparison Project](../examples/early_cli/guitar_amp_cabinet_project.json)
uses GM Clean Guitar v2 after the Sequence Renderer, with dry, clean amp plus
cabinet, crunch, crunch plus cabinet, and high-gain plus cabinet taps. Run
`functone examples show guitar-amp-cabinet` to retrieve it.

### MP12d guitar Effect Presets

The catalog includes `auto_wah_funk`, `auto_wah_reverse`,
`lfo_wah_classic`, `waveshaper_soft_saturation`, `guitar_amp_clean`,
`guitar_amp_crunch`, `guitar_amp_high_gain`, `guitar_cabinet_warm`, and
`guitar_cabinet_bright`. Query `functone presets info
effect:guitar_amp_crunch --json` for its fixed settings. These presets lower
through the same typed Spec and AudioOp as their explicit Operations and still
run ordinary Resource Preflight. `effect_preset` does not support per-instance
overrides; use `guitar_amp`, `guitar_cabinet`, `auto_wah`, `lfo_wah`, or
`waveshaper` to change values. Manual `wah` is explicit because it requires
an absolute-frame Control input. See the six copy-and-edit
[guitar recipe Projects](INSTRUMENT_EFFECT_RECIPES.md#mp12-guitar-effect-presets-and-recipes).
