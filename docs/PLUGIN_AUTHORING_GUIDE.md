# Source Plugin Authoring Guide

This guide describes the current offline WASM Source Plugin path. A Plugin is
an explicitly authorized `wasm32-unknown-unknown` bundle. It receives no WASI,
filesystem, network, clock, or operating-system randomness imports. Plugin
audio is treated as Impure and is not stored in the persistent Sequence
Renderer Cache.

## ABI v2 Persistent Instrument example

`plugins/sine-instrument-v2` is the first direct ABI v2 Instrument in the
forward architecture. It uses Manifest v3, has a finite 32-Voice table, and
declares Note On, Note Off, and Reset. Each Note ID owns one Voice; the Guest
rejects the 33rd active Note rather than stealing a Voice. Reset Event keeps
the current Frame Clock, while Reset Export clears it. Seed and Note ID select
deterministic initial phase. Voice slots are summed in slot order and
quantized once to Q4.28 with the shared SDK helper.

Build and inspect the standalone Bundle:

```sh
nix develop -c sh plugins/sine-instrument-v2/build.sh
functone plugin inspect plugins/sine-instrument-v2/bundle --json
```

Run the full isolated Production Host / Project v3 smoke suite:

```sh
nix develop -c bash scripts/test-aa2a-sine.sh
```

The Project example is
[`examples/aa2a/sine-instrument-project-v3.json`](../examples/aa2a/sine-instrument-project-v3.json).
Its `@MODULE_SHA256@` marker is replaced by the smoke script after the Bundle
is built. The script uses a temporary Plugin Store and temporary rendered
files. The v1 `test-sine` Bundle remains separate and unchanged.

## ABI v2 static Parameters

`plugins/parameter-sine-v2` is a separate persistent Instrument Bundle. It
uses ABI v2 and Manifest v3 with `data_assets: []`; it does not replace the
ABI v1 `parameter-sine` Source or the unparameterized AA2a Instrument. The
Host resolves Manifest defaults, required fields, exact types, numeric bounds,
string byte length, and `allowed_values` before Create. The Guest independently
decodes the existing ABI v2 Parameter Table and checks its IDs, types, and
value domains during Create. It stores the resolved values for Process and
Reset; it never reads a Parameter Table during Process and does not implement
automation.

The parameter contract is:

| ID | Type | Required | Default | Constraint |
|---|---|---:|---|---|
| `partial_count` | `i64` | yes | none | 1–2 |
| `brightness` | `f64` | no | 0.5 | 0–1 inclusive |
| `include_second` | `bool` | no | `true` | Boolean |
| `style` | `string` | no | `bright` | max 16 UTF-8 bytes; `bright` or `warm` |

The second harmonic is included only when `partial_count == 2`,
`include_second` is true, and `2 × frequency < sample_rate / 2`; at or above
Nyquist it is omitted. The second-partial multiplier is
`brightness × 0.5` for `bright` or `brightness × 0.35` for `warm`. Each Voice
contributes the resulting waveform times its velocity and 0.45 gain. Voices
are summed in stable slot order and quantized once with the shared Q4.28
quantizer. Seed and Note ID determine each Voice's initial phase without a
mutable random stream.

Build and inspect the Bundle, then run the Production Host integration suite:

```sh
nix develop -c sh plugins/parameter-sine-v2/build.sh
functone plugin inspect plugins/parameter-sine-v2/bundle --json
nix develop -c bash scripts/test-aa2b-parameter-sine.sh
```

The Project example is
[`examples/aa2b/parameter-sine-project-v3.json`](../examples/aa2b/parameter-sine-project-v3.json).
Its Module hash marker is filled by the smoke test. See the
[AA2b completion record](AA2B_COMPLETION.md) for objective DFT results,
Identity scope, and regression evidence.

## Start from the parameterized example

`plugins/parameter-sine` is a standalone Cargo project. It is not a member of
the root workspace and normal Workspace Tests do not cross-compile it. The
Plugin uses the portable `functone-plugin-sdk` crate for ABI request decoding,
the four static Parameter types, bounded planar Q4.28 output, and a Source
Create / Process / Destroy trait. It currently uses Rust `std` for its Guest
allocator and floating-point math; this does not grant host I/O, and the built
module is checked to have no imports.

