# MP12b — Saturation, Overdrive and Distortion

## Status and implementation

MP12b is Complete. MP12c and MP12d remain Not started; MP12 overall remains
in progress. The milestone exposes the existing `Waveshaper` and `Distortion`
DSP as the Early CLI `waveshaper` and `distortion` Operations. It does not add
a shaping curve, change Tape Simulation, or alter existing Effect Presets.

Both operations preserve input channel count, start frame, and frame count,
do not crossfeed or append a tail, and are Pure. `mix = 0` returns the input
PCM exactly after validating the operation parameters. No automatic output
gain is applied; use a downstream `gain` operation when a level adjustment is
needed.

| Operation | Required parameters | Contract |
|---|---|---|
| `waveshaper` | `kind`, `drive`, `mix` | `kind`: `tanh`, `cubic`, `hard_clip`; finite `drive >= 0`; `mix` in `[0, 1]`. Lightweight, no oversampling; nonlinear harmonics can alias. |
| `distortion` | `kind`, `drive`, `tone`, `mix`, `oversample_factor` | Same kinds and drive; `tone` and `mix` in `[0, 1]`; oversample factor is 1, 2, 4, or 8. Uses Project Sample Rate. |

The distortion path retains the existing windowed-sinc up/downsampling,
shaper equations, tone low-pass, operation order, and Q4.28 conversion.
Tone maps logarithmically from 1 kHz to 18 kHz, clamped below 0.9 of the
oversampled Nyquist frequency at low rates. Oversampling reduces alias energy
for some signals; it is not a universal quality guarantee. Neither operation
performs automatic loudness compensation.

## Distortion allocation preflight

`distortion_buffer_plan()` is shared by DSP validation and Project preflight,
including the existing Distortion Effect Preset path. It checks the
oversampled Sample Rate and frame product, channel dimensions, `usize` and
`isize` conversions, and checked byte arithmetic before allocating. The
current renderer keeps two oversampled PCM buffers live. The plan also
accounts for the decimation kernel, polyphase kernels, and per-phase `Vec`
metadata; these auxiliary bytes are not ordinary graph PCM channel-frames.

The combined ceiling is 128 MiB per Distortion node. This explicit finite
bound caps the largest temporary oversampled PCM and filter-kernel footprint;
it does not raise any Resource Profile limit. At 8x, the exact frame boundary
depends on channel count and kernel metadata (the tests cover one- and
two-channel boundaries). Oversized requests are rejected during preflight.
An empty input has no PCM or kernel allocation, but parameter and sample-rate
checks still run. The 128 MiB ceiling is an additional safety constraint and
may reject unusually large otherwise-profile-valid Distortion nodes.

The present DSP still allocates both oversampled buffers for a render; this
milestone does not redesign it as a streaming or per-channel bounded-memory
processor.

## Example and measurements

[`drive_effects_project.json`](../examples/early_cli/drive_effects_project.json)
uses one GM Program 28 Version 2 phrase to compare Dry, Waveshaper
saturation, oversampled overdrive, hard-clipped distortion, and a matching
explicit setting for the existing `distortion_light_drive` preset. The
Project validates with `standard` at 48 kHz for 205,714 frames. Every output
was rendered twice and had the same 617,186-byte mono PCM24 dimensions. The
fixture does not claim that the preset is the best musical setting; it checks
that the preset lowers to the same DSP settings as an explicit Operation.

