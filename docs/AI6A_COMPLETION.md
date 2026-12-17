# AI6a — Independent Authoring Trial Baseline Review

Status: **Complete** as a bounded baseline-evaluation phase. AI6 remains in
progress. This completion does not require all findings to be fixed and does
not imply acceptance of musical quality.

## Scope and evidence

The initial trial set contains three original works (T01–T03), two revisions
(T01 and T02), and five submitted Project versions. All three authors used
Python project generators. The initial requests, qualitative feedback,
project artifacts, technical reproduction results and limitations were
reviewed. Detailed submissions, per-trial evidence, technical measurements,
listening notes and the Finding Registry remain in the private Trial Kit
outside this Engine Repository.

All three trials ran on NixOS. Based on operator reports, T01 and T02 are I2
separate-session trials and T03 is reported as I3, using a different model.
The T03 submission does not include a session trace, so its isolation evidence
is less complete. These are descriptive observations from three trials, not a
statistical comparison or a model ranking. Build cache, available tools, and
session evidence also differ or are incomplete.

## Reproduction and technical review

The T01/T02 generators and T03 generator were run from isolated copies. Each
regenerated Project JSON matched its submitted JSON byte-for-byte. The five
submitted Projects validated and rendered with the baseline Release CLI; each
re-rendered PCM24 WAV matched its submission byte-for-byte. The exact Binary
was `functone 0.1.0`, SHA-256
`0b8e5cb8d67ef96aa5582b0fd1d8ade1874fcbb4be91dae8dbf742dabb0d35dd`, from
source baseline `d67067740a08b7d7ce68df000013b9babc8de884`. The Projects use
Functone's built-in sound generation and have no external PCM asset dependency.
This demonstrates reproducibility under that Binary and environment only; no
cross-build or cross-platform bit-identity claim is made.

T01's first/revised WAVs diverge at frame 1,530,000 (31.875 s); the first 31.875
seconds therefore remain sample-identical. T02's first difference is frame
1,440,001 (30.00002 s), consistent with the first 30 seconds being retained.
T03 had no revision. T01/T02 project changes are multi-part edits, so later
whole-mix differences are not all attributable to one parameter.

Controlled Envelope comparisons support the existing paired Voice Attack /
Release as an effective way to reduce sustained GM Electric Piano Gate-edge
steps in the tested T01/T02 conditions. T03's measured EP source-tap steps
were much smaller. A paired GM Percussion Envelope test is rejected by the
existing frame-extent validation path. No DSP or Production behavior was
changed. The exploratory 0.05 adjacent-sample threshold is not a general
click criterion.

The five Projects require `large` for different Standard-profile Resource
rejections. T02 adds four renderer instances for ending releases without
adding Notes; its planned intermediate channel frames rise 46,080,000 to
71,588,568. T03 plans 113,546,560 intermediate channel frames, 88.7% of the
`large` limit, with 388 Notes. Resource plans are not Heap or Peak RSS
measurements. The measured limitation supports investigating Resource
planning and memory lifetime before changing profile limits.

## Human feedback and evidence limits

Human listeners provided qualitative comments for the three pieces. Those
comments remain free text; no 1–5 ratings were synthesized. Technical
measurements do not determine whether the T01 offbeat sound or lead is
musically unsuitable, whether the T02 preset balance is desirable, or whether
T03's noise-like percussion is the perceived rain/record texture. T03's final
graph contains no tape effect or independent noise source, but it does contain
deterministic noise-shaped GM percussion and a delayed bell path. Listening to
the retained clips is required for perceptual attribution. The technical
investigators did not perform an audition.

T01/T02 reports and READMEs provide regeneration instructions and artifacts;
T02 also supplies Analysis JSON. T03 supplies a Project, generator, README,
and five-tap Stem Request. Detailed author CLI traces are incomplete, notably
for T03. CLI discovery, AI3 Inspection/Semantic Edit, Preview, Exact Range,
and Range Analysis usage by the authoring agents is therefore generally
unobserved; feature presence in a Project or README example is not proof the
agent invoked it. All three used a Generator-driven workflow; the next
acceptance phase should also test handoff of an existing JSON Project without
providing its generator.

## Finding disposition

The integrated private registry contains the candidate findings from the
trial instructions, consolidated with the T01/T02/T03 technical evidence. It
separates reproducible implementation constraints, Resource limits, discovery
and evidence gaps, and subjective or future-feature requests. Key directions:

- AI6b.1: completed practical authoring and Resource guidance, validated
  first-use commands, and added a GM Instrument Envelope Example. This does
  not resolve GM Percussion Envelope behavior, profile limits, or subjective
  preset findings; see the current [AI Authoring Guide](AI_AUTHORING_GUIDE.md).
- AI6b.2: evaluate GM Percussion Voice extent, optional note-end behavior and
  Note-level Release semantics before any Project/CLI change.
- AI6b.3: measure real-project Effect-chain planning versus Peak RSS and
  Buffer lifetime; AI6b.4 Resource changes depend on this evidence.
- AI6b.5: measure representative GM presets under matched conditions before
  considering reference level/timbre guidance.
- AI6d: assess Generator source-of-truth, Python-helper demand, song-repository
  guidance and artifact-delivery needs; no SDK, MCP, Skill, Manifest shape or
  adapter is mandated.
- AI6e: perform a fresh independent acceptance trial, including an
  existing-Project edit without its generator if useful.

The finding list is not a list of confirmed product bugs. No finding required
a Production fix for AI6a completion. AI6b prioritizes selected work from this
evidence rather than treating every candidate as an implementation commitment.

## Completion state

- AI6a.1 Trial Preparation: Complete
- AI6a.2 Independent Authoring Trials: Complete for the initial sample
- AI6a.3a T01/T02 Technical Investigation: Complete
- AI6a.3b T03 Technical Investigation: Complete
- AI6a.3c Integrated Review and Findings: Complete
- AI6a.3: Complete
- AI6a: Complete
- AI6b–AI6f: Not started
- AI6: In progress
- AI5d Persistent Render Cache: Deferred / not implemented
- H.3g.8b.2 Step 3: Not started; F-H3G8A-01: Open
- H.3g, H.3, M5.1: Incomplete / Deferred

No Production code, Project format, CLI, DSP, Preset, Resource ceiling,
dependency, CI, Release artifact, or canonical WAV was changed. Existing
AI6a.3a/3b reports and AI5f canonical verification were reused; this
documentation-only change does not alter their build inputs. See
[`ROADMAP.md`](ROADMAP.md) and [`OPEN_QUESTIONS.md`](OPEN_QUESTIONS.md) for
the next-stage scope and remaining technical questions.
