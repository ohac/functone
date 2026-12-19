# AI6f — Final Review and Next Roadmap

Status: **Complete. AI6 is complete for the selected Early CLI scope.** This
closes the AI6 authoring integration, distribution, handoff and bounded
acceptance work; it does not claim that every product limitation is resolved.

## Starting state

- Requested baseline, `HEAD`, and `origin/main`:
  `6faff5081b33fd0cf1421a43dc235646e0a603c3` on `main`.
- Tracked worktree was clean, with no tracked difference from the baseline.
- Existing SSH remote: `git@github.com:ohac/functone.git` for fetch and push.
- Four existing submission ZIPs and `benchmarks/ai5c/__pycache__/` were
  preserved and excluded from all commits.
- Reviewed AI6a–AI6e records, `ROADMAP.md`, and the private AI6 trial records.

## AI6 results

### Authoring guidance and selected workflow improvements

AI6b added practical authoring and Resource guidance, a valid GM Instrument
Envelope Example, and an explicit Gate-following GM Percussion Envelope path.
Its integration work checked real-song variants, Resource boundaries,
re-rendering and range behavior. AI6b also adopted three separately measured
Runtime changes: last-consumer DAG output release, borrowed inputs for Graph
Mix, and the finite explicitly selected Native-only `native_authoring`
Profile. Existing `standard`/`large` limits, independent Resource caps,
numerical contracts and Render Key/Cache contracts were preserved. AI6b.5
published a small condition-specific GM Source reference, not a universal
normalization rule. AI6b.6 verified a development-team iteration from a clean
Song Directory through matched Node Tap analysis, a part-Gain edit and
repeat-render verification. See the linked AI6b completion records and
[`AI_AUTHORING_GUIDE.md`](AI_AUTHORING_GUIDE.md).

### Distribution and handoff

AI6c verified Nix Flake and Cargo Git installation, then added canonical WAV
and five-Stem integrity checks to CI and tested the same x86_64 Linux musl
artifact on Ubuntu 22.04 and NixOS 27.05. Functone v0.1.0 was published with
checksum verification. This is evidence for the tested hosts and artifact,
not a guarantee for every Linux distribution or CPU. The source/Release
identity and CI details are in [`AI6C3_COMPLETION.md`](AI6C3_COMPLETION.md).

AI6d supplied and verified a deterministic generator handoff and a separate
Project-only revision route. Ordinary Project JSON, README and SHA256SUMS
were adequate for the tested small packages. A supported Python Helper/SDK
and a generic handoff Manifest remain deferred; existing Render, Stem and
Analysis reports keep their narrower contracts. No Skill, Adapter, MCP or
new API was implemented.

### Independent acceptance evidence

AI6e completed two separate fresh-session trials. Independence is classified
I2 based on session configuration and participant declarations; it is not
an I3 model-independent result. Both trials ran on NixOS x86_64 and reported
the same GPT-6 model family; the exact provider-side model build is unknown.
Operator permission for public source/network and Nix operations was needed,
but no Functone-specific technical hints were given.

- **E01, new song:** the participant used a source-built CLI; its binary hash
  was not captured. The submitted Project validated and rendered using the
  published v0.1.0 Release in an isolated directory. The resulting PCM WAV
  matched the submitted WAV byte-for-byte. Standard Profile was rejected at
  its renderer-output-frame cap; the Project succeeded with `large`.
- **E02, generator-free revision:** the original Project remained unchanged;
  the edited Project contained only the requested target-note amplitude
  changes. The request named a chord part that did not exist in the supplied
  Project, so task fit was partial. The participant used a source-built
  v0.1.0 CLI, while the operator used the published Release. The revised JSON
  and WAV were reproduced, and a second render from that JSON matched again.
  The source-built and Release binary hashes differed; render identity is a
  separate observation from executable identity.

Neither E01 nor E02 received human listening evaluation. Therefore AI6 does
not establish musical acceptance or sound-quality improvement. The sample is
too small and too concentrated in one environment/model family for statistical
or cross-platform generalization. Detailed prompts, submissions, command
records, hashes and operator findings remain in the private Trial Kit; this
public record contains no answer key or per-trial artifact.