Build the module and update the bundle's Module hash in its Manifest:

```sh
nix develop -c sh plugins/parameter-sine/build.sh
functone plugin inspect plugins/parameter-sine/bundle --json
```

The script uses `CARGO_TARGET_DIR` from the environment or a path under `/tmp`,
builds for `wasm32-unknown-unknown`, exports linear memory, copies the module
into the bundle, and regenerates `plugin.json`. To build another independent
Plugin, use the same pattern with your crate and keep its build output outside
the Functone workspace's tracked source directories.

For a ready-to-use Native Host, the Nix standard packages `functone`,
`default`, and the backward-compatible `functone-full` alias have
`plugin-wasmtime` enabled. Use `functone-tiny` for the Plugin-disabled Nix
configuration. Both packages provide `ft` as a symlink to `functone`. Cargo's
default features remain Plugin-disabled; enable the host explicitly with
`cargo run -p functone-cli --features plugin-wasmtime -- plugin inspect ...`.
The Nix package variants and both `ft` links are verified on NixOS
x86_64-linux; other package platforms are not verified by that result.

## Manifest and Parameters

Manifest v1 requires Plugin identity, ABI, module path and SHA-256, kind, audio
ports, reproducibility declaration, Parameter schema, and capabilities. The
Host validates the schema and actual Module bytes. Keep the manifest
reproducibility field honest, but do not expect it to change the Host's
classification: Project Source Plugins are Impure.

Parameter IDs use lowercase ASCII IDs. Supported static types are `f64`,
`i64`, `bool`, and UTF-8 `string`. `minimum` and `maximum` are inclusive
numeric bounds; `max_length` is a byte limit for strings; `default` is a
typed JSON literal. A required Parameter without a default must be present in
the Project. The current Host limits a Manifest to 64 Parameters and a string
to 4096 bytes. Project values must be additional `kind: literal` entries in
the `plugin_source.parameters` object; Control or Note Field bindings are not
accepted for Plugin Parameters.

The Host resolves defaults and checks IDs, types, finite values, ranges, and
string size before Plugin DSP starts. It sends the same static Parameter Table
to Create and each Process call, then owns and releases the table after that
export returns. The ABI table is a 24-byte little-endian descriptor per value.
Numeric payloads are eight-byte aligned; all pointer/length spans are checked.
Do not treat block boundaries as automation events. Output for the same
voice-relative frames and configuration must not depend on how contiguous
Process calls are partitioned.

For discrete parameters, Manifest v1 and v2 may add an optional
`allowed_values` array:

```json
{
  "id": "preset",
  "value_type": "string",
  "required": false,
  "max_length": 24,
  "default": "kit",
  "allowed_values": ["kit", "maple_14x5_5"]
}
```

When present, the array must contain 1–64 unique values of the declared type.
Every entry must satisfy the ordinary `minimum`, `maximum`, or `max_length`
constraints, and the default must be listed. `null`, mixed types, and
non-finite numbers are rejected. Values are not coerced; `f64` membership uses
exact equality, not a tolerance. Inspect and installed Info JSON expose the
list so project authors can choose a supported value. The Host checks it
before Guest Create and reports the supplied value and allowed list on failure.
Omitting the field preserves existing behavior.

### Manifest v3 static data

Manifest v3 pairs with ABI v2 and adds a strict `data_assets` declaration
array. It does not change the ABI v2 Create Request or Asset Descriptor. The
Host checks required IDs, numeric kinds, count/byte limits, and an optional
declared digest before calling Guest Create. `media_type` and `format` are
opaque metadata: the Host does not decode a patch or audio payload to infer
its format. The Guest must parse and validate its bytes during Create and copy
anything it retains into its own bounded memory before the Create call ends.

Use the existing `functone-plugin-sdk::v2::decode_create_request` to read the
same Asset Descriptor table. SDK Asset views borrow the Create-call Guest
memory; do not retain those borrowed slices after Create. A Plugin that needs
to retain data must make a bounded Guest-owned copy. Asset changes require a
new Create/Instance. Guest code never receives a filesystem path.

