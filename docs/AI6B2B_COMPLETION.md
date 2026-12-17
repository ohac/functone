# AI6b.2b — GM Percussion Envelope Implementation

Status: **Complete**. AI6b.2a and AI6b.2b are complete; AI6b.2c remains not
started. AI6b and AI6 remain in progress. This change does not implement
Note-level Release Override or modify the GM synthesis algorithms.

## Change

The GM Percussion Voice lowering path now follows the existing GM Instrument
extent rule. After normal parameter resolution and validation, source Frames
are expanded to the resolved Voice extent only when all three conditions hold:

1. The Sequence Renderer has a valid explicit Attack/Release pair.
2. The source's resolved `frames` equals that Note's `gate_frames`.
3. The source binding is recognized by `voice_frames_follow_gate` as Gate
   following.

The existing strict equality check then runs unchanged. The GM Percussion
Source is generated for the complete resolved extent, `gate_frames +
release_frames + 1`; the last frame is the Envelope's zero endpoint. Attack
remains within Gate. The renderer applies the Envelope separately to each
Voice after Voice Graph evaluation. No zero padding, automatic Envelope,
Project Format field, CLI option, or general validation relaxation was added.

Envelope-free projects keep their previous Gate-length source and output.
Literal source Frames, including a literal that happens to equal a Gate, are
not promoted. Other mismatches and invalid/one-sided/zero/overflowing Envelope
settings continue to fail through the existing checks. Early CLI Reader still
requires the established renderer `frames` argument to be the `gate_frames`
NoteField; a different NoteField is rejected before source rendering.

## Identity, cache and resources

The existing percussion reuse key already contains the actual source
generation inputs: Percussion Note Number, exact Velocity bits, resolved
source Frames and Sample Rate. The resolved extended Frames flow into both
source generation and the existing key. No Render Key or cache-key field was
added. Raw GM Source reuse remains render-local and bounded; the existing
256-entry, 16 MiB total and 4 MiB per-entry limits remain unchanged. Envelope
application remains per-Note and does not share a post-Envelope Voice buffer.
Validation and Resource preflight still precede generation and cache use;
validation-only does not generate or insert audio.

For the AI6b.2a eight-Note fixture, Resource Usage reported:

| Case | Expanded Notes | Cumulative Voice Graph node-frames | Output frames | Intermediate channel-frames |
|---|---:|---:|---:|---:|
| B1 no Envelope | 8 | 72,000 | 96,000 | 96,000 |
| B2 Attack 12 / Release 280 | 8 | 74,248 | 96,000 | 96,000 |
| B3 Attack 12 / Release 4,800 | 8 | 110,408 | 96,000 | 96,000 |

The total node-frame count is the existing plan estimate, not measured heap
allocation or Peak RSS. The output remains at the 96,000-frame logical
Sequence length because these fixture tails end before that boundary. Other
arrangements can extend the Renderer/Composition output. Resource limits were
not changed.

## Compatibility and source-prefix behavior

The historical pre-change CLI result remains in
[`benchmarks/ai6b2a/cli_case_results.json`](../benchmarks/ai6b2a/cli_case_results.json):
B2 and B3 were rejected there. The updated
[`cli_case_matrix.py`](../benchmarks/ai6b2a/cli_case_matrix.py) supports
`--expected-mode post-b2b`, which asserts their new acceptance and the exact
node-frame totals above. Existing successful A1/A2/A3/B1/C1/C2 output hashes
remain unchanged in the post-change run.

The standalone GM source extent survey was rerun after this implementation.
Its stdout remained byte-identical to the historical
[`prefix_results.csv`](../benchmarks/ai6b2a/gm_source_extent/prefix_results.csv)
(SHA-256 `f44f3bd3e459fe02627d174c382f01609f801cfc48e24cc72308487d9ae26c64`).
For the previously surveyed 376 Percussion extent pairs, 234 prefixes match
and 142 do not; 34 of 47 presets have at least one mismatch. Consequently,
changing the requested source Frames can change samples before Gate for some
presets. This newly accepted explicit-Envelope configuration can therefore
change the Gate-region sound relative to a shorter-source render. This is an
intentional behavior of the requested generation extent, not a claim of
prefix identity. Repeated generation with the same exact source inputs remains
deterministic in the survey. Noise/PRNG, normalization and source equations
were untouched.

## Verification evidence

