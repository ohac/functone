# MP9a IPA vowel measurements

`measure_ipa.py` uses the Native Release CLI and Python standard library only.
It renders all 13 `ipa_vowel_*` presets at 44.1, 48, and 96 kHz and F0 80,
220, and 880 Hz, for 0.5 seconds per case. Each 48 kHz / 220 Hz case is
rendered twice and SHA-256 is checked. It also renders each preset for one
second at 48 kHz / 80 Hz, runs the CLI spectral analyzer with a 16,384-frame
Hann FFT and 8,192-frame hop, and records the strongest bin within 100 Hz of
each configured F1–F3 center.

Reproduce from the repository root after a Native Release build:

```sh
nix develop -c cargo build --release --locked -p functone-cli
python3 benchmarks/mp9a/measure_ipa.py \
  --cli target/release/functone \
  --output /tmp/mp9a-measurements.csv \
  --spectral-output /tmp/mp9a-spectral.csv
```

The committed CSVs were produced with the Native Release CLI from the MP9a
working tree. Time-domain records include sample peak, whole-file RMS,
full-scale sample count, and WAV SHA-256. The spectral CSV uses local maxima
from a harmonic source; it is a consistency check, not an LPC formant fit or a
claim of perceptual vowel identification. F0/harmonic spacing, analysis
window, resonator bandwidth, and the FormantSynth source/filter model limit
how precisely output peaks identify configured centers. No WAV is committed.
