# AI6d.1 — Generator-driven Song Handoff Example

Status: **Complete.** This is a developer-run handoff check using the public
Functone 0.1.0 Release binary. It is not an independent-agent acceptance test.

## Starting state

- Requested baseline: `f21f24bb02d0fe6c283a5c54d50fedd8c2c129ef`.
- Starting branch/HEAD/`origin/main`: `main` /
  `f21f24bb02d0fe6c283a5c54d50fedd8c2c129ef`.
- No tracked differences from the requested baseline; tracked worktree clean.
- Existing remote: `git@github.com:ohac/functone.git` for fetch and push.
- Existing four submission ZIPs and `benchmarks/ai5c/__pycache__/` were left
  untouched and uncommitted.
- Public installation baseline: Release `v0.1.0`, tag target
  `5726865007ab7161a1466a425f7dab14916602b2`.

## Package

[`examples/generator_handoff/`](../examples/generator_handoff/README.md)
contains:

- `generate_project.py`: deterministic standard-library Python generator;
- `project.json`: its generated Project v1 handoff file;
- `README.md`: authoring, ownership, dependency, command and reproduction notes;
- `SHA256SUMS`: integrity hashes for the generator and Project.

The example is a four-bar 100 BPM piece with 48 kHz output, GM Electric Piano,
GM Fingered Bass and GM percussion, using explicit paired Voice envelopes.
The Project has no Assets, random inputs, Python dependencies or Engine
Repository references. Its complete edit policy is documented: the generator
is canonical and rerunning it overwrites the generated `project.json`.
Rendered WAVs and temporary validation output are not checked in.

The existing GM Percussion Envelope Example supplied a reusable shape
reference, but not a composition package, generator, or handoff provenance
instructions. The existing Song Repository AGENTS example was mostly
sufficient; its stale blanket Percussion rejection statement was corrected,
and a short generator source-of-truth instruction was added.

## Public Release and test environment

- CLI: `functone 0.1.0`, invoked directly from the published Linux x86_64
  musl archive on NixOS `27.05.20261209.a349d4b`, x86_64.
- Binary SHA-256: `42e00d2882cb4af708eb67be1a71a9c878f7769d9dfdefd2021b2c2be40b6bc0`.
- Archive SHA-256:
  `37c469be386eef14b1917bebaca059f37b10d8b070b1bd161c7a10d0b358cbf3`.
- Python: `3.13.18`; standard library only.
- Resource Profile: explicitly `standard`; no `--limit` overrides.
- Render: Full `main/audio`, default stereo PCM24 WAV.

The same extracted Release binary was used for both handoff paths. This task
did not rebuild it or alter Production code, DSP, numerical contracts,
Resource limits, Render Key/Cache, Cargo dependencies or CI. AI6c Release CI
Run 235 remains the source for native/WASI/WASM and broad canonical audio
checks; those checks were not rerun here.

## Reproduction paths

The complete package was copied into two separate empty directories under
`/tmp`, outside the Engine Repository. Neither test used a source checkout or
Engine Repository file at execution time.

1. **Direct JSON:** verify `SHA256SUMS`, inspect CLI version/profile, validate
   the copied `project.json`, render `lantern-walk.wav`, then inspect its
   metadata and hash.
2. **Generator:** verify the copied package, run `python3 generate_project.py`
   in that separate directory, verify `SHA256SUMS` again, then validate,
   render and inspect the result with the same commands and binary.

The CLI commands were:

```sh
functone --version
functone limits --profile standard --json
functone validate project.json --profile standard --json
functone render project.json --profile standard --stats --json -o lantern-walk.wav
functone info lantern-walk.wav --stats --json
sha256sum project.json lantern-walk.wav
```

The receiving-side generator command was `python3 generate_project.py`; it
uses its own script location as the default output directory. Both copied
Project files compared byte-for-byte and their hashes matched. The resulting
WAV files also compared byte-for-byte and their hashes matched.

## Results

| Item | Observed result |
| --- | --- |
| Functone CLI | `0.1.0` |
| Python | `3.13.18` |
| Project SHA-256, both paths | `08fb93abd749300cc508e10fecab3b9ced78b27aacc7b050f0e2fb912eea1c22` |
| WAV SHA-256, both paths | `e3a1659e5e9a42d7a979e02a323d6ae41fcecd99ee0d6dd12992bf310eaa7d50` |
| WAV | 48,000 Hz, stereo, PCM24, 462,721 frames, 9.64002083 s |
| WAV size | 2,776,370 bytes |
| Sample Peak / RMS | −13.78487479 dBFS / −27.99763948 dBFS |
| Validation | valid; complete Preflight under `standard` |
| `expanded_notes` / max polyphony | 52 / 3 |
| Estimated output frames | 462,721 / 8,000,000 |
| Renderer output frames sum | 1,384,321 / 16,000,000 |
| Cumulative Voice Graph node frames | 1,316,212 / 16,000,000 |
| Estimated intermediate channel frames | 2,309,763 / 16,000,000 |
| External Assets / Python packages | none / none |

The Resource values are CLI Preflight accounting; they are not measured
memory use. The WAV is a test result, not a committed artifact. No listening
evaluation is claimed.

## Manual handoff data and automation candidates

This package repeats several provenance values in its README and this record:
CLI version, target/binary identity, Project and WAV hashes, Python version,
selected Profile, output format and Resource summary. The explicit repetition
makes an emailed or copied Song Directory independently auditable, but also
creates manual update risk. A future optional handoff manifest could collect
these values from CLI reports and file hashes. A small authoring helper could
make repeatable generator/project transformations easier. Neither a Manifest
schema nor a Python Helper/API is implemented or selected by this milestone;
they remain AI6d evaluation candidates.

## Checks and boundaries

- Executed: Python syntax/runtime, deterministic regeneration, JSON parse,
  Release CLI `limits`, `validate`, `render`, `info`, file integrity, and
  direct-vs-generator Project/WAV byte comparisons.
- Existing result reused: CI Run 235 for the Release binary, portable builds,
  and four Canonical WAV plus five Stem hashes. Production/build inputs are
  unchanged; no new CI run is claimed.
- Not performed: independent AI acceptance, listening evaluation, other OS or
  Python-version tests, helper/Manifest implementation, AI6e work.

## Completion state

- AI6a, AI6b, AI6c: Complete.
- AI6d.1: Complete; AI6d: In progress.
- AI6d.2+ and AI6e–AI6f: Not started.
- AI6 overall: In progress.
- AI5d Persistent Render Cache: Deferred.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open; H.3g/H.3/M5.1:
  Incomplete / Deferred.