## Residual limitations and deferred work

- A T03-derived ~195-second composition was validated and Full-rendered with
  `native_authoring` on one host. The tested six-root Stem request still hit
  the separate selected-root channel-frame cap. A tested five-minute T03
  shape was not admitted by an unchanged cumulative Voice Graph limit. The
  Profile is not a duration or RAM guarantee; see
  [`AI6B6_COMPLETION.md`](AI6B6_COMPLETION.md).
- GM source measurements and paired envelopes support specific setup choices,
  but they do not provide a universal preset gain correction, remove all
  envelope-free Gate discontinuities, or replace listening.
- Python Helper/SDK and generic handoff Manifest remain deferred pending
  repeated cross-repository work or machine-consumed multi-artifact delivery
  that existing Project JSON, README, checksums and reports cannot handle.
- Freeze and AI5d Persistent Render Cache remain Deferred. Reopen only with
  evidence of repeated cross-process recomputation and a defined identity,
  invalidation and storage requirement.
- M5.1, H.3 and H.3g remain incomplete/deferred. H.3g.8b.2 Step 3 is Not
  started; F-H3G8A-01 remains Open. AI6 did not resume allocation verification.

## Next roadmap proposal

The next candidates are deliberately few and do not create automatic
implementation commitments:

1. **Broader independent acceptance and listening (S–M).** Add fresh-session
   trials on another supported Linux environment and actual human listening.
   Check that each task names parts present in its supplied Project. Existing
   v0.1.0 CLI and guides are sufficient to run this evidence-gathering stage.
2. **Long-form multi-output Stem investigation (M–L).** Measure representative
   multi-root plans, child Peak RSS, time and output sizes, then decide whether
   a bounded resource or workflow change is justified. Current fewer-root or
   shorter-range workarounds do not provide a complete long-form Stem set.

MIDI interchange, graphical visualization and expanded performance
expression remain deferred candidates. Project JSON generation, CLI
Inspection/Timeline reports, Note amplitude/Gate/Pan, Swing, Tempo Map and
Voice Envelopes provide partial existing alternatives. Reopen a specific
feature only after repeated user evidence identifies a gap that these do not
cover. The full prioritization and entry conditions are in the
[Roadmap](ROADMAP.md).

## Private evidence archive

AI6e prompts, candidate submissions, evaluator copies, private operator
criteria, results and findings were archived outside the Engine Repository
under the existing private Trial Kit. Its `SHA256SUMS` was verified after
copying all 26 evidence files; the checksum inventory is tracked only in that
private store. Private locations and exact hash inventory are intentionally
not published as task-specific acceptance material.

## Verification and completion state

- Executed for AI6f: reviewed AI6a–AI6e records and current findings; archived
  the AI6e evidence and verified the private checksum inventory; checked
  status text, internal Markdown links and `git diff --check` for the final
  documentation changes.
- Executed during AI6e and referenced here: separate I2 sessions, isolated
  post-submission Release validation and render, E01 WAV byte comparison,
  E02 original preservation, revision diff, independent Release reproduction
  and repeat-render hash comparison.
- Reused: AI6c.3 Release artifact and AI6c.2 CI canonical WAV/five-Stem and
  Native/WASI/WASM evidence. AI6f changes documentation only; Production,
  Build inputs and public fixtures are unchanged. No new CI or broad audio
  regression run is claimed.
- Not performed: cross-platform AI6e acceptance, human listening, new
  Release/build, statistical usability analysis, AI5d cache implementation,
  M5.1/H.3 work, or any proposed next-roadmap implementation.

Completion states:

- AI6a, AI6b, AI6c, AI6d, AI6e, AI6f: Complete for their bounded scopes.
- AI6: Complete for the selected Early CLI authoring integration and delivery
  scope.
- AI5d Persistent Render Cache: Deferred / not implemented.
- M5.1: Incomplete / Deferred; H.3/H.3g: Incomplete / Deferred.
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open.