The Native CLI can inspect and verify Manifest v3 Bundles and the Plugin
Manager can install/list/info them. Verify checks Manifest, Module, and
declared Bundle data-file hashes, not Guest behavior. The direct ABI v2 Host
API validates and supplies declared Assets. Project v3 can bind inline
UTF-8/Base64 data, explicitly authorized local files, and Manifest-declared
Bundle files to ABI v2 Manifest v3 Nodes; Project v1/v2 remain unchanged.
Local files require `--plugin-data-root DIR` on Validate, Render, or Stems
Render. Paths are relative to that explicit root, opened without following
symlinks, bounded before and during reading, then pinned as immutable bytes
before Guest Create. Bundle files require a Manifest SHA-256 pin and are copied
and checked by Plugin Manager installation. Standalone `plugin test` does not
take Project data bindings. See the [PD1 contract](PD1_STATIC_DATA_CONTRACT.md),
[PD2a binding contract](PD2A_INLINE_DATA_BINDING.md), and
[PD2b file binding contract](PD2B_FILE_DATA_BINDING.md).

## Add a Project Source

The example Project binds Plugin identity and standard Note context as shown
below. Replace `module_sha256` with the exact digest shown by `plugin inspect`
after building your module. Add your Manifest Parameter IDs as static typed
literal bindings:

```json
"plugin_id": { "kind": "literal", "value": "org.functone.parameter-sine" },
"plugin_version": { "kind": "literal", "value": "1.0.0" },
"module_sha256": { "kind": "literal", "value": "<64 hex digits>" },
"sample_rate": { "kind": "literal", "value": 48000 },
"channel_count": { "kind": "literal", "value": 1 },
"seed": { "kind": "literal", "value": "13" },
"frequency_hz": { "kind": "note_field", "field": "frequency_hz" },
"velocity": { "kind": "note_field", "field": "amplitude" },
"frames": { "kind": "note_field", "field": "gate_frames" },
"partial_count": { "kind": "literal", "value": 2 },
"brightness": { "kind": "literal", "value": 0.7 },
"include_second": { "kind": "literal", "value": true },
"style": { "kind": "literal", "value": "warm" }
```

The Note amplitude is passed to the Plugin as velocity once; do not multiply
it again in a wrapper unless that is deliberately part of your source's
design. The `seed` is Node configuration and is passed in the ABI Voice
Context. The same Plugin ID, Version, and module digest can be used in another
Voice Graph with a different seed and static Parameter values.

Install a Bundle for local Project use. A Project does not contain a filesystem
path and opening it never downloads or installs a Plugin:

```sh
functone plugin install plugins/parameter-sine/bundle
functone plugin list --json
functone plugin info org.functone.parameter-sine --json
functone plugin verify org.functone.parameter-sine
functone plugin path org.functone.parameter-sine
functone project validate examples/early_cli/parameterized_plugin_source_project.json
functone project render examples/early_cli/parameterized_plugin_source_project.json -o parameter-sine.wav
```

Each installation is stored below `FUNCTONE_PLUGIN_DIR`, or the platform's
user data directory. The Manager verifies the Bundle, stages only its Manifest
and declared WASM module, then publishes the validated copy without replacing
an existing ID/version. `plugin remove ID --version VERSION` removes one
version. If multiple versions of an ID are installed, specify `--version` for
`info`, `verify`, and `path`.

Discovery is version-aware: `plugin list`, installed `info`/`verify`, and
Native `inspect` validate the declared Manifest v1 or v2 schema and report its
kind. ABI v2 inspection distinguishes declared capabilities from current Host
executability and performs no Guest DSP calls. `plugin verify` checks content
integrity rather than runtime behavior. `plugin test` keeps its ABI v1 Source
smoke-test options and adds a separate ABI v2 Instrument path. The v2 path uses
one persistent Production Host instance for the full render, takes an optional
strict Event JSON file, and writes mono PCM24 WAV without replacing an existing
file:

```sh
functone plugin test ./instrument-bundle \
  --sample-rate 48000 --frames 96000 \
  --events events.json --seed 77 \
  --plugin-block-frames 1024 \
  --plugin-fuel-per-call 10000000 \
  --plugin-fuel-per-note 1000000000000 \
  --plugin-fuel-total 10000000000000 \
  -o instrument-test.wav --json
```

