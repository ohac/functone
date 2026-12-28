# CY7c.5 — Project v2 Audio Graph and Cymbalium External Excitation

## Result

CY7c.5 is complete. The existing Project v2 mono Q4.28 Audio Graph executed
the Cymbalium CY7c.5c Plate 128 external-force Resonator Bundle through the
Production Wasmtime Host. No ABI, Project Format, DSP, or Host resource ceiling
was changed. The Functone source tested was
`537f16f08fbad6871c9d9000ccbe7eb42e777d72`; the Cymbalium adapter began at
`190b8bfe8c74f92ace11db0098734e7f0f460b9e`, with final integration recorded
at `d8712407ff1f96345bf650be36dee89e1c2b2f60` in the
[Cymbalium final results](https://github.com/ohac/cymbalium/blob/d8712407ff1f96345bf650be36dee89e1c2b2f60/docs/CY7c.5-final-results.md).

The verified output is a 48 kHz, 48,000-frame mono PCM24 render. The Plate
Instrument feeds one external-force Resonator; Project Output roots are
selected with `outputs[].nodes`. Additional verified Projects select dry plus
resonated roots and fan one Instrument out to two independent Resonator
Instances.

## Bundle and Host verification

- `org.cymbalium.stateful` v0.1.0 Instrument Module SHA-256:
  `2d497bc6e8da091d732ef837c06891615680dedf40003bc962de45d345a564a3`
- `org.cymbalium.plate-external-resonator` v0.1.0 ABI v2 Resonator Module
  SHA-256: `1022fbaaa38966eb7e16f652dcbe11d3a5af32f6ec339f8d8ead198f9df02237`
- Manifest and Module Bundle validation, no-import checks, ABI v2 export
  validation, Project Validate, and real Project execution passed.
- Project Validate reported `guest_dsp_executed: false`.
- Full Render, Repeat, Resonator Node Output, Resonator Stem, and Exact Range
  `[12000, 36000)` matched. Exact Range PCM24 bytes matched the corresponding
  Full Render slice.
- Manifest block caps of 512 and 4096 frames produced identical PCM24 output.
- A direct Production Host run with the same Instrument module, preset, seed,
  event timeline, and 4096-frame blocks matched the Project Instrument and
  Resonator outputs after PCM24 encoding.
- Fan-out used 3 Instances and 36 Process calls: 12 calls for the shared
  Instrument and 12 for each Resonator. Each Node Output matched its Stem.

Representative Resonator-only PCM24 WAV SHA-256:

`1a6cca345176d344e93960e2dbd88165a5a8f89526e6c6d2649888695bb914a7`

Other recorded output hashes:

| Output | SHA-256 |
|---|---|
| Dry Instrument plus Resonator | `e86977c696d2e908e6529d6a9bf1c8c4dfe49f80f17d7176100caa540271e4a6` |
| Two-branch fan-out | `bf791a972d985310df3b64db87e089c524cb5c423c5be25fd84f5d5f5f5bf367` |
| Direct Host source Q4.28 | `10770d84a5c70caa597cbf9df4d25ed6d286dd0ef55e980dc09cdccbb2e51dff` |
| Direct Host Resonator Q4.28 | `bd0845b77e358ab84a97b26b57f92277186a6d9de66d32196fdf194974a9046c` |

The CLI does not expose raw Project Q4.28 buffers. The Host-to-Project
cross-path assertion is therefore exact PCM24 comparison, not a claim of raw
Project Q4.28 access.

## Resource and failure contract

For the 4096-frame Full Render, Host totals were:

| Resource | Result |
|---|---:|
| Instances / reserved Guest Memory | 2 / 134,217,728 bytes |
| Create Fuel | 3,768,106 |
| Process Fuel | 1,298,683,203 |
| Destroy Fuel | 55,557 |
| Process calls | 24 |
| Render time | 1,029.507 ms |
| Per-call Fuel ceiling | 1,000,000,000 |

The Project report does not expose the maximum individual call Fuel; the
configured ceiling is recorded above. No Host ceiling was raised. Fuel
exhaustion, a reduced Resource Profile, Project Module Hash mismatch, and
Manifest/Module Hash mismatch were rejected, each preserving a pre-existing
sentinel output. Fan-out reserved 201,326,592 bytes (192 MiB), under the
existing 256 MiB aggregate limit.

CY7c.5c's direct Host test also matched its Native Core reference across 1,
64, 256, 512, 1024, 2048, and 4096-frame partitions. The raw Q4.28 SHA-256 was
`756f0d3f220404fc984f8ee3f0e0e9b8b7ed4e099943b22edd5276dcc687f96e`; its WAV
SHA-256 was `5600e17c8d53278880f8094685ddd8f04dbdb9422b9eaa5b527ca634e04f4f2b`.
The 10M Fuel exhaustion/poison isolation probe and Module reuse passed.

## Regression and limits

- Workspace tests passed, including Core, ABI v1, ABI v2 Guest, API/SDK, and
  Asset integration suites.
- Strict Clippy passed with Cymbalium `external-input` and `hihat` features;
  formatting, Native workspace Release, and `wasm32-unknown-unknown` Guest
  Release passed.
- CY7c.3 Plate and Ride Project regression hashes matched:
  `81425a65c5e322d4f8132635851899c9404d3334418fe490f63d95f35d501ad1` and
  `8ec4d2cd1b29bc4faaced623713329abd3e82a90ee059c750885041a975f2469`.
- CY7c.4b Hi-Hat, partition, and chick regression hashes matched:
  `2c2cf3c05ddae4c7cdeba5af16cc4ce792e8ae6ce696fbc48331ded5158fe29f`,
  `2403d1618d9951aac65b7b91841663441b71b681a16b2c64cc1ebdce7ee1a4c7`, and
  `dcaf3ef53523d11311a132ee42b4bcbc176b9c1c9be4a9e68366b6d6dd095e03`.
- ABI v1 single-hit saved WAV regressions passed for Plate 128, Classic Ride,
  Natural Ride, Crash 16 Thin, and Crash 18 Medium. Plate 32 also rendered;
  no saved CY7a WAV baseline exists for that case.
- The ABI v1 P08 Project matched its known 66,001-frame WAV SHA-256
  `1f672d7edbf342a0358cb7bc133c6eb9871983a218752a769acb350e3a1bb195`.
- AI5f was not rerun; the nine canonical WAV/Stem hash and size matches from
  the CY7c.5b Functone verification are referenced.
- Cymbalium's `wasm32-wasip1` check was attempted but that target was not
  installed. Subjective listening was not performed; recorded peak, RMS,
  spectral, and tail measurements are objective measurements only.

This closure covers the supported mono graph. Stereo, audio fan-in, external
WAV/file input, and Event Producer routing to `plugin_audio` remain unsupported.
The external-force Bundle is Plate 128 Standard and retains its existing
force-scale mapping; it does not claim calibrated SI force. The physical model
uses the configured 1B per-call Fuel ceiling.
