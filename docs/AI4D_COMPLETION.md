# AI4d — Analysis-driven Editing Integration

## Status and scope

AI4d is complete for the bounded existing CLI workflow. AI4a–AI4d and AI4
are complete. AI5 and AI6 remain planned. This integration added no Production
CLI, DSP, Project Format, or analysis algorithm; it adds a deterministic
end-to-end integration test and records practical measurements. H.3g.8b.2
Step 3 remains unstarted, F-H3G8A-01 remains Open, and H.3g/H.3/M5.1 remain
incomplete.

Functone supplies inspection, frame/time information, render artifacts,
objective analysis, validation, and bounded semantic edits. A user or AI
supplies the musical objective, hypothesis, interpretation, and decision.
Metrics alone do not establish musical quality, causal responsibility, or an
automatic correction.

## Environment and trial method

The start state was `main` at `40c4a38fb2c564993f5dcffa3a5bc4977d21b2ee`,
matching local `origin/main`, with a clean worktree. The pinned Nix
development environment provided Cargo/Rust 1.85.1. All generated Projects,
WAVs, Requests, and reports were placed in a temporary directory outside the
repository. Existing example Projects and source assets were not changed.

The same Codex implementation agent performed the exploratory CLI workflow
with repository and source context available; this was not an independent or
blind AI evaluation. No separate AI session was used. No audio was auditioned.
The reproducible integration test does not attempt to encode subjective
language-model decisions.

## D1–D3: localized Note changes

A short 48 kHz stereo fixture was derived in the temporary directory from
`examples/early_cli/tempo_map_discovery_project.json`. Its first Note (`c4`)
was authored at amplitude 0.8 and the other three at 0.25. The first Note was
the isolated high event. The source Project SHA-256 was
`5a6a70f7dd838d10165a35686af5b0dfe3f833cd920f51f630f32c7f07af79aa`.

| Case | Objective and procedure | Result / decision |
|---|---|---|
| D1 | `project timeline` located `c4` at frame 0; time-domain analysis measured the full file and `[0, 24000)`. A SHA-preconditioned `scale_note_amplitude` request changed only `c4` by factor 0.3125, after dry-run. | Local peak fell from 0.7483314276 (-2.51812 dBFS) to 0.2338535786 (-12.62112 dBFS), a -10.1030 dB change. The first-window RMS fell from 0.3794351237 to 0.1185734763. Start frame and extent stayed the same. Full-file peak/RMS changed from 0.7483314276 / 0.1788363839 to 0.2338535786 / 0.0643762932. **accept** for the stated local-peak objective. |
| D2 | A temporary fixture shortened the first Note gate to 0.5 beat. `project timeline --sequence melody --range 0s:1s --all` and `analyze --window 0.1s` were compared. | Timeline shows `c4` ending at frame 12000 and `e4` beginning at 24000. Exact and -60 dBFS threshold silence both reported `[12000, 24001)` (about 250.02 ms; the first sample at the next Sine onset is also exactly zero). This fixture intentionally contains a rest. **no_edit_required**; detection is not a diagnosis rule. |
| D3 | The same fixture was made stereo with all Notes initially panned right; `set_note_pan` moved only dominant `c4` from +0.75 to -0.75. The chosen measurement target was +7 dB left RMS balance. | L/R RMS balance changed from -8.45098 dB to +7.48122 dB, within 0.482 dB of the declared target. Correlation changed from 1.0 to 0.92233; total RMS and peak stayed effectively unchanged. Dry-run did not create its candidate. **accept** for the stated balance target; correlation and balance are distinct measures. |

D1 used a new Project path, verified its input hash remained unchanged,
validated the candidate, and compared matching 48 kHz stereo PCM24 full and
half-second analyses. D3 also used a separate output Project. The dedicated
`project_edit` integration test now covers this loop and checks the local
peak ratio against the requested amplitude factor, unchanged timing/source,
dry-run non-publication, successful validation, and post-edit render.

