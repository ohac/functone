# AI7a — Existing-song Revision and Listening Evaluation

Status: **Complete.** The independent revision and its reproduction with the
public v0.1.0 Release satisfy AI7a. One listener's blind impression is retained
as supplementary qualitative evidence; additional listening is optional.

## Scope and environment

This stage uses an existing public Project, asks for a narrow balance change
to one existing part in an overlapping section, preserves the supplied
original, and compares the same interval before and after. The participant
task and evaluator criteria are held separately from this public status
record.

- Baseline: `52b0efd3af0ab93fab5f8435850777d21d2b3ee9`.
- Project source: public `examples/generator_handoff/` Example.
- Runtime: public Functone `0.1.0`, `x86_64-unknown-linux-musl`, source
  commit `5726865007ab7161a1466a425f7dab14916602b2`.
- Release executable SHA-256:
  `42e00d2882cb4af708eb67be1a71a9c878f7769d9dfdefd2021b2c2be40b6bc0`.
- Host: NixOS 27.05 x86_64; AMD Ryzen 9 5900X; Linux 6.18.67.
- Ubuntu 22.04 was unavailable and is deferred; cross-Linux verification is
  not required for this AI7a stage.

## Rehearsal and independent revision

Release `project inspect` identified the Project's authored part Renderers;
`project timeline` confirmed that the selected latter interval contains the
target part alongside other overlapping parts. The rehearsal used a separate
copy and confirmed that a narrow change can preserve the earlier section and
non-target Renderer outputs.

A fresh authoring session was then opened without inherited development or
trial turns. It received the public repository URL, the Project and ordinary
README, the task, and the identified public Release CLI. It submitted the
untouched original, a separate revised Project, an edit request, a render and
reproduction README. The operator checked the submitted diff, validated both
Projects, and reproduced the submitted WAV in a separate directory with the
same Release binary. A second render from the same revised JSON matched the
first. This is an independent authoring session, not an independent model or
platform trial.

The participant's Project preserved the requested non-target parts and form.
The original half remained sample-identical in the operator render; taps for
unmodified parts were byte-identical. The participant's revised WAV matched
the operator's Release render. Numeric changes and file hashes are retained
in private evidence rather than published as an answer key.

## Blind listening result

The operator prepared blind-labeled original/revision excerpts from the same
half-open interval at the same Sample Rate, PCM format and playback gain. No
independent loudness normalization was applied. Optional target-part Node Tap
excerpts are supplied separately and identified as Node Taps, not Solo Renders
or Mix Contributions.

One listener reported that B made the bass feel slightly louder, that the
difference was barely noticeable, and that neither mix balance raised a
concern. The private reveal maps A to the original and B to the participant's
revision. Thus the perceived direction matched the requested increase; the
audibility was very subtle. No numeric rating was supplied or inferred.
Playback device, listening setup, and other listener metadata were not
reported. The listening record and blind mapping remain in the private Trial
Kit.

AI7a completion is based on the independent revision and Release
reproducibility; the single-listener note is supplementary. Numeric analysis
is not a substitute for listening. Session isolation is classified I2 only to
the extent supported by setup and participant declaration; the exact
provider-side model build is unavailable. The evidence is one listener on one
NixOS host and supports no statistical, cross-platform, or broad musical
quality generalization.

## Verification boundaries

- Executed: `project inspect`, `project timeline`, original/revised
  `validate`, Full renders, exact same-interval renders, target and
  non-target Node renders, semantic-edit recreation, output metadata and
  hash comparisons, repeated revised render, and first-half sample comparison.
- Executed: the participant used the same identified public v0.1.0 Release
  binary on NixOS; the operator independently repeated the Project validation
  and render in a separate directory.
- Reused: v0.1.0 distribution and canonical WAV/Stem CI evidence from
  [`AI6C2_COMPLETION.md`](AI6C2_COMPLETION.md) and
  [`AI6C3_COMPLETION.md`](AI6C3_COMPLETION.md). No Production, Build input or
  public fixture changed; no broad regression matrix was rerun.
- Executed: one human blind listening comparison; the qualitative result and
  post-review A/B reveal are recorded privately.
- Not performed: Ubuntu verification, cross-platform reproduction, or a
  multi-listener evaluation. These are outside the adjusted AI7a completion
  condition; the result remains limited to one listener.

## Completion condition

AI7a is complete based on independent revision and Release reproducibility.
Keep technical reproduction, participant report, and listener judgment
distinct. Do not claim
general musical acceptance from the single supplementary review or from
amplitude, RMS, LUFS, or True Peak alone. Further listening is optional.
