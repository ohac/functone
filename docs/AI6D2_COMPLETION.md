# AI6d.2 — Generator Helper and Handoff Manifest Decision

Status: **Complete.** This was a developer-run handoff experiment using the
public Functone 0.1.0 Release. It was not an independent-agent trial.

## Starting state

- Requested baseline, `HEAD`, and `origin/main`: `efc238cd054180c14ffed0e50c23f677709364c6` on `main`.
- Tracked worktree clean; no tracked changes since the baseline.
- Existing SSH remote: `git@github.com:ohac/functone.git` for fetch and push.
- Four existing submission ZIPs and `benchmarks/ai5c/__pycache__/` were
  preserved and not staged.
- AI6d.1 package: [`examples/generator_handoff/`](../examples/generator_handoff/README.md).
- Public execution baseline: Release `v0.1.0`, source tag target
  `5726865007ab7161a1466a425f7dab14916602b2`.

## Revision handoff experiment

The AI6d.1 package was copied to isolated source and recipient directories
under `/tmp/functone-ai6d2/`; no Engine checkout path was used by the CLI.
The original generator was preserved. A test-only revision changed its tempo
from 100 to 104 BPM and regenerated the Project. Original and revised handoff
directories each contained a version-specific README, generator, Project,
rendered WAV, and SHA256SUMS. The README named the revision, CLI version and
binary SHA-256, Profile, exact render command, and hashes. SHA256SUMS covered
the README and all three payload files.

Both directories were copied to distinct receiving directories. The direct
Project route verified checksums, ran `functone --version`, `validate`, and
`render`. The revised route additionally reran `python3 generate_project.py`
and verified its checksum list before rendering. Both recipient renders
matched the WAV shipped in their corresponding test handoff. A tampered
Project copy failed checksum verification as expected.

| Revision | Generator SHA-256 | Project SHA-256 | WAV SHA-256 | WAV frames |
| --- | --- | --- | --- | ---: |
| Original, 100 BPM | `241012b02ba60d23686ea06695af9337d8b9106daa8a56f1891a022449bda185` | `08fb93abd749300cc508e10fecab3b9ced78b27aacc7b050f0e2fb912eea1c22` | `e3a1659e5e9a42d7a979e02a323d6ae41fcecd99ee0d6dd12992bf310eaa7d50` | 462,721 |
| Revision, 104 BPM | `7c9084d18aff60667b328a2de13a023c9d3080f9a670b8d4373c20f2077f6327` | `ce49d3328221a7e7329a7a32191176f1a205d6e3f3e581cf4e1833eedc6a776b` | `ea47a57d470a52774af8acb8aeed873ac105ecc4fec0f6047e746911a813032e` | 445,109 |

Both renders used CLI 0.1.0 (public Linux x86_64 musl binary SHA-256
`42e00d2882cb4af708eb67be1a71a9c878f7769d9dfdefd2021b2c2be40b6bc0`),
`standard`, Full Graph Output, default stereo PCM24, and:

```sh
functone render project.json --profile standard --stats --json -o lantern-walk.wav
```

Python was 3.13.18, standard library only. Both Projects validated. The
rendered files were 48 kHz stereo PCM24. Sample Peak/RMS were −13.7849 /
−27.9976 dBFS for the original and −13.8245 / −27.8946 dBFS for the revision.
These are technical measurements, not listening judgments. Test copies,
WAVs, and generated handoff notes remain outside the Engine Repository.

## Manual work and mismatch detection

The two versioned README files manually repeated the version label, CLI and
binary identity, Profile, command, generator hash, Project hash, WAV hash,
format, and frame count. SHA256SUMS was regenerated for each bundle. Keeping
the original and revision in separately named directories made their pairing
clear; a byte change to the README, generator, Project, or WAV was caught by
`sha256sum -c SHA256SUMS`. The experiment confirmed the cost is repeated
metadata entry and checksum refresh rather than difficulty reproducing the
render. It did not time this clerical work.

Checksums detect accidental mismatch against a trusted checksum file; they do
not authenticate who supplied a bundle. If both payload and checksum list are
replaced together, independent authenticity still requires a trusted channel
or signature. A hash recorded in README also has to be updated manually when
the corresponding artifact changes.

## Decisions

### Python Helper / SDK: defer

The three private AI6a trial generators and this public example share small
Project-format conveniences such as rational string construction, Literal,
Parameter and Note Field bindings, and Sequence Renderer/Voice Graph
boilerplate. Their composition models differ: T01 builds chord/motif
arrangements, T02 uses seeded variation and track helpers, T03 builds longer
sections, tempo changes, and effect graphs. This is evidence of recurring
boilerplate, but not of a stable common authoring abstraction or user demand
for a supported API. The three trial scripts all used standard-library Python
successfully; no measured trial evidence showed that a helper was needed.

Decision: keep generators self-contained and Project-format-independent for
now. Reconsider an optional helper only after independent song repositories
show repeated identical serialization/validation tasks and a concrete
maintenance or authoring-time reduction. Any helper should remain outside the
Engine Core, preserve ordinary JSON as the handoff format, and avoid
prescribing composition abstractions.

### Generic Render/Handoff Manifest: defer a new schema

For this small single-Project handoff, README plus checksums was sufficient to
identify versions, commands, inputs, outputs, and detect accidental mismatch.
The existing `functone render --json` report already records a versioned
selection, Profile, output shape/encoding, output hash, and render mode. The
AI4c Stem Render Manifest is purpose-built for ordered Node Tap outputs and
includes the exact Project and Request hashes, per-WAV hashes/shapes, and
Resource/cache reports. The Analysis Manifest links analysis reports to a
completed Stem Render Manifest. Neither is a generic generator/package
manifest: neither records the generator hash or Python environment, and the
Stem Manifest contract does not describe a single Full Graph Output handoff.

Decision: do not add a generic schema or CLI support now. Use README plus
SHA256SUMS for simple portable song packages and retain the existing
Stem/Analysis Manifests for their current workflows. If automated delivery
across many artifacts becomes a demonstrated need, evaluate a small optional
external record that references the existing render report rather than
duplicating it. Candidate fields are source Project and generator hashes,
generator/runtime dependencies, CLI/build identity, exact command and
Profile, and output paths/hashes/shapes. Such a record must remain optional,
must not change Project or Render Key semantics, and must distinguish
provenance from a signature or cross-platform reproducibility guarantee.

## Verification and scope

- Executed: isolated original/revised generation; direct Project validation
  and rendering; regenerated revised Project validation and rendering;
  separate-directory handoff copies; README/checksum verification; a
  deliberate Project tamper check; output Hash comparisons; WAV `info` and
  format/statistics inspection.
- Existing result reused: AI6d.1's public v0.1.0 direct-JSON and
  generator-to-JSON equality check. The experiment's original Project/WAV
  hashes match AI6d.1.
- Broad canonical WAV/Stem, Native/WASI/WASM/Nix checks were not rerun. This
  task changed only documentation/decision records; the existing v0.1.0
  Release CI evidence remains the applicable build and canonical regression
  source. No new CI run is claimed.
- Not performed: independent acceptance, listening evaluation, helper/SDK,
  generic Manifest schema, CLI or Production changes, Skill, Adapter, MCP,
  and AI6e.

## Completion state

- AI6d.1 and AI6d.2: Complete.
- AI6d: In progress; AI6e and AI6f: Not started.
- AI6 overall: In progress.
- AI5d Persistent Render Cache: Deferred.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open; H.3g/H.3/M5.1:
  Incomplete / Deferred.
