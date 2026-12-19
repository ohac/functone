# AI6d.3 — Handoff Workflow Integration Verification

Status: **Complete.** This is a developer-run workflow check using the
published Functone 0.1.0 Release. It is not an independent acceptance trial.

## Starting state

- Requested baseline, `HEAD`, and `origin/main` were
  `e555e56b799bcd72577be89cee5d407b77038f7d` on `main`.
- No tracked differences from the requested baseline.
- Existing SSH remote: `git@github.com:ohac/functone.git` for fetch and push.
- Four submission ZIPs and `benchmarks/ai5c/__pycache__/` were preserved and
  not staged.
- Reviewed [AI6d.1](AI6D1_COMPLETION.md),
  [AI6d.2](AI6D2_COMPLETION.md), the public Generator handoff package,
  [Quickstart](AI_QUICKSTART.md), [Workflow](AI_WORKFLOW.md),
  [Song Repository AGENTS example](AI_SONG_REPO_AGENTS.example.md), and
  [ROADMAP](ROADMAP.md).

## Two handoff routes

### A. Generator included

The receiver gets the generator, generated Project JSON, README and checksums.
The README states which file is canonical and what regeneration overwrites.
The receiver verifies checksums, inspects the generator and dependencies,
regenerates only when the generator is canonical, then validates and renders
to a new versioned output. CLI version/build, Profile, render arguments,
dependencies, Project hash and WAV hash identify the reproduced output.

This route was exercised in AI6d.1 using two isolated copies and the public
v0.1.0 binary: direct submitted JSON and generator-regenerated JSON both
validated and rendered; Project and WAV bytes matched. AI6d.2 additionally
tested an original and revised generator package in distinct receiving
directories, refreshed per-version README/checksums, and reproduced both WAV
hashes. These overlap the current A acceptance conditions, so they were
reused rather than repeated. See those records for the conditions and hashes.

### B. Project only

The receiver gets a Project JSON copy and no generator. That JSON is the
canonical baseline. The receiver preserves it, makes a separate copy for a
narrow edit, validates the candidate, and renders to a new path. Each version
has its own README and SHA256SUMS identifying the CLI, Profile, command and
Project/WAV hashes. Do not run a generator that was not delivered.

This route was newly run in isolated temporary directories outside the Engine
Repository using the published v0.1.0 x86_64 musl Release binary (SHA-256
`42e00d2882cb4af708eb67be1a71a9c878f7769d9dfdefd2021b2c2be40b6bc0`). The
original and candidate occupied separate initially empty directories and
contained no generator. Both passed `validate` and rendered as Full Graph
Output with Profile `standard`, default stereo PCM24, and:

```sh
functone render project.json --profile standard --stats --json -o lantern-walk.wav
```

The original hash remained unchanged. A single Note amplitude edit was present
in the candidate JSON; the candidate validated, rendered to a different WAV
from the original, and a second render from that same JSON reproduced its WAV
hash. Both packages' README, Project and WAV passed `sha256sum -c SHA256SUMS`.
A deliberately modified Project copy failed checksum verification.
The precise edited Note/value and expected hashes are held in a separate
operator-only record outside this repository so they are not candidate
instructions or a public answer key.

## Candidate materials and operator evidence

Public candidate guidance is limited to the Quickstart, Workflow, Song
Repository AGENTS example, and public generator package. These explain
canonical-source choices and safe versioning without prescribing an AI6e
answer or grading rubric. The exact B edit, expected hashes, and checks are in
an external operator-only record; do not give it to a candidate before
submission. Candidate-produced originals and edits must be stored separately
from operator verification artifacts.

The two modes require different failure checks: A checks that regeneration
recreates the handed-off Project; B checks that the baseline is preserved and
the edited candidate can be reproduced without a generator. In both, a
trusted checksum list catches accidental file mismatch, but checksums alone
do not authenticate the sender.

## Documentation changes and deferred work

The Workflow now describes both handoff modes and their source-of-truth,
revision, validation, output, and hash responsibilities. The Song Repository
AGENTS example was corrected to reflect the existing explicit paired GM
Percussion Voice Envelope support when Frames follow the Note Gate.

AI6d.1 demonstrated a self-contained public generator package; AI6d.2 found
no evidence to adopt a supported Python Helper/SDK or a new generic handoff
Manifest schema. Their deferral remains in force. A generic Manifest is worth
reconsidering only when repeated multi-artifact handoffs need machine
consumption beyond the existing render report and README/checksum practice.
A Helper is worth reconsidering when independent repositories show repeated
identical Project-construction work and a concrete maintenance or authoring
time benefit. Skill, Adapter, and MCP remain unselected; no new CLI or
Production feature was added.

## Verification boundaries

- Executed now: generator-free baseline/candidate copies, Project-only edit,
  `validate`, Full Render, `info`, second candidate render, WAV/Project Hash
  checks, checksums, deliberate tamper detection, relative-link and diff
  checks.
- Reused: AI6d.1 and AI6d.2 Release v0.1.0 generator-inclusive workflows and
  matching Project/WAV hashes. Those were not claimed as new measurements.
- Existing broad canonical audio and Native/WASI/WASM/Nix verification was
  not rerun because this change is documentation-only and does not alter
  Production, Build inputs or fixtures. Existing Release CI evidence remains
  the source; no new CI run is claimed.
- Not performed: independent AI6e acceptance, listening evaluation,
  cross-platform verification, or any Helper/Manifest/Skill/MCP implementation.

## Completion state

- AI6d.1, AI6d.2 and AI6d.3: Complete.
- AI6d: Complete.
- AI6e and AI6f: Not started; AI6 remains In progress.
- AI5d Persistent Render Cache: Deferred.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open; H.3g/H.3/M5.1:
  Incomplete / Deferred.
