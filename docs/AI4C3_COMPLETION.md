# AI4c.3 — Stem Manifest & Analysis

## Status and implementation

AI4c.3 is complete for the bounded Early CLI subset. AI4c.1–AI4c.3 and AI4c
are complete. AI4d and AI4 overall remain unfinished. M5.1 remains deferred:
H.3g.8b.2 Step 3 is unstarted, F-H3G8A-01 is open, and H.3g/H.3/M5.1 are
incomplete.

The implementation reuses the existing `functone-analysis` time-domain,
spectral, feature, loudness, and true-peak code. `stems analyze` calls the
existing WAV report path in-process; it does not start one CLI child per Stem.
Render-time analysis consumes the existing Runtime `AudioBuffer` callback for
internal analysis and the exact encoded WAV bytes for PCM analysis. It does
not re-render or run a second DSP path.

## Commands

```sh
functone stems analyze stems-output/manifest.json \
  --output-dir stem-analysis --spectral --spectral-features \
  --loudness --true-peak --json

functone stems analyze stems-output/manifest.json \
  --stem piano --stem bass --range 8s:12s \
  --spectral --spectral-window 0.1s --output-dir selected-analysis --json

functone stems render song.json --request stems.json \
  --output-dir stems-output --analyze --analysis-domain both \
  --spectral --spectral-features --json
```

The render Analysis Domain defaults to `wav`; accepted CLI values are `wav`,
`internal`, and `both`. Reports use the canonical values `pcm_wav` and
`internal_q4_28`. Analysis-specific flags require `--analyze`. Render `--range`
selects the emitted Stem frames; it is not a second, narrower analysis range.
`--stats` continues to describe the PCM WAV only.

## Validation, ranges, and reports

The new bounded Stem Manifest v1 parser uses the existing strict JSON parser,
rejects duplicate keys, unknown fields, unsupported versions, malformed
required fields, and inconsistent frame extents. Selected artifacts must be
the manifest-named `<id>.wav` regular files. The CLI verifies the same bytes it
passes into analysis against manifest SHA-256, file size, PCM encoding, sample
rate, channel count, and frame count. Unselected WAV files are not opened or
hash-verified. The source Project hash copied from a Render Manifest is
recorded provenance; the Project and external Assets are not re-read or
verified. Source-file replacement races between filesystem checks and opening
are not claimed to be prevented.

WAV analysis uses WAV-local half-open frames. The Analysis Manifest records
Node-local positions using `origin_frame + start_frame + wav_local_frame`;
individual Analysis Reports retain their WAV-local frame positions and carry a
separate mapping. Effect delay and tails do not identify the originating Note
or Sequence occurrence.

`analysis-manifest.json` is separate from and never modifies the Render
Manifest. It identifies the source Manifest hash, records Project hash as
unverified provenance, gives report Paths and hashes, contains a compact
columns/rows Summary, and records resource estimates. In `both` mode, a Stem
has two independent Analysis Reports. Render-time Analysis Manifest records
refer to the completed Render Manifest hash. The Analysis Manifest is the
completion marker for analysis publication; the Render Manifest remains the
completion marker for the existing render contract.

Output directories must be new. Detail reports are staged and published with
no-replace links, with the Analysis Manifest last. Ordinary failures clean up
files created by this command and do not replace an existing output. This is
not a crash-durable whole-directory transaction or a guarantee against
concurrent source-file replacement.

## Analysis domains

`pcm_wav` measures the actual PCM16/PCM24 output after decoding the generated
WAV. With identical options it uses the same measurement code and results as
`functone analyze STEM.wav`. `internal_q4_28` measures the selected Runtime
Q4.28 buffer before PCM encoding. It does not clamp, normalize, or apply PCM
rail conversion; values above 1.0 may therefore produce positive dBFS values.
PCM-specific Full-scale Count is `null` with an explicit not-applicable
status. Internal `Loudness` and `True Peak` are rejected because their
accepted input-range contract for amplitudes outside the PCM range has not
been validated. This does not change standalone WAV Loudness/True Peak.

Neither domain infers Mix Contribution. A Stem is a Node Tap and may overlap
other taps. Power ratios are relative only to the measured Spectrum. They are
not contribution percentages, mix quality judgments, or evidence of audible
cause.

## Limits

The batch path publishes non-configurable limits through `functone limits`
and capabilities:

| Resource | Limit |
|---|---:|
| Stem Manifest input | 4 MiB |
| Stems per request | 32 |
| WAV input per selected Stem | 64 MiB |
| Cumulative analyzed channel frames | 64,000,000 |
| Cumulative FFT work estimate | 1,000,000,000 |
| Explicit average Spectrum bins | 65,536 |
| Analysis Reports plus Analysis Manifest | 32 MiB |

Each decoded WAV also remains subject to standalone analyze limits, including
the per-input decoded channel-frame, channel, temporal, loudness, and
spectral-work limits. `both` counts both domains' analysis work and channel
frames. FFT work is a resource estimate, not a count of machine instructions;
these limits are not measured RSS.

## Frequency of Blue trial

On the existing `examples/ai1c_trials/frequency_of_blue.json`, one five-tap
`stems render --analyze --analysis-domain both --spectral
--spectral-features` run produced the baseline WAV hashes below. The run used
the standard profile, 48 kHz stereo PCM24, full 1,536,000-frame Node outputs,
and Debug `cargo run`; it reported one Graph lowering, 7 Cache hits, 5 misses,
and 5 renders. All five WAVs matched the AI4c.2 reference hashes. The input
Project remained unchanged.