For bounded execution diagnostics, add `--plugin-diagnostics --json`:

```sh
functone plugin test ./instrument-bundle \
  --sample-rate 48000 --frames 96000 --events events.json \
  --plugin-block-frames 1024 --plugin-diagnostics --json \
  -o instrument-test.wav
```

This opts into the existing Project v2 Fuel histogram, lifecycle breakdown,
and Host-observed Linear Memory data. Percentiles are bucket estimates; total,
minimum, maximum, mean, and successful-call counts are Host measurements.
Without the flag, detailed histogram and Memory sampling are not enabled. JSON
failure reports still return nonzero and do not publish partial output. Inspect
and Verify do not run Guest DSP; their capability report separates declared
Manifest features from current Host, standalone, and Project v2 support.

The event file is an object with an `events` array. Each event uses Project v2
fields and absolute sample-frame timing, for example:

```json
{
  "events": [
    {"absolute_frame": 0, "sequence": 0, "event_type": "strike", "intensity": 0.8},
    {"absolute_frame": 24000, "sequence": 1, "event_type": "choke"}
  ]
}
```

Input is strict JSON: duplicate keys, unknown fields, explicit `null` payloads,
unsupported event types, duplicate `(absolute_frame, sequence)` pairs, invalid
Note ID lifecycles, and events at or after the render extent are rejected. The
Host orders events by absolute frame then sequence and converts them to the
same ABI v2 Event Records used by Project v2. `all_notes_off` is currently not
accepted by this standalone command. Note On/Off, Strike, Choke, Pedal, and
Reset are supported when declared by the Manifest. External assets are not
loaded; a Guest that needs an asset must fail Create rather than receive a
fabricated empty asset.

The v2 block option accepts 256, 512, 1024, 2048, or 4096 frames. The default
ceiling is 4096 and is clamped to the Manifest maximum. ABI v1 remains fixed at
10,000,000 Fuel per call by default. ABI v2 lifecycle calls default to
10,000,000; Process uses
`min(1,000,000,000, 10,000,000 + actual_process_frames × 2,500,000)`. An
explicit `--plugin-fuel-per-call` is fixed for every v2 Guest call and is not
automatically increased. Instance and Project cumulative ceilings remain
finite. See [CY7c.7b](CY7C7B_FUEL_POLICY.md). V2 `--plugin-fuel-per-note`
sets the cumulative per-Instrument budget. ABI v1-only `--frequency`,
`--velocity`, and `--fuel` are rejected for v2; v2 event/block/Fuel options are
rejected for v1. Standalone execution is limited to ABI v2 Instrument Bundles;
Effects and Resonators require Project v2 Audio Graph connections.

CY7c.6c.1 adds Mono/Stereo negotiation to the direct ABI v2 Production Host
API. Use the layout-aware Instrument or audio-instance constructor to request
Stereo explicitly. Output (and Effect/Resonator input) uses planar Q4.28:
left frames followed by right frames. Effect/Resonator input and output layouts
must match. Existing Mono constructors remain Mono. CY7c.6c.2 adds
Manifest-driven Stereo graph processing and channel-aware preflight.
CY7c.6c.3 exposes Stereo roots through Project v2 Full/Repeat, Node, Stem, and
Exact Range rendering. Root mixes retain Project root order, sum L and R
separately in i64, and saturate once to i32. No layout conversion or automatic
gain is performed. Mixed Mono/Stereo Stem operations keep each artifact's
declared channel count. Standalone `plugin test` remains Mono-only.

The standalone renderer is shared with Project v2's scheduler and PCM24 WAV
encoder. A public synthetic regression compares Standalone and Project output
byte-for-byte for each supported block size.

### Declarative Nix Store Registry

NixOS users can expose Bundles already in `/nix/store` without copying them to
the mutable local Install Store. Set `FUNCTONE_PLUGIN_REGISTRY` to one Registry
JSON file. The flake helper builds Registry entries with both the raw
`plugin.json` SHA-256 and the WASM Module SHA-256:

