# MP8b Completion: Stereo FDN Early CLI / Graph / Resource Integration

## Scope and result

MP8b integrates the MP8a `stereo_fdn_reverb()` DSP into Runtime Graphs, Early
CLI Project JSON, preflight dimensions, Resource checks, and public operation
discovery. MP8a remains Complete. MP8c (early reflections), MP8d (presets and
integration review), and MP8 overall remain incomplete.

## Operation contract

`stereo_fdn_reverb` is a separate operation from `fdn_reverb`. It has one Audio
input and one Audio output. It accepts a one- or two-channel input and always
returns two channels, preserving the input start frame and frame count. It does
not extend the tail; use `audio_pad` before the operation when a longer output
extent is needed. `mix=0` still produces Stereo (a mono input is dual-mono).
Width affects only Wet Side, and predelay affects only the wet input to the
network. Intrinsic reproducibility is Pure; effective reproducibility follows
the existing graph propagation rules.

The Early CLI requires all six literal parameters:

| Parameter | Accepted values |
| --- | --- |
| `decay_seconds` | finite, positive; derived feedback must remain below 1 |
| `damping` | finite, `[0, 1)` |
| `size` | finite, `[0, 1]` |
| `mix` | finite, `[0, 1]` |
| `width` | finite, `[0, 1]` |
| `predelay_seconds` | finite, `[0, 0.25]` |

The Project sample rate supplies `sample_rate`. No parameter binding or new
control modulation was added. The same operation is available in ordinary
graphs, composed graphs, and supported Sequence Voice Graphs as a downstream
effect. A Stereo Voice output requires a Stereo Sequence Renderer and cannot
be combined with per-note Pan; mono Voice behavior is unchanged.

## Dimensions and resources

Graph and composed-graph dimension inference validate one Mono/Stereo input and
report `(same frames, 2 channels)`. Voice output inference reports two channels
and the existing renderer extent remains authoritative; no automatic tail
extension was introduced. Mix Matrix input width, graph output, node/stem
selection, and output resource dimensions therefore use the actual Stereo
extent.

The shared DSP buffer-plan helper uses the renderer's exact round-to-nearest,
ties-to-even delay conversions, scaled line dimensions, and feedback-stability
check. Its `internal_f64_frames` value counts the eight FDN delay lines plus two
Mid/Side predelay lines when they are used. It is an f64 element count, not PCM
channel-frames or bytes, and excludes output planes. Dry-only and empty renders
plan no internal FDN buffers. Before render, the CLI checks this finite
auxiliary element count against the existing `intermediate_channel_frames`
ceiling, then checks checked byte multiplication and the platform `isize`
allocation bound. The auxiliary count is not added to the PCM
`intermediate_channel_frames` total, and no Resource Profile or JSON report
schema changed. Existing resource dimensions still account for the operation's
two-channel output. Runtime allocation remains fallible through existing DSP
allocation handling.

## Example

[`examples/early_cli/stereo_fdn_reverb_project.json`](../examples/early_cli/stereo_fdn_reverb_project.json)
uses a Mono sine source, an explicit 24,000-frame `audio_pad`, then the Stereo
FDN. At 48 kHz, preflight reports a 72,000-frame, two-channel output. The
tail is part of the output because the pad precedes the effect; the FDN itself
does not extend extent. The fixture is listed through operation discovery and
described in the [Operation Catalog](OPERATION_CATALOG.md),
[Early CLI guide](EARLY_CLI.md), [authoring guide](AI_AUTHORING_GUIDE.md), and
[README](../README.md).

## MP8a record correction

The benchmark source in `crates/functone-dsp/examples/mp8a_compare.rs` uses
`width=0.75`, not 1. The MP8a benchmark README and performance description were
corrected to that value. The public API comment now distinguishes the 1/2
Mid/Side input transform from the normalized orthogonal Hadamard
injection/output vectors. MP8b shares the MP8a buffer-plan calculation with
the renderer so preflight and DSP use the same delay rounding and stability
test. The MP8a benchmark is rerun for this milestone; its observed outputs and
whether the historical hashes match are recorded below after verification.

## Verification

Verification is recorded from the actual MP8b run in the final table below.
The focused checks cover Runtime-to-DSP output equality, Pure classification,
cache-key distinction for every Stereo FDN parameter and sample rate, Early
CLI validation, explicit-tail Stereo render dimensions, and deterministic
repeat render. Existing `fdn_reverb` code path and operation identifiers remain
unchanged; canonical WAV/Stem regression results are listed separately.

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo test --workspace --locked` | Passed; workspace unit, integration, and doc tests; existing explicitly ignored manual measurement tests remain ignored. |
| Strict workspace Clippy | Passed: `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| Native Release | Passed: `cargo build --workspace --release --locked` |
| `wasm32-unknown-unknown` check and Release build | Passed |
| `wasm32-wasip1` check and Release build; Wasmtime smoke | Passed |
| Nix flake check and package build | Passed; one `x86_64-linux` check executed; `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` excluded. `nix build .#functone --no-link` passed. |
| AI5f canonical WAV/Stem hashes | Passed: four canonical WAVs and five Frequency of Blue Stem WAVs matched SHA-256 and byte sizes; generated Stem manifest entries matched artifacts. Manifest JSON hash/size differed informationally. |
| MP2b and MP7 regressions | Passed through workspace tests, including `mp2b_delay_reverb_and_fdn_preserve_extent_and_render_explicit_tail` and MP7 curve/envelope tests. |
| MP8a width correction/re-run | Passed: fixture source and docs now both use width `0.75`; output hashes unchanged from recorded values. Harness SHA-256 `040d0afc589c694f8e7fc94abfa6db7bff79c02dbec21b83148424ca1a5b53be`. |

The small Example was separately validated with `--profile standard`, rendered
twice as PCM24 at 48 kHz, two channels, 72,000 frames, and produced the same
WAV SHA-256 (`ad1989f4414922837751c6a287069570fe8f27aad3350d4ff36b5f63c8349667`).
Exact Range `[48000,72000)` matched the corresponding full-render crop; Node
Tap and Stem output bytes matched; WAV analysis reported two channels. The
preflight plan reported 72,000 output frames and 264,000 intermediate PCM
channel-frames. That PCM count excludes the separately bounded f64 FDN
auxiliary allocation elements.

Additional integration cases validate and render a composed multi-Sequence
graph with Stereo FDN after a stereo Mix Matrix, and a two-channel Sequence
Renderer whose Voice Graph uses Stereo FDN after a NoteField-bound Sine/Pitch
Curve source. Reader validation requires all six Voice Operation parameters
to be f64 and lowering/preflight checks the same DSP ranges as ordinary
Project graphs.

The MP8a-preceding baseline CLI was not available as a compatible binary for
this Project operation. The direct Graph-vs-DSP test compares output bytes
within the current build, while existing MP2b and AI5f canonical regression
tests verify the legacy FDN path and project audio remain unchanged.

## Limits

Stereo early reflections, modulation, automatic tail extension, presets,
Resource Profile redesign, persistent render cache, and Web/CUI integration
are outside MP8b. No listening assessment is part of this milestone.
