# CY7c.7a — Real-World Stateful Plugin Integration Preflight

## Result

**Complete after CY7c.7d follow-up.** At the original preflight, the external
Piano Mono development Bundle and two Cymbalium ABI v2 Bundles passed current
Host validation and Project v2 rendering, while the then-available Piano
Stereo Bundle was blocked by `channel_layout: "stereo"`. The later read-only
CY7c.7d run found an external checkout revision whose Stereo Bundle declares
the required `stereo_lr` layout and completed real Project v2 Stereo
verification. The original observations below remain historical; the
follow-up and updated status are recorded at the end of this document and in
[CY7c.7d](CY7C7D_STEREO_INTEGRATION.md). No external Bundle, source, or audio
was modified or copied into this repository. No subjective listening
assessment was performed.

The exact local checkout paths are intentionally not recorded here. To repeat
the checks, point shell variables at the existing external checkouts and use
the Bundle paths shown below. Render artifacts from this run were written only
under `/tmp/cy7c7a-*`.

## Preflight and inventory

Functone started on `main` at
`0e8fc122806fccdc1b42427bfcdd1b8e7d4581c1`; `origin/main` matched. The
pre-existing untracked ZIPs and build directories were preserved. The
`functone-piano` checkout was at `0508d50b4e4cb0f7742730860ef60225c4fd934a`
with no reported worktree changes. The Cymbalium checkout was at
`d8712407ff1f96345bf650be36dee89e1c2b2f60`; its pre-existing untracked
`flake.lock` was left untouched.

| Available Bundle | Manifest / ABI | Identity and ports | Events / parameters | Resources and hashes |
|---|---|---|---|---|
| Piano Mono development Bundle | v2 / v2, `instrument` | `functone.dev.piano.v2.mono` `0.1.0`; one Mono Q4.28 output | `note_on`, `note_off`, `pedal`, `all_notes_off`, `reset`; `preset=balanced_grand`, `output_gain=0.06` | no external assets; 64 MiB reservation; 4096 frames; module 461,180 bytes; module SHA-256 `f964d3734dd6e41bf0136cb2a6c7d2723be2ca6e9957f588251e8f0de05addad`; manifest SHA-256 `ea730d2f8f3c3ddfdaad52c0ef8ed42cbdd3eced4093f470806a5775ff4cf284` |
| Piano Stereo development Bundle | v2 / v2, `instrument` | `functone.dev.piano.v2` `0.1.0`; declares two-channel output with unsupported layout spelling `stereo` | same event/parameter declarations as Mono | no external assets; 64 MiB; 4096 frames; manifest SHA-256 `bbf734fe3771d60753ec2f3f8c7693db706cc0576099288c73ccc32da67fcd60`; module declaration is the same SHA-256 as Piano Mono |
| Cymbalium Plate 128 Instrument | v2 / v2, `instrument` | `org.cymbalium.stateful` `0.1.0`; one Mono Q4.28 output | Note On/Off, Strike, Choke, All Notes Off, Reset; `preset=cy1_plate_128`, `stochastic_amount=0.0` | no external assets; 64 MiB; 4096 frames; module 2,975,351 bytes; module SHA-256 `2d497bc6e8da091d732ef837c06891615680dedf40003bc962de45d345a564a3`; manifest SHA-256 `64bbaea48eea49add8884cee636426d8e90d9435ab05bf9ae99cd594d9ced548` |
| Cymbalium Plate 128 external Resonator | v2 / v2, `resonator` | `org.cymbalium.plate-external-resonator` `0.1.0`; one Mono Q4.28 input and output | Note On/Off, Strike, Choke, All Notes Off, Reset; no static parameters | no external assets; 64 MiB; 4096 frames; module 750,244 bytes; module SHA-256 `1022fbaaa38966eb7e16f652dcbe11d3a5af32f6ec339f8d8ead198f9df02237`; manifest SHA-256 `b37731a4a12e8bfa0b119fa32fc4879750c32ae75d21651645214a08a76450f1` |

Cymbalium also has older ABI v1 Source Bundles (including scalar and SIMD
Plate/Ride variants). They are available for v1 workflows, but are not ABI v2
Project Instrument or Audio Nodes and were not treated as v2 executions here.
No SoundFont Bundle was present in the `functone-sf2` checkout for this test.

## Validation and authorization

`plugin inspect` accepted and structurally validated the Piano Mono, Cymbalium
Plate Instrument, and external Resonator Bundles. It reported the Piano
Mono's Standalone Test capability as unsupported because that CLI path does
not accept the Manifest's `all_notes_off` declaration. The Project v2
Instrument path accepts the declared event set; actual Project renders below
confirmed this.

Piano Stereo inspection stopped at `invalid v2 audio port schema`, before
WASM execution. The failure is the external Manifest's `stereo` versus the
Host contract's `stereo_lr` spelling, not a runtime Trap. It was not patched.