## D4: Frequency of Blue low-frequency observations

The existing five Node Taps (`piano`, `bass`, `drums`, `balance`, `room`) were
rendered as 48 kHz stereo PCM24, 1,536,000-frame full outputs. Analysis used
the same source Manifest and identical full-file ranges with FFT 4096 / Hop
2048 and FFT 16384 / Hop 8192. Values below are absolute one-sided bin Power
and the ratio to that tap's total spectral Power. The ratio is not a mix
contribution estimate.

| Tap | DC offset | <20 Hz Power (4096 / 16384) | <20 Hz ratio (4096 / 16384) | Sub-bass Power (4096 / 16384) | Bass Power (4096 / 16384) | Centroid Hz (4096 / 16384) |
|---|---:|---:|---:|---:|---:|---:|
| piano | -0.00712996 | 0.000154756 / 0.000157575 | 0.07130 / 0.07238 | 0.000006273 / 0.000005020 | 0.000884308 / 0.000881024 | 340.159 / 339.909 |
| bass | 0.00000519 | 0.0000000077 / 0.0000000087 | 0.0000708 / 0.0000797 | 0.0000000363 / 0.0000000250 | 0.000010011 / 0.000009763 | 767.944 / 768.219 |
| drums | 0.00037414 | 0.000005400 / 0.000005965 | 0.001780 / 0.001974 | 0.0010983 / 0.0010219 | 0.0012127 / 0.0012802 | 3013.190 / 3004.787 |
| balance | -0.00492259 | 0.000075162 / 0.000076580 | 0.06395 / 0.06496 | 0.000038978 / 0.000035396 | 0.000478072 / 0.000479624 | 565.230 / 562.769 |
| room | -0.00541370 | 0.000068444 / 0.000069723 | 0.07956 / 0.08078 | 0.000026986 / 0.000024466 | 0.000336358 / 0.000337475 | 555.843 / 553.279 |

The FFT window count was 749 at size 4096 and 186 at size 16384. For the
larger FFT, coverage ended 4096 frames before the selected range end because
the incomplete final FFT window is excluded. The consistent nonzero low-band
measurements in piano, balance, and room are observations of these specific
Node Taps under Hann-windowed bin-center band assignment. DC offset is a
separate time-domain measure. Neither identifies a fault or proves that a
tap caused a Final Output component; Mix coefficients, phase, correlation,
shared Effects, and nonlinearity prevent adding these powers as contributions.
No EQ was added.

## D5: explicit final Gain objective

`examples/early_cli/sine_gain_project.json` was copied. Its Gain parameter at
`/graphs/main/nodes/level/parameters/gain/value` was changed in the copy from
0.5 to 0.8 with a managed JSON edit because Edit Request v1 has no Graph
Parameter action. Both candidates validated and were full-rendered as mono
48 kHz PCM24, 48,000 frames. The explicit objective was to increase level
while remaining at or below -3 dBTP.

| Measurement | Before | After | Delta |
|---|---:|---:|---:|
| Sample Peak | 0.3999999762 (-7.958801 dBFS) | 0.6399999857 (-3.876401 dBFS) | +4.082400 dB |
| RMS | 0.2828427122 (-10.969100 dBFS) | 0.4525483392 (-6.886700 dBFS) | +4.082400 dB |
| Integrated Loudness | -11.652172 LUFS | -7.569772 LUFS | +4.082400 LU |
| True Peak | 0.4003382623 (-7.951458 dBTP) | 0.6405411959 (-3.869059 dBTP) | +4.082399 dB |
| PCM full-scale count | 0 | 0 | 0 |

The measured change matches `20*log10(0.8/0.5) = 4.082400 dB` within the
reported precision and met this fixture's target. This does not generalize to
Gain ahead of nonlinear processing, whose response and Loudness gating can
change, and does not establish a universal LUFS target.

## D6–D8: coordinate, effect, and sharing checks