```nix
registry = functone.lib.mkPluginRegistry {
  inherit pkgs;
  bundles = [ "${functone}/plugins/ride-cymbal/bundle" ];
};
home.file.".config/functone/plugin-registry.json".source = registry;
home.sessionVariables.FUNCTONE_PLUGIN_REGISTRY = "${registry}";
```

Use the complete example in `nix/plugin-registry-example.nix`. A Home Manager
generation keeps the Registry derivation reachable; the Registry text refers
to each Bundle derivation, so those paths stay in the same Store closure. The
Registry does not itself create a GC root: an active Home Manager generation
or another rooted derivation must retain it. If no root retains the Registry,
its Bundle references can be collected too.

The Registry is read-only and has `registry_version: 1` plus a `plugins` array
of `{id, version, bundle, module_sha256, manifest_sha256}` entries. It is
limited to 1 MiB, 256 entries, and 4096-byte paths. Entries must point to real,
non-symlink directories below `/nix/store`. The Registry file itself may be a
symlink (for example through a Home Manager profile), but must resolve to a
regular bounded file. Every use verifies the Bundle Manifest, Module and both
Registry hashes. An unset `FUNCTONE_PLUGIN_REGISTRY` preserves local-only
behavior; setting it to an empty or invalid Registry fails closed.

Project resolution checks explicit `--plugin-bundle ID=PATH` first. Without
that option it compares matching local and declarative entries. When both are
present, both the Module and raw Manifest hashes must match; otherwise the
identity is a conflict and cannot be used. If equal, the declarative path is
used. `list` shows both origins; `path`, `info`, and `verify` prefer the
declarative entry. A Registry entry cannot be removed with `plugin remove`;
change the Nix configuration instead. No Store writes, install, update,
network access, or automatic discovery occurs.

For development, explicit authorization remains available and takes precedence:

```sh
functone project validate examples/early_cli/parameterized_plugin_source_project.json \
  --plugin-bundle org.functone.parameter-sine=plugins/parameter-sine/bundle
```

An explicit Bundle must match the Project's ID, Version, and Module SHA-256. A
mismatch is rejected without falling back to an installed Bundle. Installed
Bundles are checked again whenever a Project command resolves them.

Validation checks the Bundle and Resource plan without instantiating or
processing Plugin DSP. Full Render, Node Output, Stem, and Exact Range require
the same explicit authorization. ABI v1 Plugin Sources currently support mono output
only, no Audio inputs, and no Pitch/Formant Curve, Parameter automation,
external assets, MIDI event stream, or Plugin Effect. Preview Range behavior
is not a supported Plugin persistence contract. Persistent renderer Cache
reads and writes are skipped for Plugin-dependent renderers.

## Ride Source example

`plugins/ride-cymbal` is a separate, runnable ABI v1 Source example with five
static Parameters, seeded inharmonic modal recurrences, and two filtered Noise
bands. Its independent build, Project integration, measurements, and bounded
Gate/Release behavior are documented in [MP14b](MP14B_COMPLETION.md). It is a
melodic-Note Source example only: current Plugin Source does not accept GM
Percussion Notes and the example does not provide an automatic cymbal tail.
Build it with `nix develop -c sh plugins/ride-cymbal/build.sh`, then use the
generated bundle with `functone plugin inspect` and explicit `--plugin-bundle`
authorization. The comparison and CLI smoke harness are under
`benchmarks/mp14b/`.

## SDK boundary and future adapters

`functone-plugin-sdk` is portable and does not depend on Wasmtime or host file
I/O. It does not automatically export ABI symbols, provide a guest allocator,
or hide the ABI's ownership rules; an author must connect the helper API to
the required exports. The SDK forbids unsafe code. If a future SDK convenience
needs direct access to guest linear memory, unsafe pointer access must remain
in a narrowly scoped Guest-side adapter with documented ownership and bounds;
it must not be introduced into Functone's Portable Core. Other languages can
implement the documented byte ABI directly.

Asset delivery would require a separate, bounded Host-mediated design. No
file access is granted by this ABI. A future native CLAP/VST3 host would use a
separate adapter rather than extending this WASM ABI with native pointers.
Plugin Effects, automation, real-time scheduling, and arbitrary host services
are outside this milestone.