Both Piano Mono and the Cymbalium Resonator were installed into an isolated
`FUNCTONE_PLUGIN_DIR` under `/tmp` and `plugin verify` returned
`manifest_and_module_hash_integrity`. Verify does not run Guest DSP or claim
module-structure validation. Project Validate and Render separately validated
module structure and identity. Explicit Bundle paths and isolated local-store
resolution produced the same composite-render PCM. No PM5/Nix Registry was
provided or tested in this task.

## Piano Mono results

The real external Piano Bundle rendered a one-second, 48 kHz Mono PCM24
Project. With the permitted 1,000,000,000 per-call ceiling, block sizes
256/512/1024/2048/4096 produced identical WAV SHA-256:
`a70cab4e8b0b49e603bf15d4ecf35127b6ef661b5469cfc7c50c029272e06682`.
Process call counts were 188/94/47/24/12. The 256-frame render was 48,000
frames, one channel, 144,044 bytes; elapsed time was 310.676 ms (3.22x the
audio duration). At 256 frames, process Fuel was 3,135,335,697 total, with a
212,821,584 maximum observed call; total Guest Fuel was 3,142,094,802. The
process and total Fuel per channel-frame were 65,319.494 and 65,460.308.
Observed linear memory was 1,376,256 bytes initially and peaked/finalized at
1,769,472 bytes, against a 67,108,864-byte Manifest reservation.

The 48,000-frame pedal Project at 512 frames produced the same PCM24 hash
`85ad368ac52e33d8de00615704570e37b241fea6f9ac23096a3568af672ceea8` for
Full, Repeat, Node Output, and Stem. Exact Range `[5000,30000)` matched the
corresponding Full PCM slice. Diagnostics-on and diagnostics-off outputs and
Fuel matched: 94 Process calls and 3,742,501,343 total Guest Fuel. This
Project exercised Note On/Off and pedal steps.

Fuel behavior was reproduced rather than inferred from the earlier report:

- The 10,000,000 default failed on the first 256-frame Process at frame 0.
- An explicit 100,000,000 per-call limit also failed on that Process.
- 1,000,000,000 per-call allowed the one-second test to complete. This is the
  existing hard ceiling; no limit was raised beyond it.
- The four-note Ballad Project (115,200 frames) succeeded at 256 and 1024
  frames with identical hash `f7e877d938ad8862c8e32a5a3c51dc5cd7fe5370d91f6bd2e5906f7ef2bbdc5c`.
  Calls were 450 and 113, with total Fuel 25,521,569,447 and 25,519,661,320.
  At 4096 frames it exhausted the 1B per-call budget at frame 53,248 during
  Process, with 9,612,949,004 Project Fuel already accounted. No output WAV
  was published.

The mono PCM16 output was 48,000 frames at 48 kHz, 96,044 bytes, SHA-256
`80579482677b06c9f657ba0f5aff63c9e4f183ea34030511107384e65cfbe211`.

## Cymbalium results

The CY7c Instrument Bundle rendered the 96,000-frame Plate 128 Project at all
five block sizes. All PCM24 outputs matched SHA-256
`81425a65c5e322d4f8132635851899c9404d3334418fe490f63d95f35d501ad1`.
Process call counts for 256/512/1024/2048/4096 were 375/188/94/47/24; total
Guest Fuel was 301,560,869 / 300,962,447 / 300,659,096 / 300,504,567 /
300,427,212. Elapsed times were 512.775 / 481.666 / 502.500 / 491.842 /
481.434 ms. At 256 frames, Process Fuel was 299,001,181 total, max call
2,019,983, with 5,046,272 bytes maximum observed linear memory against a
64 MiB reservation. Process and total Fuel per channel-frame were 3,114.596
and 3,141.259.

For the 4096-frame result, Full, Repeat, Node Output, and Stem bytes matched.
Exact Range `[12000,36000)` matched the Full PCM slice. The PCM24 WAV SHA was
the same above. PCM16 was 96,000 Mono frames at 48 kHz, 192,044 bytes, SHA-256
`56b14ec348bbe3459f3ef76bc5a232279a309ab7d9ec861dc728e980797a1d43`.

The Cymbalium external Resonator was also connected after the Piano Mono
Instrument in a Project v2 audio graph. It processed the Piano's actual audio
input; no Event Producer was routed into the `plugin_audio` Node because that
is not supported by the current Project subset. At 512 frames the render
completed 48,000 mono frames with 188 Process calls (94 per Node), 5,085,553,065
total Guest Fuel and 5,076,765,258 Process Fuel. The two Manifest reservations
totaled 128 MiB; observed aggregate linear memory peaked at 4,390,912 bytes.
Elapsed time was 850.941 ms (1.175x audio duration). Explicit-Bundle and
isolated-local-store renders matched PCM24 SHA-256
`f885036e3a5138d474c0752600336dcf5cecef77e7e52464d982997be7be6af2`.
The Render demonstrated external excitation, not Strike/Choke control of the
Audio Node. Cymbalium Instrument and Resonator remain distinct Plugin Kinds.