| Case | Test | Result / decision |
|---|---|---|
| D6 | Five FBlue Taps rendered with exact range `8s:12s`, then `piano.wav` analyzed over WAV-local `1s:2s`. | Stem manifest range is Node-local `[384000,576000)`; the 4-second WAV has local `[0,192000)`. The one-second analysis is WAV-local `[48000,96000)` and maps to Node-local `[432000,480000)`. Normal Preview of the same requested range is also 192,000 frames but starts at its own WAV frame 0 and has no inferred Node mapping. Preview and Exact are not interchangeable; Stem Preview remains unsupported. **pass**. |
| D7 | The existing `mp2a_effects_project.json` was rendered as `drums`, `eq`, `compress`, and `limit` Node Taps. Internal time/spectral and PCM analyses were compared; PCM WAVs were also measured for Loudness and True Peak. | The `drums` internal peak is 1.0547502, while its PCM24 artifact has 4 out-of-range samples and decoded sample peak 0.9999998808. `eq` RMS/peak are 0.1192962/0.8087121; after Compressor they are 0.1011688/0.8213217, with Integrated Loudness moving -21.07450 to -21.83050 LUFS. The limiter output is byte-identical to compressor output in this particular fixture (it did not further alter that signal). Manifest reconstruction remains `not_guaranteed`. This demonstrates PCM rail effects and a changed signal across a nonlinear stage, not a general reconstruction statement. No separate sidechain input was present in this fixture. **pass**. |
| D8 | On `multi_part_project.json`, direct references show `song` has `phrase_a` and `phrase_b` instances using shared `phrase`. A hash-preconditioned `detach_instance` copied `phrase_a` to `phrase_a_detached`; a second request scaled only its `p1` by 0.5. | Source and detached-only full render SHA-256 are both `705f4865c1858cba9d0d70d250755508cd9e493f781237b6057ad13598f61261`. The edited `[0,24000)` render differs; the non-target `[96000,120000)` render remains byte-identical to the detached-only counterpart. Both requests were dry-run before save with source hashes; the source Project was unchanged. **accept** for this supported non-nested case. |

For D7 the PCM Render Manifest's reconstruction status was not modified by
analysis. The render was a single prepared multi-output run under `standard`;
its Resource Usage was estimated by existing Composition Preflight, not an
RSS measurement. Internal Loudness and True Peak were not requested because
AI4c.3 explicitly rejects them for internal Q4.28 buffers.

## D9: comparison decisions

Before/After reports were compared only when sample rate, channel count,
encoding, frame range, analysis Domain, and settings matched. D1/D3 use the
same fixture and half-open full/range coordinates; D5 uses the same mono,
48 kHz full WAV measurement methods. Linear amplitude, dBFS, LUFS difference,
Power, and Power Ratio were kept separate. No null measurement was replaced
with zero. Decisions were: D1 accept for its local Peak objective; D2
no-edit-required because the authored gap is intentional; D3 accept for the
explicit balance target; D4 and D7 no-edit-required because measurements did
not define a corrective objective; D5 accept for its stated peak-headroom
objective; D6 no-edit-required; D8 accept for the selected supported
instance; D10 no-edit-required. These decisions measure the stated objective
only, not subjective musical improvement.

## D10: external WAV

A one-second, 48 kHz stereo PCM16, 440 Hz sine at amplitude 0.5 was generated
in the temporary directory independently of any Functone Project. Its WAV
SHA-256 was
`13999774e92883fb24cd26683f43544f2e4fb6d52ef432611d97b303d760849f`.
`functone analyze` identified it only as a WAV: 48,000 frames, stereo,
PCM16, with no Project ID, Node, or Timeline Mapping. Measured values were
Peak 0.5 (-6.020600 dBFS), RMS 0.3535426799 (-9.031163 dBFS), DC 0,
correlation 1, Integrated Loudness -6.703935 LUFS, and estimated True Peak
0.5004007816 (-6.013640 dBTP). This verifies external-signal analysis without
invented Project provenance.