The post-change Native Release CLI was
`target/release/functone`, SHA-256
`b6e2058c9bd575f3f5f22794ad9d7203eac2d71f9a398a2cb9c79015bf2c8fef`
(`functone 0.1.0`). The CLI matrix ran with `--expected-mode post-b2b`; its
machine-readable post-change report is
[`cli_case_results_b2b.json`](../benchmarks/ai6b2a/cli_case_results_b2b.json).
New percussion renders were repeatable:

| Case | Result | WAV SHA-256 |
|---|---|---|
| B1 no Envelope | valid | `5fe1fa7e31640b0417b8de434823e6731b1a105ecb42a85cc509eda4f0c15b58` |
| B2 Attack 12 / Release 280 | valid | `b2eddef34d25c202401c5137df3426e0c3a2c1f6731d34d194635471930eb0fc` |
| B3 Attack 12 / Release 4,800 | valid | `209062e80b880130892f7fa895dc1aa1677834c2b2bceb63a7abdab2c66d56c2` |

Automated integration coverage renders all 47 GM Percussion note numbers with
the paired Envelope, checks repeated output, confirms Envelope-free output,
and verifies Full/Exact range PCM equality across a Release interval. Preview
is smoke-tested for the same selected range; no new Preview/Full equality
guarantee is claimed. Literal Frames and non-Gate-following bindings remain
rejected by the current Reader/lowering contracts.

The post-change Release render also matched all nine AI5f canonical artifacts:
using the normal Release binary. Each Stem file hash matched both its
Manifest entry and the canonical hash:

| Artifact | SHA-256 |
|---|---|
| Jazz 32-bar WAV | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` |
| Afterglow WAV | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` |
| Frequency of Blue WAV | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |
| Frequency of Blue Preview 8s:12s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` |
| Frequency of Blue piano Stem | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` |
| Frequency of Blue bass Stem | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` |
| Frequency of Blue drums Stem | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` |
| Frequency of Blue balance Stem | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` |
| Frequency of Blue room Stem | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |

The four T01/T02 submitted Project renders and the T03 Project render matched
the hashes in the private AI6a reproducibility index:

| Trial | Version | Project SHA-256 | Re-render WAV SHA-256 |
|---|---|---|---|
| T01 | Original | `15b92c726148e4eac32d0258cf35a7c0924235f3db7990a97b68e41d291a6996` | `ffd3a809f17b71cb8811b1510e0f0dbcf10bb4d6054aaa7373660790be713a06` |
| T01 | Revision | `983eb0bbf61094c1c63acc9786f7d83ad659a8eac48df82a0db982ce69083760` | `f83910c50b6fd13ec4b36f6a644d98012f423e0bb2aae0e3f91e5f72f4a164ed` |
| T02 | Original | `ea19a867251ec9c19850767e42ab6e6eadc63ee4c10db976504958d29031f893` | `36cf83f6500852f4c4fd6ef8ee0771f1f5fb95ec1a234b80422ceaf8c367f083` |
| T02 | Revision | `733698362e78ce1b32e887339ed141288cd86390bae9d7215a14702bd8149e3b` | `f210b3263b9c05a1a81c5f047f8faa6a4763340b59fe011a874740fa82c087bc` |
| T03 | Original | `986be99d41b11e4b5609c8df2ed73c566f56789bf77793298999d5910f2e9d0d` | `bc5fb2f9d4fa48d318e95c30541980821f5105b1590c1c754255c55aea70027f` |

The four archives and T03 project were read or extracted in temporary
locations outside the Engine Repository. No submitted Project, WAV or archive
was modified or added to Git.

The eight-case A/B/C CLI matrix produced the historical hashes for A1/A2/A3,
B1, C1 and C2. B2/B3 now validate and render. The renderer and integration
tests cover the narrow new path; the full workspace and target verification
results are recorded in the task report/commit review. No baseline hash was
updated.

## Follow-up boundaries

- AI6b.2c still owns broader integration, example refresh and user guidance.
- Note-level Release Override remains deferred; the Envelope is still
  Renderer-wide.
- Source Prefix identity across different requested frame lengths remains
  intentionally unspecified.
- No universal click threshold or musical-quality conclusion follows from
  these frame and hash checks.
- AI5d Persistent Render Cache remains Deferred. M5.1 and Allocation
  Verification were not resumed.