| Output | Peak | RMS | Full-scale PCM24 samples | CLI wall ms | SHA-256 |
|---|---:|---:|---:|---:|---|
| Dry | 0.780589 | 0.089804 | 0 | 12.1 | `032be1058203164bc1f852e39e77c813b0fb521e4ce4f2908b1490c446193fbc` |
| Saturation (Tanh) | 0.868353 | 0.140258 | 0 | 18.4 | `880e3fed408cea92aeb4055c3771ae70de4b6650325415382a98dde3c10f4a2e` |
| Overdrive (Tanh, 4x) | 0.838941 | 0.238116 | 0 | 133.0 | `d13accc36d3a5f0997b0797f155645f36ffe33b2dc871d745efdece16a53b968` |
| Distortion (Hard Clip, 8x) | 0.825665 | 0.349682 | 0 | 215.1 | `8e1ce30ed66c9897016fffc70d911433682705983455d433e08b6533dc7064dd` |
| Explicit preset-equivalent settings | 0.756276 | 0.158606 | 0 | 126.2 | `2a0e8347e5ef9b00f64c74cdaa89754e3f53cd440a64363fd3ccd429e867e80b` |
| `distortion_light_drive` preset | 0.756276 | 0.158606 | 0 | 127.5 | `2a0e8347e5ef9b00f64c74cdaa89754e3f53cd440a64363fd3ccd429e867e80b` |

Times are one observed CLI command duration including project read,
preflight, render, WAV writing, hashing and statistics, but excluding process
and Nix launcher startup. They are not repeated benchmark medians. The
existing DSP test `oversampling_8x_reduces_inharmonic_aliasing_energy_compared_to_1x`
uses a hard-clipped sine and observes less than 5% of the 1x inharmonic/alias
energy at 8x for that fixture. This is a bounded signal-specific comparison,
not an across-the-board oversampling claim. No human audition or sound-quality
ranking is claimed.

The measurement harness is [`benchmarks/mp12b/run_measurements.py`](../benchmarks/mp12b/run_measurements.py).
It writes generated WAVs under a temporary directory; no audio is committed.

## Tests and verification

Added DSP buffer-plan boundary tests and CLI integration coverage for both
operations, explicit-versus-preset Distortion equivalence, invalid/missing
parameters, early rejection, Voice Graph lowering, Node Output, Stem, Exact
Range and repeat-render equality. Existing `waveshaper()` processing order
was factored behind a validator without changing its transfer equations or
output.

Checks completed on NixOS x86_64:

- Workspace tests, strict Clippy, formatting, Native workspace Release build.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace check and Release
  builds; Wasmtime smoke.
- `nix flake check` and `nix build .#functone --no-link` passed on
  `x86_64-linux`. The flake omitted `aarch64-darwin`, `aarch64-linux`, and
  `x86_64-darwin` as incompatible systems; those targets remain unverified.
- AI5f regression: all four canonical WAVs and five Frequency of Blue Stem
  WAVs passed hashes and sizes, including Manifest-to-WAV checks. The W08
  manifest JSON hash is informational and differs; its declared WAV values
  and all audio artifacts passed.
- MP10d: seven Recipes / 65 outputs and repeat hashes passed. MP10e cache
  integration passed (four Cold misses then four Warm hits; changed downstream
  effect retained the renderer hit and the cache-enabled WAV matched the
  uncached render).
- MP11b Phase-zero/equivalence check passed; MP11c's three outputs repeated
  with the recorded hashes; MP11d's seven preset / three recipe integration,
  explicit-operation equivalence, repeatability, and cache checks passed.
- MP12a's five-output harness completed. Its documented hashes and integration
  checks passed; the MP12a band-pass description was corrected to match the
  existing constant-peak RBJ coefficient form with unity response at center.
- MP8b and MP8c example projects were rerendered with the Native Release CLI;
  their recorded hashes matched. MP9c, MP10b, and MP10c example projects were
  also rerendered and matched their recorded hashes (`577676…d72a`,
  `026a46…3ffc`, and `f9e434…c884`). MP9a/MP9b existing results are retained
  from the recorded MP10c/MP11d regression. MP10c's seven selected models and
  MP10b's v1/v2 guitar path remain unchanged by this milestone.
- JSON parsing and `git diff --check` passed.

No new dependency, unsafe code, Resource Profile change, or Project Format
version change was introduced.

## Limits

The existing Distortion kernel and its intermediate quantization remain as
implemented. Waveshaper is intentionally unoversampled and can alias.
Distortion's oversampling cost depends on frame count, channel count and
factor; users should measure their actual signal and headroom. No amp or
cabinet simulation and no new Distortion preset were added; those remain
outside MP12b.
