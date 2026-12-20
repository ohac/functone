# MP9a — IPA Vowel Catalog and Static Presets

Status: Complete. MP9b and MP9c are not started; MP9 remains in progress.

## Implementation

MP9a adds 13 static Source Presets to the existing `source_preset`
Operation. Each lowers to the existing `FormantSynthSpec` and `FormantSynth`
DSP. The presets are Pure, mono, use the Project Sample Rate and requested
Frame Count, and retain existing Q4.28 quantization and deterministic
rendering. No new DSP algorithm, Project Operation, Note Field, dependency, or
unsafe code was added.

All new presets use the same three resonators, open quotient, skew, and source
excitation. The static settings are: F1/F2/F3 relative amplitudes
`1.0/0.55/0.25`, bandwidths `80/120/180 Hz`, `open_quotient=0.6`, `skew=0.7`,
and source `amplitude=0.01`. The low common excitation amplitude was selected
after an initial `0.15` trial reached full scale in many presets. The final
0.01 setting had no full-scale samples in the 117-case matrix below. These
bandwidth, gain, excitation, and voice-shape settings are synthesis design
estimates, not values fitted to a speaker.

| IPA | Stable Preset ID | F1 / F2 / F3 (Hz) | Basis |
|---|---|---:|---|
| /i/ | `ipa_vowel_i` | 300 / 2345 / 3003 | adult-male reference table |
| /ɪ/ | `ipa_vowel_small_i` | 445 / 1974 / 2654 | adult-male reference table |
| /e/ | `ipa_vowel_e` | 497 / 1982 / 2557 | adult-male reference table |
| /ɛ/ | `ipa_vowel_epsilon` | 534 / 1855 / 2643 | adult-male reference table |
| /æ/ | `ipa_vowel_ash` | 694 / 1809 / 2580 | adult-male reference table |
| /ɑ/ | `ipa_vowel_script_a` | 754 / 1214 / 2468 | adult-male reference table |
| /ɔ/ | `ipa_vowel_open_o` | 654 / 1081 / 2564 | adult-male reference table |
| /o/ | `ipa_vowel_o` | 523 / 1182 / 2390 | adult-male reference table |
| /ʊ/ | `ipa_vowel_upsilon` | 426 / 1376 / 2364 | adult-male reference table |
| /u/ | `ipa_vowel_u` | 353 / 1373 / 2321 | adult-male reference table |
| /ʌ/ | `ipa_vowel_wedge` | 638 / 1455 / 2539 | adult-male reference table |
| /ə/ | `ipa_vowel_schwa` | 500 / 1500 / 2500 | explicit design estimate |
| /ɝ/ | `ipa_vowel_rhotic_schwa` | 523 / 1457 / 1686 | adult-male reference table; rhotic approximation |

The 12 English-category F1–F3 sets are transcribed from adult-male means in
the American-English vowel table attributed to Assmann and Katz (2000),
reproduced in Katz (2013), Table 12-1. The accessible table does not establish
the underlying token context or provide raw speaker-level values, so the
catalog does not claim either. `/ə/` is an estimated neutral-vowel target,
not a cohort mean. `/ɝ/` uses three static resonators and is an approximation;
it does not model the full time-varying rhotic vocal tract. This is a compact
reference set, not complete language, dialect, age, sex, or individual-speaker
coverage.

The existing five Japanese preset IDs and dedicated constructors remain
unchanged. The IPA settings are not aliases for those presets. Both the legacy
five and the 13 new entries advertise the existing NoteField-frequency Pitch
Curve path. Curves change glottal F0 only; vowel formant centers remain static.
No diphthong or phoneme-sequence authoring was added.

The CLI catalog reports 128 GM instruments, 47 percussion, 26 Source Presets,
and 14 effects (215 total). `presets info source:<id> --json` includes the IPA
symbol, center frequencies, shared design bandwidths/gains, excitation
amplitude, and reference/data-basis strings. Preset preview renders every new
source entry through the existing mono preview path. The public
[`ipa-vowel-catalog` example](../examples/authoring/ipa_vowel_catalog_comparison.json)
puts six new vowels at F0 220 Hz, keeps them available as Graph outputs, and
mixes them into a short stereo comparison. It validates and renders under the
standard Resource Profile.

## Measurement

`benchmarks/mp9a/measure_ipa.py` produced 117 half-second renders: each of 13
presets at 44.1/48/96 kHz and F0 80/220/880 Hz. The script records PCM24 sample
peak, whole-file RMS, full-scale sample count, and WAV SHA-256. All 117 cases
had zero full-scale samples. Across the matrix, peak ranged from -33.22 to
-4.83 dBFS and RMS from -41.90 to -11.46 dBFS; the highest peak and RMS
occurred at 96 kHz / F0 220 Hz. For each preset at 48 kHz / 220 Hz, a second
render matched SHA-256. Raw results are in
[`measurements.csv`](../benchmarks/mp9a/measurements.csv).

For spectral inspection, each preset was rendered for one second at 48 kHz /
F0 80 Hz. `functone analyze --spectral --fft-size 16384 --fft-hop 8192
--spectrum-bins` was used; `spectral.csv` records the strongest bin within
±100 Hz of each configured center. For example, `/i/` centers 300/2345/3003 Hz
had local bins at 319.34/2320.31/3041.02 Hz; `/ɝ/` centers 523/1457/1686 Hz
had bins at 480.47/1441.41/1599.61 Hz. This is a harmonic-bin consistency
check, not formant estimation: bin spacing was about 2.93 Hz, while 80 Hz
harmonic spacing and resonator bandwidth influence which bin is strongest.
At higher F0, fewer harmonics sample a resonance and a measured spectral peak
is less direct evidence of its center. No automatic test claims natural
sound or reliably identified vowels.

The six-vowel Project example validated and rendered as 48 kHz stereo PCM24,
48,000 frames (1 s), standard profile. After the final example mix coefficients
were set to 0.30/0.25/0.20 per side, its output had sample peak -17.33 dBFS,
RMS -25.41 dBFS, zero full-scale samples, L/R correlation 0.9664, and SHA-256
`35204537ee9e43609a59f4775689eda4976f8cded6285e27c58aca196fd88efd`; a
second full render matched. The Schwa preset preview rendered 12,000 mono PCM24
frames with SHA-256
`7389295fc305159713f128b732c0a2f394c535832371af6a41fded7173609d68`.
Preview and Project WAVs were kept outside the repository.

## Verification status

DSP source dispatch and catalog tests passed, including finite/non-silent
rendering at the three rates and F0 values, fixed-Control equality, and the
legacy static vowel test. CLI tests checked preset information data, catalog
enumeration, Project preflight examples, Source Preset graph rendering, IPA
Source Presets under Pitch Curve, and deterministic Exact Range output. Full
workspace tests, strict Clippy, cross-target builds, canonical hash regressions,
and Nix checks are listed in the final MP9a report.

References:

- The accessible [UT Dallas acoustic phonetics slides](https://labs.utdallas.edu/speech-production-lab/files/2021/06/phonetics-acoustic-phonetics.pdf#page=31)
  reproduce Katz (2013), Table 12-1, and label its American-English vowel
  material “Assmann & Katz (2000).” The underlying article metadata and raw
  values are not inferred from that slide.
- Hillenbrand et al. (1995) provides context on American-English vowel
  variability and formant contours, but is not claimed as the raw source for
  the table values above: [JASA 97(5), 3099–3111](https://pubs.aip.org/asa/jasa/article-abstract/97/5/3099/847219/Acoustic-characteristics-of-American-English?redirectedFrom=PDF).
