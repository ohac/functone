# CY7c.6b — ABI v2 Plugin CLI Support

Status: **Complete** for version-aware Bundle discovery, standalone ABI v2
Instrument testing, and bounded execution diagnostics. CY7c.6c remains
planned.

## Integrated result

CY7c.6b.1 added Manifest-version dispatch for inspect, info, verify, and list.
The bounded Manifest header is only a dispatch hint; the complete matching
v1/v2 validator verifies the selected schema, identity, paths and hashes. No
fallback across versions occurs. Inspection distinguishes declaration from
current Host, standalone test, and Project v2 support. Verify checks integrity,
not Guest DSP behavior. Tiny builds retain Bundle management and verification
without WASM execution.

CY7c.6b.2 added a standalone persistent ABI v2 Instrument test using the
Production Wasmtime Host and Project v2 scheduler. It maintains one Instance
and Frame Clock across blocks and uses the common Q4.28-to-PCM24 path. Effects,
Resonators, Stereo and external Asset loading are not standalone Instrument
test features.

CY7c.6b.3 added opt-in `--plugin-diagnostics --json`, reusing the Project v2
65-bucket Process Fuel histogram, lifecycle ledger and Host-observed Linear
Memory sampler. It added structured nonzero JSON failure reports and
capability classification. Diagnostics do not add Guest DSP calls.

## CLI examples

```sh
functone plugin inspect ./bundle --json
functone plugin verify org.functone.cy7c1.resonator --version 0.1.0 --json
functone plugin test ./bundle --sample-rate 48000 --frames 96000 \
  --events events.json --plugin-block-frames 1024 \
  --plugin-diagnostics --json -o test.wav
```

Successful standalone output retains the CY7c.6b.2 schema and adds
`requested_plugin_block_frames`, `effective_plugin_block_frames`, and the
common `fuel` summary. `fuel.diagnostics` is populated only when requested.
Failure reports provide `status`, `code`, `message`, identity/version where
known, lifecycle `stage`, and nullable budget/block fields. Fuel failure keeps
the existing structured Fuel diagnostic. Errors return nonzero even when JSON
is printed; output publication remains atomic/new-only.

## Regression evidence

The public synthetic CY7c.1 Resonator is built in a temporary directory and
tested against Project v2. The 96,000-frame standalone/project PCM24 files
match for blocks 256/512/1024/2048/4096; Process counts are 375/188/94/47/24.
Diagnostics on/off tests compare WAV bytes and total Fuel. The script also
checks the 512-frame Manifest clamp, strict Event rejection, malformed v2
Manifest reporting, per-call/instance/project Fuel rejection, failed-output
protection, and explicit Effect/Resonator refusal. v1 Source test behavior is
covered with the existing synthetic sine Bundle.

Full combined regression results and exact artifact hashes are recorded in
the CY7c.6b.3 commit report. No piano, Cymbalium, or SF2 external Bundle was
imported. ABI v1 and Project v1 contracts are unchanged. Stereo execution is
still CY7c.6c scope.
