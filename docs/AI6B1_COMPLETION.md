# AI6b.1 — Authoring Guidance

Status: **Complete**. This milestone updates author-facing discovery,
composition guidance, a runnable GM Instrument Envelope Example and current
Early CLI progress text. It changes no Production code, Runtime behavior,
Project Format, CLI command, Resource limit, preset, dependency, CI, or Release
process. AI6b remains in progress; AI6b.2 onward has not started.

## Changes

- README and Quickstart now give Nix Flake and Cargo source-build entry points,
  distinguish song authoring from Engine development, and lead from first CLI
  invocation to validation, render, WAV inspection and analysis.
- Added [`AI_AUTHORING_GUIDE.md`](AI_AUTHORING_GUIDE.md) for Duration/Gate,
  supported GM Instrument Voice Envelope bindings, percussion limitations,
  musical expression, mixing/analysis, tempo/effects, Resource planning, and
  Generator-driven versus Project-driven source-of-truth practices.
- Added [`examples/authoring/gm_electric_piano_envelope.json`](../examples/authoring/gm_electric_piano_envelope.json),
  a self-contained 48 kHz, 120 BPM, two-bar GM Electric Piano Project using
  12-frame Attack and 4,800-frame Release. It is a starting example, not a
  fixed preset recommendation.
- Updated the song-repository AGENTS example and links among Quickstart,
  workflow, Early CLI, Roadmap, and open questions.
- Replaced stale current-status summaries in `EARLY_CLI.md`; historical
  milestone records remain unchanged.

## Verified Example

The repository's existing `target/release/functone` binary was used; its
production sources are unchanged by this documentation/example milestone.
The CLI command paths below were exercised from the Engine Repository root:

```sh
target/release/functone validate examples/authoring/gm_electric_piano_envelope.json --json
target/release/functone render examples/authoring/gm_electric_piano_envelope.json --stats --json -o /tmp/functone-ai6b1/gm-envelope-a.wav
target/release/functone info /tmp/functone-ai6b1/gm-envelope-a.wav --stats --json
target/release/functone analyze /tmp/functone-ai6b1/gm-envelope-a.wav --json
```

Validation passed with Standard Profile: 13 expanded Notes, maximum Gate
polyphony 4, 194,401 output frames, 796,813 cumulative Voice Graph
node-frames, and 194,401 intermediate channel-frames. Resource reports are
preflight work estimates, not RSS. Full render succeeded as 48 kHz mono
PCM24, 194,401 frames (4.05002 s), Peak −16.9327 dBFS, RMS −26.4036 dBFS,
no full-scale samples. WAV SHA-256:
`cec34a833a427a86a0580750a41f31d11e8155c6ca1acbd54bd7afe87fbafe07`.
Analysis succeeded in decoded-PCM WAV domain. A same-file second render
produced the same SHA-256.

The example also measured integrated loudness of −27.1855 LUFS and True Peak
of −16.9213 dBTP under the existing PCM WAV analysis path. These are observed
values for this short arrangement, not targets or quality judgments.

A verification-only copy with the paired Envelope arguments and their Voice
Parameters removed also validated and rendered. It produced 192,000 frames;
the enveloped version was longer by the authored 4,800-frame Release and its
zero endpoint. At the 13 authored Gate endpoints, this mono PCM24 comparison
measured median/max adjacent-sample steps of 0.002322/0.002867 with Envelope
and 0.009536/0.039797 without. These values describe this one example and are
not an audible-click threshold or a perceptual result. The Envelope variant
also had a slightly higher full-file RMS because the comparison includes its
Release tail; it should not be read as a level-matched A/B.

The separate empty-song-directory workflow was exercised with the existing
Release executable: `init --template piano`, `capabilities --json`, `examples
list --json`, `validate`, Full Render, `info --stats --json`, and `analyze` all
succeeded. It rendered a 48 kHz mono PCM24, 96,000-frame (2 s) WAV with
SHA-256 `9c0e07d4af43fb8b2bf9acae36351351ba7cbf9f747897782b8414f96d4fc82d`.
This verifies CLI behavior in an external working directory, not download or
installation from a remote GitHub flake or Cargo registry. Separately,
`nix run /home/ohashi/work/functone -- --version` was run from that external
directory and reported `functone 0.1.0`; this checks the local flake launch
path, not a remote fetch.

## Current contracts emphasized

- GM Instrument Renderer Voice Envelopes use paired positive
  `envelope_attack_frames` / `envelope_release_frames` decimal-string literal
  arguments and matching Voice Graph `frame_count` Parameters. Attack may not
  exceed any Gate in that Renderer. A source `frames` argument following
  `gate_frames` is extended for the Envelope Release and endpoint.
- The Voice Envelope is Renderer-wide, not per Note. It changes output extent
  and Resource work. Different settings may require separate Renderers and
  therefore more planned work.
- GM Percussion paired Envelope use currently fails Voice frame-extent
  validation. The guide provides a valid no-Envelope form and a measured
  authoring workaround (choose a suitable Gate and validate); behavior remains
  an AI6b.2 item.
- `standard` and `large` budgets remain finite and unchanged. Resource units
  are not memory estimates. Preview, Exact Range, Full Render, and WAV Range
  Analysis retain their existing, distinct costs and semantics.
- The AI6a Finding Registry records which guidance/discovery items this
  milestone addresses and which implementation, Resource, or subjective
  questions remain open. No finding is marked fixed merely because guidance
  was added.

## Validation

Performed directly with the existing Release CLI:

- GM Envelope Example: Validate, Full Render, Info, Analysis, repeated WAV
  hash, and a verification-only no-Envelope comparison.
- Empty external song directory: init, capability/example discovery,
  Validate, Full Render, Info and Analysis.
- Local Nix flake launcher from an external song directory: `nix run
  /home/ohashi/work/functone -- --version`.
- Current CLI help/version and commands were checked against the existing
  binary; repository examples and JSON shape were checked against the current
  reader implementation.

The repository-wide Rust, target, WASI, Nix, and canonical regression checks
are recorded in the final AI6b.1 task report. This milestone did not modify
their source or build inputs. The canonical baseline binary SHA-256 matched
the current Release executable (`0b8e5cb8…b0d35dd`), and the canonical input
Project hashes for Jazz and Frequency of Blue still match. The remaining
canonical output checks are reused from `benchmarks/ai5f/canonical_hashes.json`
and the AI6a completion verification because no Production or embedded
Project inputs changed. The `nix run github:ohac/functone` remote fetch and
`cargo install --git` installation were documented from checked package
metadata but were not executed in this environment.

## Remaining work

- AI6b.2: investigate GM Percussion Envelope extent, note-end behavior and
  Note-level Release semantics. No renderer behavior is changed here.
- AI6b.3: resource/memory measurements, including Resource plan versus Peak
  RSS and Buffer lifetime. AI6b.4 scope remains conditional on that evidence.
- AI6b.5: representative matched GM measurements; this guide does not prescribe
  universal Program gain corrections.
- AI6b.6 and later milestones remain not started. AI6a is complete, AI6b is
  in progress, and AI6 remains in progress. AI5d Persistent Render Cache is
  Deferred.

`H.3g.8b.2 Step 3` remains Not started, `F-H3G8A-01` remains Open, and H.3g,
H.3, and M5.1 remain Incomplete / Deferred. Allocation Verification was not
restarted.