## Failures, limits, and untested cases at the original preflight

- Invalid Piano Stereo Manifest: rejected before Guest DSP.
- Piano default and 100M Fuel: per-call exhaustion; partial WAV absent.
- Piano four-note 4096-frame Ballad: 1B per-call exhaustion at frame 53,248;
  partial WAV absent.
- No Trap, invalid Guest output, or Memory Limit failure occurred in successful
  cases. A dedicated new failure-injection Guest was not introduced.
- At that preflight revision, no external Stereo Bundle passed current
  Manifest validation; real Stereo Instrument/Effect/Resonator execution was
  not measured. The Piano Stereo Instrument was subsequently verified in
  CY7c.7d. A real Stereo Effect/Resonator remains unavailable in the observed
  checkout. Synthetic Stereo Host/Graph paths remain covered by CY7c.6c.
- PM5 Registry resolution was not tested; isolated local Plugin Store and
  explicit Bundle resolution were.
- No subjective audio assessment or Reference Synth comparison was performed.
- Cymbalium's `plugin_audio` Event routing, audio fan-in, and Piano Stereo
  execution remain unavailable in this subset/Bundle state.

## Regression

Passed:

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`
- Strict Clippy with Plugin Host disabled and enabled.
- Native release builds with Plugin Host disabled and enabled.
- Workspace `cargo check` for `wasm32-unknown-unknown` and `wasm32-wasip1`.
- `nix flake check`; Standard and Tiny package builds.
- CY7c.6c.3 targeted tests and CY7c.6b.2 standalone smoke script.
- AI5f canonical regression: 4 WAV and 5 Stem hashes/sizes matched.
- Manual real-Bundle Project Validate, Full/Repeat, Node, Stem, Exact Range,
  block-partition, PCM16/PCM24, explicit authorization, and isolated local
  store checks listed above.

The Nix flake check omitted `aarch64-linux`, `aarch64-darwin`, and
`x86_64-darwin` on this host. WASM/WASI release builds and a separate full
CY7c.2b shell smoke rerun were not performed in this preflight; Workspace
tests and the targeted CY7c.6b.2 / CY7c.6c.3 checks passed. External checkout
status remained unchanged: Piano clean, Cymbalium retained its pre-existing
untracked `flake.lock`.

## Reproduction outline

Set Bundle variables to existing external paths. Keep the plugin store
isolated and leave the external checkout read-only:

```sh
export FUNCTONE_PLUGIN_DIR=/tmp/cy7c7a-isolated-store
functone plugin inspect "$PIANO_MONO_BUNDLE" --json
functone plugin install "$PIANO_MONO_BUNDLE"
functone plugin verify functone.dev.piano.v2.mono --version 0.1.0 --json
functone project render "$PIANO_PROJECT" \
  --plugin-bundle functone.dev.piano.v2.mono="$PIANO_MONO_BUNDLE" \
  --plugin-block-frames 256 --plugin-fuel-per-call 1000000000 \
  --plugin-diagnostics --json -o /tmp/piano.wav
```

Use matching identity and explicit paths for Cymbalium nodes. Keep the
resonator's audio input edge explicit. Do not treat `plugin verify` as Guest
execution; Project Validate checks structure without DSP, and Render is the
runtime test.

## CY7c.7d follow-up and status reevaluation

The follow-up observed the Piano checkout at
`95d44197a406b3b6ea78d49493bc51dd044b0055`, after it had initially been seen
at `0508d50b4e4cb0f7742730860ef60225c4fd934a`. We did not modify the external
checkout. The current Stereo Bundle passed Inspect and Module Structure
validation, isolated local Install/Verify, Project Validate, and real Stereo
Full/Repeat/Node/Stem/Exact Range rendering. Effective block sizes 256 and 512
rendered byte-identical PCM24; requests for 1024, 2048, and 4096 were clamped
to the Manifest's 512-frame maximum and matched the same PCM. PCM16 and
PCM24 each reported two channels. Diagnostics ON/OFF preserved PCM and total
Fuel. Two Stereo roots mixed as Stereo, mixed Mono/Stereo roots were rejected
before DSP, and an independent mixed Mono/Stereo Stem operation retained each
Stem's channel count. Exact measurements are in
[CY7c.7d](CY7C7D_STEREO_INTEGRATION.md).

This resolves the only compatibility blocker recorded in the initial
preflight, so CY7c.7a is now Complete. A real Stereo Effect/Resonator Bundle,
real Stereo fan-out, Registry resolution for this Bundle, and listening
assessment remain untested and are not represented as successful.
