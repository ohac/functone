# AA3c.1 Completion — Project v3 Direct Model & Canonical Baseline

## Result

AA3c.1 is complete. Project v3 is now parsed and executed as the direct
stateful Engine model. Project v2 is explicitly rejected. Project v1 remains
on its legacy path until AA3c.2. No Project v4, public portable API, Engine
operation, or Project v1 removal was introduced.

## Implementation

- Renamed the CLI Project v2 scheduler module to `project_v3.rs` and removed
  the `ProjectV2` root model and the Project v3-to-v2 field-copy conversion.
- The strict v3 decoder now constructs and validates `ProjectV3` directly;
  the validated runtime model has no version discriminator because it only
  represents v3.
- Project dispatch acquires one bounded byte buffer and uses those same bytes
  for the format probe and selected parser. The historical 64 MiB probe bound
  is retained so Project v1 reaches its legacy reader unchanged; Project v3
  still enforces its 16 MiB accepted-input limit before strict parsing. Both
  paths require a regular file.
- Project v2 is rejected with an explicit error for render, validate, and
  stems. Unknown versions and malformed/missing/type-invalid version headers
  fail closed; they do not fall through to the Project v1 reader. Project v1
  continues through its existing legacy path.
- Render failure JSON for malformed input remains machine-readable without
  invoking the legacy Project parser. Known-v3 execution errors retain their
  v3 report envelope and structured Fuel diagnostic. Standalone Instrument
  Event JSON stays a separate input format and continues using its ABI v2
  naming.
- Render summaries and user-facing help identify Project v3 as the current
  stateful Engine format. Historical Project v2 documentation is marked as
  historical.

The move is a direct-model consolidation, not a wholesale deletion of the
shared scheduler: reusable node, event, connection, buffer, static data,
resource, and render logic remains in the new module. ABI v2 wire names and
layouts were not changed. Project v1 readers and unrelated beat/tempo, MIDI,
inspection, edit, timeline, DSP, and library paths remain for AA3c.2 or later.
The exact retirement inventory is in
[`PROJECT_V1_RETIREMENT_INVENTORY.md`](PROJECT_V1_RETIREMENT_INVENTORY.md).

## Project v3 Contract and Canonical Suite

[`PROJECT_FORMAT_V3.md`](PROJECT_FORMAT_V3.md) records the current wire shape,
strict validation boundary, resource limits, v1/v2 acceptance boundary, and
SDK/Engine ownership. [`PROJECT_V3_CANONICAL_REGRESSION.md`](PROJECT_V3_CANONICAL_REGRESSION.md)
defines cases C01–C07. The executable suite is
[`scripts/test-aa3c1-project-v3.sh`](../scripts/test-aa3c1-project-v3.sh).
It composes the AA2a, AA2b, AA2c, CY7c.2b, CY7c.4a, CY7c.6b.2, Project v3
unit, and Plugin Host test evidence instead of duplicating those fixtures.

The source baseline is AA3b revision
`e4ebb8c486bee4867988b08afafe4eff2e56bf34`. Baseline AA2a and AA2b
Project-v3-shaped inputs were run from a tracked archive of that revision in
the pinned Nix development shell. Their PCM24 WAV hashes were respectively:

| Case | Frames / rate / channels | WAV bytes | Baseline SHA-256 | Current SHA-256 | Result |
|---|---:|---:|---|---|---|
| C01 sine | 48,000 / 48 kHz / mono | 144,044 | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` | exact match |
| C02 parameter sine | 48,000 / 48 kHz / mono | 144,044 | `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544` | `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544` | exact match |

[`benchmarks/aa3c1/project_v3_hashes.json`](../benchmarks/aa3c1/project_v3_hashes.json)
records the exact checked-in Plugin inputs used for the direct baseline
comparison. Both AA3b and current Release binaries rendered with the same
checked-in Module/Manifest, Project bytes, Seed, Parameters, sample rate,
block policy, and PCM24 settings. Their before/after WAV byte comparisons
passed for both C01 and C02.

The composed smoke script separately rebuilds the synthetic Guests in its
temporary source path. Those current-run build outputs were sine Module
`0cfd2b70b168b7615e7ce64fe6939a6bf2c2e290c431dd8d0c206e93794aaa36` /
Manifest `fc246decfcda1080dfa471b8a346911fab7ead7814325f86e8097d32f7e0d2f2`,
and parameter-sine Module
`30712743524621e23d796341bb63363a94ead260a895877d34afe7ab9c170d37` /
Manifest `15d7c83c9d4d722276b1d61d93b4fab7a45b2d4fb60fb0f01f223e8716b432ea`.
They differ from generated hashes observed when the same script ran in the
AA3b source archive. The checked-in Bundle artifacts were not changed; the
generated hashes are reported separately from the same-Bundle PCM comparison.

The composed suite exercised single and parameterized Instruments, reset,
block partition invariance, stateful events, audio graph/effects, node/stem/
range, static data, diagnostics, resource failures, output protection, and
the CY7c integrations. The old AI5f suite is separate and was run separately
as required; it is not relabelled as Project v3 coverage.

## Validation Evidence

Executed in this task:

- `nix develop -c cargo fmt --all --check` — passed.
- `nix develop -c cargo test --locked --workspace` — passed.
- `nix develop -c cargo test --locked --workspace --features functone-cli/plugin-wasmtime` — passed.
- Strict Clippy, all workspace targets, Plugin disabled and enabled — passed.
- Native Release workspace builds, Plugin disabled and enabled — passed.
- Workspace checks for `wasm32-unknown-unknown` and `wasm32-wasip1` — passed.
- `nix flake check` — passed on x86_64-linux. Nix reported aarch64-linux,
  aarch64-darwin, and x86_64-darwin as incompatible/omitted systems.
- Standard and Tiny Nix package builds — passed.
- Project v3 CLI/Host integration suite
  (`nix develop -c bash scripts/test-aa3c1-project-v3.sh`) — passed.
- AI5f canonical harness — all four WAVs and five Stem WAVs matched their
  SHA-256 and byte-size baselines. W08 manifest bytes/hash differed as an
  existing informational metadata difference; each declared Stem WAV hash
  and size matched.
- `git diff --check` — passed.

The Project v2 root model, v3-to-v2 construction, v2 parser dispatch, and
versioned validated-model state were removed. The scheduler module is a
rename with a net source diff of 391 added and 330 removed lines (61 net
added); most additions are direct v3 model/validation/report paths and
fail-closed v2/version handling, not a replacement Project runtime.

The first Nix package attempt omitted the renamed, not-yet-indexed source
file from Nix's Git-filtered source and failed at compile. Staging only the
module rename made the source visible; flake and both package builds then
passed. The existing pedal unit test remains ignored because it requires a
separate pedal-probe Bundle; the CY7c.4a production integration script ran
and passed. Platform execution beyond this NixOS x86_64-linux environment is
not claimed.

## AA3c.2 Handoff

AA3c.2 owns Project v1 reader/runtime retirement. Before removal it must
classify the legacy CLI, Sequence/Voice Graph, MIDI and library dependencies,
preserve reusable DSP/math/MIDI/sequence utilities, and replace any required
legacy-only evidence with the Project v3 canonical suite. AA3c.1 does not
declare Project v1 retired and does not resolve the AA4 public Validator API.