The following table compares those internal Q4.28 reports with a later
`stems analyze` run over the exact WAV artifacts using Spectral Features,
Integrated Loudness, and True Peak. Values are from a single full-file report
per Stem. `below_20hz` contains the band power and its ratio to total Spectrum
power. Loudness and True Peak are intentionally unavailable for the internal
domain. PCM out-of-range count comes from the Render Manifest and is zero for
all five outputs.

| Stem | Domain | Peak | RMS | DC offset | Integrated LUFS | True Peak dBTP | Centroid Hz | <20 Hz power | <20 Hz ratio | PCM out-of-range |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| piano | PCM WAV | 0.2729008198 | 0.0465817594 | -0.0071299578 | -24.5769044414 | -11.2735037983 | 340.1593734695 | 0.0001547559 | 0.0712998659 | 0 |
| piano | internal Q4.28 | 0.2729008049 | 0.0465817594 | -0.0071299578 | — | — | 340.1593735854 | 0.0001547559 | 0.0712998658 | 0 |
| bass | PCM WAV | 0.0505090952 | 0.0104302280 | 0.0000051850 | -36.7015586181 | -25.9255078626 | 767.9442766830 | 0.0000000077 | 0.0000707821 | 0 |
| bass | internal Q4.28 | 0.0505090915 | 0.0104302280 | 0.0000051850 | — | — | 767.9442786787 | 0.0000000077 | 0.0000707821 | 0 |
| drums | PCM WAV | 0.4751080275 | 0.0553358770 | 0.0003741439 | -22.6326828662 | -6.4641526330 | 3013.1898961123 | 0.0000054003 | 0.0017804257 | 0 |
| drums | internal Q4.28 | 0.4751080275 | 0.0553358771 | 0.0003741439 | — | — | 3013.1898897825 | 0.0000054003 | 0.0017804256 | 0 |
| balance | PCM WAV | 0.2165291309 | 0.0342914956 | -0.0049225875 | -27.2476506826 | -13.2808986536 | 565.2299674838 | 0.0000751619 | 0.0639466413 | 0 |
| balance | internal Q4.28 | 0.2165290788 | 0.0342914956 | -0.0049225875 | — | — | 565.2299683274 | 0.0000751619 | 0.0639466411 | 0 |
| room | PCM WAV | 0.1827647686 | 0.0293353971 | -0.0054137044 | -28.6703416218 | -14.7521106927 | 555.8433489870 | 0.0000684441 | 0.0795638347 | 0 |
| room | internal Q4.28 | 0.1827647537 | 0.0293353971 | -0.0054137044 | — | — | 555.8433499435 | 0.0000684441 | 0.0795638347 | 0 |

The non-zero below-20 Hz readings are measurements of these taps under the
existing FFT windowing and band-bin definitions. They are not proof of a DC
fault or a causal source. WAV decoding/quantization produces small differences
from internal values, while the reported PCM out-of-range count is still zero.
No listening evaluation was performed.

| Stem | Expected / measured PCM24 WAV SHA-256 | Result |
|---|---|---|
| piano | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | match |
| bass | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | match |
| drums | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | match |
| balance | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | match |
| room | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | match |

The five-WAV output was 46,382,619 bytes including WAVs, Render Manifest,
and render-time Analysis Reports/Manifest. In a separate batch run, the five
PCM reports were 140,007 bytes and the standalone Analysis Manifest was
43,663 bytes. Full per-Report files were approximately 24.8 KiB. These are
observed artifact sizes; no controlled timing or RSS benchmark was recorded.

The separate `stems analyze` run's per-Stem spectral, loudness, and true-peak
sections matched the existing standalone `functone analyze` sections for
`piano.wav` with identical options. Analysis was sequential and reused the
existing core; no project render occurred during this run.

## Verification and remaining work

The focused `stems_render` integration suite passed (6 tests), including both
domains, Analysis Manifest references/hashes, WAV reanalysis, a selected local
range with Node-frame mapping, existing destination protection, shared-runtime
taps, and exact-range comparisons. The Stem Manifest parser unit test passed.

Final checks:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | passed |
| `cargo test --workspace --locked` | passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | passed |
| `wasm32-unknown-unknown` portable Workspace check with Analysis features | passed |
| WASM Release build | passed |
| `wasm32-wasip1` Analysis-feature check | passed |
| WASI Release smoke build | passed |
| Wasmtime smoke execution | not run: `wasmtime` is not available in the environment |
| `nix build .#functone --no-link` | passed |
| `nix flake check` | passed; Nix reported 0 runnable flake checks |
| Four baseline PCM24 WAV hashes | all matched |
| Frequency of Blue five Stem hashes | all matched |
| `git diff --check` | passed |

The Nix package source initially omitted the new Rust module while it was
untracked. Staging that new source file made it part of the local flake source;
the subsequent package build passed. No dependency or Nix configuration was
changed.

Known limits: internal Loudness/True Peak remain explicitly unsupported;
Manifest Project/Asset provenance is not revalidated; unselected WAV files
are not checked; publication does not promise crash durability or concurrent
source replacement protection; analysis uses bounded whole-file WAV decoding
rather than streaming. EBU Test Set conformance remains open. AI4d may consume
the compact Summary and detail Reports, but causal Note/Occurrence attribution
must account for Effects, delays, tails, and the distinction between Node Tap
and Mix Contribution.
