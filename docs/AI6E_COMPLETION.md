# AI6e — Independent Acceptance Trial

Status: **Complete** for the bounded two-trial acceptance sample. AI6f is not
started and AI6 remains in progress. This is not a statistical usability study
or an assessment of musical quality.

## Starting repository state

- Requested baseline, `HEAD`, and `origin/main` were
  `17033803630113833e3af859700f446479aa15fb` on `main`.
- Tracked worktree was clean; there was no tracked difference from baseline.
- Existing SSH remote: `git@github.com:ohac/functone.git` for fetch and push.
- Four existing submission ZIPs and `benchmarks/ai5c/__pycache__/` were
  preserved and not staged.

## Trial design and independence

Two fresh authoring sessions were run against the public repository and the
published Functone v0.1.0 CLI. E01 was a new-song task based on one of the AI6a
requests. E02 was a generator-free handoff: the author received a Project JSON,
ordinary README and a revision request, but no generator or operator answer
key. Neither session inherited the development conversation, prior trial
history, or operator evaluation materials. Based on session setup and
participant declarations, both are classified I2. The reported model identity
was the same GPT-6 family for both; exact provider-side model build is
unverified. They are not I3 trials.

Both trials ran on the same NixOS x86_64 host. Environment setup required
operator permission for public source/network access and Nix operations; no
Functone-specific authoring hints were supplied. These interventions are
recorded as environment/permission assistance, not technical coaching. Two
trials on one host and one reported model family are insufficient for model,
platform, or population comparisons.

## Results

| Check | E01: new song | E02: Project handoff |
|---|---|---|
| Public repository access and CLI discovery | Pass | Pass |
| Project creation or revision | Pass | Partial: the requested chord part did not exist in the supplied Project |
| Validation and render | Pass using `large` after `standard` correctly rejected the plan | Pass using `standard` |
| Delivery | Pass: Project, WAV, README; no external audio asset | Pass: preserved original plus separate revised Project and render |
| Independent operator reproduction | Pass: published v0.1.0 Release rerender matched submitted WAV bytes | Pass: Release CLI reproduced the revised JSON and WAV; repeat render matched |
| Human listening | Not performed | Not performed |

For E01, the submitted Project validated with `large` and rendered to a 48 kHz
stereo PCM24 WAV of 60.6 seconds. The separately evaluated published Release
binary reproduced the submitted WAV byte-for-byte. The participant's build
binary hash was not captured, so this establishes submitted-Project
reproducibility with the published Release, not executable identity between
the participant's build and the Release. `standard` failed fast on the
renderer-output-frame budget; its remaining resource fields were therefore
not a complete plan.

For E02, the supplied original Project was preserved unchanged. The revision
made a narrow amplitude edit and reproduced from a separate directory without
a generator. The participant noted that the request referred to a chord part
which was absent from the supplied Project; this is a task/input preparation
mismatch, not a Functone diagnostic or an authoring failure. The requested
musical change was consequently only partially applicable. The participant
rendered with a source-built v0.1.0 CLI; the operator independently validated
and rendered both versions using the published Release. The Release output
matched the submitted revision WAV, and a repeat render from the same revised
JSON matched again. The exact binaries differed, while the rendered PCM
matched; executable identity and render reproducibility are separate claims.

The tested Release identity and distribution evidence are recorded in
[`AI6C3_COMPLETION.md`](AI6C3_COMPLETION.md). Trial-specific prompts,
submissions, hashes, command logs, questionnaire responses and verification
artifacts are held in the private AI6e operator directory outside this
repository. No private submission or audio was added here.

## Findings and remaining limitations

- The public v0.1.0 CLI and its discovery/documentation path supported both
  tasks through validation, rendering and delivery. E01 required the `large`
  Resource Profile; this is a finite-profile choice, not evidence that limits
  should be raised.
- The generator-free Project handoff worked without a new helper or manifest.
  Preserving the baseline, separating revisions, and recording hashes were
  useful, but still required manual coordination.
- The E02 input did not contain a requested musical part. Future operators
  should check that task language and supplied Project inventory agree before
  dispatch. This does not establish a general need for a Project-inventory
  feature.
- Both participants reported setup friction around acquiring/running the CLI
  in a constrained NixOS environment. Permission waits and build/cache time
  were not consistently captured, so end-to-end duration metrics are
  incomplete. These observations are environment-specific and complement,
  rather than replace, the AI6c installation verification.
- Neither work received human audition in this acceptance run. Musical
  suitability, sound quality and listening-based task completion remain
  unassessed; numeric analysis is not a substitute for listening.
- The sample contains two I2 sessions on one host and a shared reported model
  family. It cannot establish broad independent-agent acceptance or
  cross-platform behavior.

## Evidence handling and verification

The operator kept task prompts and expected checks separate from candidate
materials until submission. Candidate-created originals and revisions were
preserved; evaluator renders and copies were kept in separate temporary
directories. Trial-specific data remain outside the public Engine Repository.

- Executed: two fresh-session authoring tasks; post-submission Project
  validation and rendering; E01 submitted-WAV comparison; E02 original
  preservation, requested-field diff review, revised-WAV comparison and
  repeated render; hashes and PCM format/frame inspection.
- Reused: the published v0.1.0 artifact identity and distribution validation
  from [AI6c.3](AI6C3_COMPLETION.md). The same artifact was used for the
  operator reproductions; no new Release was built or published for AI6e.
- Not repeated: broad Native/WASI/WASM/Nix build matrix and canonical public
  WAV/Stem regression. AI6e did not change Production, Build inputs or public
  fixtures; the existing Release/CI evidence remains the source for those
  checks.
- Not performed: human listening, cross-platform reproduction, I3 trial,
  statistical usability analysis, or AI6f final roadmap review.

## Completion state

- AI6e Independent Acceptance Trial: Complete for the two submitted trials.
- AI6f Final Review & Next Roadmap: Not started.
- AI6: In progress.
- AI5d Persistent Render Cache: Deferred / not implemented.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open; H.3g/H.3/M5.1:
  Incomplete / Deferred.
