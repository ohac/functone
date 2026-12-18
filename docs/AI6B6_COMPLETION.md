# AI6b.6 — Workflow Verification

Status: **Complete** for this development-team workflow verification. AI6b is
complete. AI6c–AI6f and AI6 overall remain not started/in progress as shown
in the Roadmap. This is not an independent acceptance trial and does not
include a listening evaluation.

## Starting point and scope

- Requested baseline, starting `HEAD`, and local `origin/main`:
  `0afa7279392a269ffc427b410f310ef382debc30` on `main`.
- Tracked worktree was clean. Four pre-existing submission ZIPs and
  `benchmarks/ai5c/__pycache__/` were left untouched and excluded.
- Existing `origin` fetch and push URLs were both
  `git@github.com:ohac/functone.git`.
- No Production or build input changed. Workflow scripts, sanitized result
  metadata, this record, and roadmap status are the only task changes.
- Native Release CLI: `functone 0.1.0`, SHA-256
  `c1f6f86e64ba10e00d698fed0a25e095f653233e5a24a0203f805e6fb253ffc2`.
- Host was the project's NixOS x86_64 development host (AMD Ryzen 9 5900X).
  The temporary song and all derived audio/project artifacts were written
  under `/tmp`; they are not committed. Numeric results are verification
  evidence, not an artistic rating.

The repeatable commands and private-input boundary are in
[`benchmarks/ai6b6/README.md`](../benchmarks/ai6b6/README.md). Sanitized
machine-readable observations are in
[`benchmarks/ai6b6/workflow_results.json`](../benchmarks/ai6b6/workflow_results.json).

## Empty Song Directory authoring loop

The run began in a new empty Song Directory and copied the public
[`GM Electric Piano Envelope Example`](../examples/authoring/gm_electric_piano_envelope.json)
and [`GM Percussion Envelope Example`](../examples/authoring/gm_percussion_envelope.json).
The derived two-bar, 48 kHz Project used explicit paired Instrument and
Percussion Attack/Release envelopes. The Percussion Voice uses Gate-following
Frames. Capabilities and Project inspection were queried before validation.
Both baseline and edited Projects passed `validate`; the baseline used the
`standard` Resource Profile with 46 expanded Notes, 207,944 planned output
frames, 621,602 renderer-output frames, 1,928,276 cumulative Voice Graph
node-frames, and 1,245,434 intermediate channel-frames. These are plan
quantities, not heap or RSS measurements.

The baseline Full Render was PCM24 stereo, 48 kHz, 207,944 frames (4.332 s),
SHA-256 `7a605298fbeea8272d3bedc8cf679d80c8513d677f148f9a8be4645bbb0f46ce`.
Its whole-file Sample Peak was -8.876 dBFS and RMS -25.757 dBFS. One
multi-output render produced five Node Taps and PCM WAV Domain analyses;
Manifest hashes and byte counts matched the actual WAV files. Piano Raw,
Guitar Raw, Percussion and Mix taps were unchanged by the edit. The
post-Guitar Gain Tap changed from
`77cd2797e1cd2a2a2783428c3f2c794f6b667014cc77e75876ed6682f4c749a2` to
`aae0c42ddedb06f56444c8b3a505cfec249a5f4a62d8b26d5415a1ec6b511988`.
The edited Mix SHA-256 was
`d738182b8caef91fbe83e0f2e27d36a8607512e3fde123f0936bbb06cc524a27`;
rendering that same edited Project again produced the same hash. The Mix
Peak/RMS changed from -8.876/-25.757 dBFS to -6.519/-25.398 dBFS.

The test selected a linear Guitar Gain of 7.5. A preliminary 16.0 value was
rejected because it exceeds the representable Q4.28 parameter range; the
candidate was corrected and validated. No per-stem normalization was used.
The tap meanings are graph Node Taps, not Solo Renders or Mix Contributions.

### Matched GM reference taps

The guide's GM table was used as a starting point, then the two candidate
presets were compared in this Project with matching conditions: E4/MIDI 64,
amplitude 0.3, 112 BPM, half-beat Gate (12,857 frames), 48 kHz mono PCM24,
`pcm_wav` domain, and the same 0..12,857-frame Gate window. The Piano tap
measured Peak/RMS -12.990/-17.360 dBFS; GM Program 29 Muted Guitar measured
-21.940/-40.804 dBFS. Their RMS difference was 23.444 dB, reproducing the
AI6b.5 table's 23.435 dB relative gap within 0.01 dB. This verifies the
relative difference for this matched Node Tap condition; it does not align
the private historical absolute levels or establish a universal gain
correction. Analysis windows include the shared Attack but exclude the
post-Gate Release tail. No human or audio-capable-AI listening was performed.

## T03 long-form Resource Profile check

The private original T03 Project was read without modification. The existing
AI6b.3b repeat-3 generator derived a 1,164-note T03-shaped Project with
9,367,648 output frames (195.159 s actual) at 48 kHz stereo. The derived
Project and render remained outside the repository.

