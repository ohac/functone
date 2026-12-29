# CY7c.6b.2 — ABI v2 Standalone Instrument Test

Status: **Complete** for the bounded standalone ABI v2 Instrument workflow.
CY7c.6b.3, the CY7c.6b aggregate milestone, and CY7c.6c remain incomplete.

## Implementation

`functone plugin test BUNDLE` now dispatches the already version-validated
Manifest to the existing version-specific path. ABI v1 Source test execution
keeps its prior defaults, flags, output and JSON. V1 rejects v2-only event,
block, and Fuel options; v2 rejects v1-only frequency, velocity and `--fuel`
options. ABI v2 Effect and Resonator Bundles are recognized and explicitly
refused by this Instrument-only command.

The v2 path builds a minimal typed Project v2 scheduler input and calls the
existing `render_target`, `PluginRuntime`, `InstrumentInstanceV2`, Fuel Ledger,
parameter validator, block clamp, Event-to-ABI conversion, and PCM24 WAV
encoder. It does not implement a second Host or allocator. A single persistent
Guest Instance processes the complete extent from frame zero, including silent
blocks, then is destroyed before output publication. Existing Project v2 block
and Fuel defaults / ceilings are unchanged.

The command accepts:

```text
functone plugin test BUNDLE --sample-rate HZ --frames N
  [--events FILE.json] [--seed N] [--plugin-block-frames N]
  [--plugin-fuel-per-call N] [--plugin-fuel-per-note N]
  [--plugin-fuel-total N] -o OUTPUT.wav [--json]
```

The Block Size allowlist is 256, 512, 1024, 2048, and 4096. Default requested
ceiling is 4096, clamped by the Manifest `max_block_frames`. Create Config and
the scheduler use the same effective size. `--plugin-fuel-per-note` means the
cumulative per-Instrument budget for ABI v2. Fuel settings use the unchanged
CY7c.6a defaults and hard ceilings.

## Event file contract

The bounded file is at most 16 MiB and has this top-level shape:

```json
{"events":[
  {"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":0.8},
  {"absolute_frame":24000,"sequence":1,"event_type":"choke"}
]}
```

Event objects reuse Project v2 fields and validation. The parser rejects
duplicate JSON keys at every object depth, unknown fields, explicit null in
typed optional payloads, oversized Event type strings, more than 100,000
events, duplicate `(absolute_frame, sequence)`, an event at or after the render
extent, malformed payloads, unsupported event types, and invalid Note ID
lifecycle. Events are sorted deterministically by `(absolute_frame, sequence)`.
Note On/Off, Strike, Choke, Pedal, and Reset are supported when declared by the
Manifest. `all_notes_off` is deliberately rejected by this standalone command.
The JSON is converted to the ABI v2 Event record by the same conversion used
by Project v2; it is never passed as Guest data. Process calls remain
continuous and a boundary event is delivered at offset zero in the next block.

There is no external Asset loader. Missing required Parameter defaults are
rejected by the existing Manifest Parameter validation. A Guest that requires
an asset receives no fabricated placeholder; Create failure prevents WAV
publication.

## Verification

The new `scripts/test-cy7c6b2-standalone.sh` builds the public synthetic
CY7c.1 Resonator Guest (with its Pedal probe) and a temporary v2 Bundle. It
renders the same 96,000-frame schedule through standalone test and Project v2
for 256 / 512 / 1024 / 2048 / 4096 frame blocks. The schedule includes two
same-frame events, repeated Strike, Note Off, Pedal step and ramp, Choke, and
Reset. All five pairs are PCM24 byte-identical; cross-block outputs are also
identical. Process call counts are respectively 375 / 188 / 94 / 47 / 24.
An empty Event sequence is also byte-identical to an empty-producer Project.

The test additionally checks Manifest clamping from requested 4096 to 512,
per-call / per-Instrument / per-Project Fuel rejection, no publication on
failure, existing destination protection, duplicate keys, unknown fields,
null payloads, unsupported events, out-of-range frames, Note lifecycle errors,
v1/v2-specific option rejection, and explicit Effect / Resonator refusal. The
v1 smoke test uses the existing `plugins/test-sine/bundle`; no external asset
or generated sample-containing Bundle is committed.

Standalone and Project summaries have different established JSON schemas, but
their WAV bytes and reported SHA-256 match for each tested schedule. The v2
summary includes Manifest/ABI version, Plugin identity, render extent/rate,
requested/effective block size and clamp status, Event/Process/Instance
counts, reserved Guest Memory, configured Fuel policy, lifecycle Fuel usage,
WAV SHA-256/byte count, output path, and observed elapsed time. Elapsed time is
not deterministic and is not part of identity.

## Constraints

- Standalone test supports ABI v2 Instrument only. Effect and Resonator remain
  Project Audio Graph use cases.
- Render starts at frame zero; no Exact Range option is provided.
- Mono Q4.28 output is encoded to PCM24. Stereo and external Asset loading are
  not added.
- The command uses the standard finite Resource Profile limits and the
  existing Fuel ledger. It does not change Host or Manifest limits.
- v1's existing Source smoke test remains separate and unchanged in behavior.

See [Project Format v2](PROJECT_FORMAT_V2.md) and the
[Plugin Authoring Guide](PLUGIN_AUTHORING_GUIDE.md) for CLI usage. The next
stage, CY7c.6b.3, remains planned and was not started here.