## Deterministic test, Regression, and AI workflow

`cargo test -p functone-cli --test project_edit --locked` passed 6 tests,
including the added analysis-guided amplitude-edit loop. Existing
AI4c.3 verification covers Stem Domain separation and manifest/timeline
mapping; AI3's tests cover detach, stale-input protection, and occurrence
rejection. No Production code or dependency changed.

All four baseline PCM24 WAV hashes matched on rerender:

| Fixture | SHA-256 | Result |
|---|---|---|
| 32-bar Jazz (`large`) | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | match |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | match |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | match |
| Frequency of Blue Preview 8s:12s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | match |

The five FBlue Stem hashes also matched their AI4c.2 records:

| Stem | SHA-256 |
|---|---|
| piano | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` |
| bass | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` |
| drums | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` |
| balance | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` |
| room | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |

The actual Discovery-first sequence used Capabilities/Project Inspection,
direct References, Timeline queries, Node Tap rendering, Manifest-aware Stem
Analysis, versioned Edit Requests with `input_sha256`, dry-run, new Project
paths, validation, rerender and analysis. Summary rows and coarse/focused
reports were enough for the documented comparisons; all-bin output was not
needed. This is a same-agent workflow check, not a blind capability score.

## Known limits and follow-up classification

| Priority | Finding | Current behavior / workaround | Suggested stage |
|---|---|---|---|
| A — blocks AI4d | None found in the exercised bounded workflows. | Required deterministic workflow and hash regressions passed. This is not proof for every Project shape. | None |
| B — authoring efficiency | No dedicated Before/After comparison command; Graph Parameter changes lack Semantic Edit actions; internal Q4.28 Loudness/True Peak are explicitly unsupported; no Stem Preview mapping. | Compare matching Analysis Reports with a small script/table; use a managed JSON edit then `validate` for Graph parameters; use PCM WAV measurements; use Full/Exact Stem outputs. | Consider only when production examples demonstrate repeated friction; internal meter range needs a separate validated contract. |
| C — render/cache | Repeated Full/Exact operations repeat render work; persistent analysis/render cache and streaming are absent. | Prefer multi-output Node Taps and analyze rendered WAVs; keep analysis interval coarse and request only needed Stems. | AI5 |
| D — delivery/integration | Artifact bundles and AI adapter are absent; reports remain separate files linked by hashes. | Use Render/Analysis Manifests and preserve the Project, assets and reports together. | AI6 |
| E — format/DSP/editing | Occurrence editing, Repeat splitting, general Graph editing, complete M5.1 model, and general Stem reconstruction remain unsupported. | Do not widen Definition edits or interpret Node Taps as contributions. | Future scoped design; not an AI4d blocker. |

No controlled benchmark, RSS measurement, or subjective listening trial was
performed. Debug CLI observations are not used to claim performance gains.
Production code, dependencies, WAV encoding, and Render/Analysis contracts
were unchanged by AI4d.

## Verification

| Check | Result |
|---|---|
| `nix develop -c cargo fmt --all -- --check` | passed after applying rustfmt to the new test |
| `nix develop -c cargo test --workspace --locked` | passed, including the new analysis-guided edit integration test |
| `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings` | passed |
| `wasm32-unknown-unknown` portable crate check | passed |
| WASM Release build | passed |
| `wasm32-wasip1` portable crate check | passed |
| WASI Release smoke build and Wasmtime 51.0.0 execution | passed |
| `nix build .#functone --no-link` | passed |
| `nix flake check` | passed; Nix reported 0 runnable flake checks (other systems were incompatible and omitted) |
| Four baseline WAV and five Frequency of Blue Stem hashes | all matched |
| `git diff --check` | passed |

The Nix shell required permission to write its fetcher lock in the home cache;
the checks were run through the repository's pinned development environment.
No dependency or Nix configuration changed. The WASI smoke exercises the
portable test harness; it is not a test of native CLI filesystem behavior.