Under `large`, validation stopped at the first fail-fast limit:
`intermediate_channel_frames` 128,315,072 / 128,000,000, excess 315,072.
This is a partial Resource report; unvisited plan items are not inferred. The
same Project validated under `native_authoring` with a complete plan:

| Resource | Planned | Limit |
|---|---:|---:|
| expanded_notes | 1,164 | 8,192 |
| output_frames | 9,367,648 | 32,000,000 |
| renderer_output_frames_sum | 45,758,240 | 128,000,000 |
| cumulative_voice_graph_node_frames | 81,396,806 | 128,000,000 |
| intermediate_channel_frames | 368,561,920 | 512,000,000 |

The `native_authoring` Full Render succeeded as PCM24 stereo with SHA-256
`77f6cd71f805d59f0ee1196f56365a8fa682790f8c2040e220e1eb5b6a9a20e4`.
This establishes one tested composition shape on this host, not a universal
195-second guarantee or minimum RAM requirement. The six-root Stem request
was rejected by its distinct `selected_root_channel_frames` budget at
73,405,184 / 64,000,000. Project-wide Preflight passing does not override
that Stem-specific cap. AI6b.4c's 320-second repetitive Jazz success is
shape-specific; its T03 repeat-5 case still fails the independent cumulative
Voice Graph frame limit. No 5-minute T03 or broad host guarantee is claimed.

## Finding dispositions reviewed

| Finding | AI6b.6 evidence and disposition |
|---|---|
| F-AI6A-001 / 010 / 014 / 015 | The ~195 s T03-shaped Project is admitted by explicit `native_authoring` and renders; `large` still rejects at its unchanged intermediate-work cap. Long multi-root Stems and the T03 repeat-5 Voice Graph cap remain. Resource plan is not memory use. Residual limits proceed to AI6c/AI6e context; no limit change here. |
| F-AI6A-002 | No reproducible ID-character problem was established in prior review; no new evidence changes that status. |
| F-AI6A-003 | Explicit paired envelopes are demonstrated in both public Examples and the derived Project workflow. Envelope-free Gate discontinuities remain possible; not claimed universally fixed. |
| F-AI6A-004 / 005 / 006 / 012 / 017 | Numeric tap checks do not establish the reported musical/perceptual issues. No listening was done; remain subjective or unresolved. |
| F-AI6A-007 | The Song Directory workflow saves v1/v2 Project JSON and WAVs side by side, with repeat hash evidence. Broader Generator-vs-Project workflow demand remains an AI6d question. |
| F-AI6A-008 | AI6b.5's source table and this same-condition Node Tap comparison support a large program-dependent level difference. They do not imply automatic normalization or an artistic defect. |
| F-AI6A-009 | Explicit paired Gate-following GM Percussion Envelope is used and validates/renders through the public Example-derived workflow; AI6b.2 regression evidence remains the implementation verification. |
| F-AI6A-011 | This workflow used a small standard-library Python script, but does not establish broad Python Helper demand; AI6d may evaluate it. |
| F-AI6A-013 | Note-level Release remains deferred; current demonstrated envelope configuration is renderer/Voice-Graph scoped. |
| F-AI6A-016 | Fixed-second Delay semantics and unknown author intent remain unchanged. |
| F-AI6A-018 | This is a developer-run check, not independent acceptance. Fresh-agent evidence remains for AI6e. |

## Verification and boundaries

Executed for this workflow:

- The empty-directory script completed capabilities/inspection, validation,
  Full Render, WAV info/analysis, five Node Taps with PCM analysis, the
  matched-note comparison, edited validation/render/analysis, and same-input
  rerender hash check.
- The T03 profile script completed the `large` rejection, full
  `native_authoring` validation, Native Full Render, and distinct six-root
  Stem rejection.
- Generated Project/WAV hash and Stem Manifest/file checks were recorded.
- This verification is numerical only; no listening review or independent
  agent trial was performed.

The broad canonical WAV/Stem regression (4 WAVs + 5 Stems), Native/Workspace,
WASI, WASM and Nix evidence is reused from
[`AI6B4C_COMPLETION.md`](AI6B4C_COMPLETION.md): that record is from the same
Production/build-input state, and this milestone changes only scripts,
sanitized measurement metadata and documentation. Those checks were not
rerun for AI6b.6. No CI run is claimed for this commit. AI6c must assess
binary acquisition, release availability, versions and platform discovery;
AI6e must supply independent acceptance evidence. AI5d Persistent Render
Cache remains Deferred. The simultaneous-live-audio budget, Freeze and other
long-form limits also remain deferred.

## Final state

- AI6a: Complete.
- AI6b.1–AI6b.6: Complete; AI6b: Complete.
- AI6c–AI6f: Not started; AI6: In progress.
- AI5: Complete; AI5d: Deferred.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open; H.3g/H.3/M5.1:
  Incomplete / Deferred.
