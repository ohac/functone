# MP8d Completion: Stereo Reverb Presets and Integration Review

Status: **Complete**. MP8a, MP8b and MP8c remain Complete; MP8 is now
Complete. Existing AI5d, M5.1 and H.3 deferrals are unchanged.

## Stereo FDN effect presets

Four fixed presets were appended to the existing effect catalog. The first
ten Effect Preset IDs, defaults, lowering and output behavior remain
unchanged. All four use the MP8c `StereoFdnReverbEarlyReflectionsSpec` and
lower through the existing `AudioOp::StereoFdnReverbEarlyReflections` DSP
path. Preset values are fixed; `effect_preset` has no override parameters.

| ID | Decay s | Damping | Size | Mix | Width | Predelay s | Early Mix |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `stereo_fdn_reverb_small_room` | 0.7 | 0.55 | 0.25 | 0.22 | 0.75 | 0.006 | 0.45 |
| `stereo_fdn_reverb_chamber` | 1.3 | 0.42 | 0.50 | 0.28 | 0.85 | 0.012 | 0.35 |
| `stereo_fdn_reverb_hall` | 2.4 | 0.35 | 0.80 | 0.28 | 1.00 | 0.022 | 0.20 |
| `stereo_fdn_reverb_plate_style` | 1.8 | 0.22 | 0.65 | 0.25 | 0.95 | 0.010 | 0.10 |

The Plate Style name describes a bright reverb voicing goal, not a physical
metal-plate simulation. The values are starting points and are not universal
mix recommendations.

Each preset accepts Mono or Stereo and always returns Stereo. It preserves
Start Frame and Frame Count, including when the input is Mono; there is no
automatic tail extension. Put explicit `audio_pad` before the effect when a
longer effect window is required. A Stereo Voice Renderer is needed when its
Voice Graph becomes Stereo, and per-note Pan cannot be combined with this
stereo output contract. Use `stereo_fdn_reverb` for explicit parameter values.

The preset catalog now has 14 Effect Presets and 202 total catalog entries
(128 GM instruments, 47 percussion, 13 source and 14 effect presets). Counts
reported by Discovery are calculated from catalogs. New preset Preview
projects use a Mono sine source, an explicit pad before the effect of
`ceil(decay_seconds * 48000)` frames, and a Stereo output. Preview WAV format,
channel count and frame count are read from the rendered file for reporting.
The prior 198 preset Preview audio, format and rendering policy remain
unchanged. The four new previews are PCM24 at 48 kHz and have `12,000 + pad`
frames.

## Deterministic measurements

Reproduce the table with:

```sh
nix develop -c cargo run -p functone-dsp --example mp8d_preset_measurements --release --locked
```

The harness uses a 48 kHz, three-second stereo signal. Its impulse fixture is
an in-phase unit impulse at frame zero. Its music fixture is a deterministic
110/164.81/220 Hz chord-like signal for two seconds followed by one second of
silence. Peak and RMS use the named complete output window; correlation,
Side/Mid ratio and mono fold-down are computed from the same active window.
Tail RMS windows are 2.0–2.5 s and 2.5–3.0 s. Saturation counts inspect both
channels for Q4.28 endpoint samples. Outputs are deterministic on repeated
render. These measurements characterize these fixtures only; they do not
establish perceptual preference or general preset loudness.

| Preset | Impulse Peak | Impulse RMS | Impulse L/R corr. | Impulse Side/Mid dB | Music Peak (0–2 s) | Music RMS (0–2 s) | Music L/R corr. | Music Side/Mid dB | Fold RMS | Tail RMS 2–2.5 s → 2.5–3 s | Saturated |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Small Room | 0.780000 | 0.002059 | 0.997273 | -28.648 | 0.247901 | 0.052150 | 0.996180 | -24.729 | 0.052062 | 0.00000503 → 0.000000036 | 0 |
| Chamber | 0.720000 | 0.001907 | 0.991965 | -23.943 | 0.234117 | 0.047128 | 0.992094 | -23.110 | 0.047013 | 0.00006255 → 0.00000438 | 0 |
| Hall | 0.720000 | 0.001915 | 0.982162 | -20.458 | 0.228498 | 0.044122 | 0.908314 | -13.181 | 0.043099 | 0.00115947 → 0.00027279 | 0 |
| Plate Style | 0.750000 | 0.001996 | 0.981522 | -20.303 | 0.244603 | 0.049613 | 0.978237 | -18.258 | 0.049247 | 0.00039509 → 0.00005771 | 0 |

The musical signal has one second of silence after its two-second source, so
the three-second window does not imply that each preset's full T60 has elapsed.
Correlation and fold-down values should be interpreted with the signal and
window, not as standalone quality scores.

## Agent Skill

Added the generic English [`skills/functone/SKILL.md`](../skills/functone/SKILL.md)
with the requested frontmatter. It describes supported discovery and render
workflows, schema-aware authoring, MIDI interchange, stereo FDN channel/tail
contracts, analysis, reproducibility limits, and deliverables. It avoids
agent-service-specific setup and does not promise cross-environment bitwise
identity. README links the Skill. Main commands were smoke-tested using the
Native Release CLI, including capabilities, examples, operations, presets,
schema, validate, render, info/analyze and preset previews.

## Integration and verification

- Catalog enumeration checks unique IDs and names, 14 effects and 202 total
  entries. The original ten effect names remain first and unchanged.
- Typed preset output is compared with Graph execution and direct DSP for
  the new presets. Project rendering compares each preset against the
  explicit `stereo_fdn_reverb` parameter set, verifies Stereo PCM24 output,
  the padded frame count, and deterministic re-render bytes.
- Stereo FDN Preset Discovery reports Mono/Stereo input, always-Stereo output,
  preserved extent, no automatic tail and no parameter overrides.
- Preset-to-explicit-Operation PCM equality, deterministic rerender, Stereo
  channel count and padded extent passed for all four presets. Mono Graph,
  composed-graph and Pitch-Curve Voice Graph preset paths passed; three-channel
  input rejection passed. Existing MP8b/MP8c tests cover exact range, Node
  Render, Stem Render, cache and zero-Early-Mix compatibility.
- AI5f canonical 4 WAV and 5 Stem render hashes and byte sizes passed. The
  five Stem WAV hashes and byte sizes also matched their manifest. MP8b's
  existing Project rendered to SHA-256
  `ad1989f4414922837751c6a287069570fe8f27aad3350d4ff36b5f63c8349667`; MP8c's
  existing Project rendered to SHA-256
  `7d0809761cc0cf4bcee68ebc6b685ea2a9395c897a7cd8d86769679671ff8f9c`.
  The MP8a comparison example reproduced the existing Stereo FDN Q4.28 hash
  `92a4b9ba27e4a38ea06436f98c36e96de2332646029407ed46dc3f1b5906a25e` and
  the legacy `fdn_reverb` comparison hash
  `176520b95089b1bcbd49bc66220d473938ce3203fe798c79a0804f7d8e691bc2`.
- The workspace test suite, strict all-target Clippy, formatting check, Native
  Release build, wasm32-unknown-unknown and wasm32-wasip1 checks/Release
  builds, and Wasmtime version smoke passed. Nix flake check passed its one
  configured check action; it omitted `aarch64-darwin`, `aarch64-linux`, and
  `x86_64-darwin`. `nix build .#functone --no-link` passed.
- MP8a's API comment now distinguishes the `1/2` Mid/Side input transform
  from the normalized orthogonal Hadamard rows used for injection/output.

## Remaining limits

There are no user-configurable tap arrays, preset overrides, automatic tails,
FDN modulation, room geometry or physical plate model. A Mono input becoming
Stereo can require a Stereo graph/renderer contract downstream. Human
listening was not a completion requirement. Deferred AI5d, M5.1 and H.3 work
was not restarted.
