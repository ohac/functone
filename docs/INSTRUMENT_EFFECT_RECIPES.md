# Instrument Effect Recipes

These seven small Project v1 examples are editable starting points for
post-render instrument processing. They separate the GM/FormantSynth source
from its downstream graph. The `dry` and `audio` outputs refer to the same
Sequence Renderer performance; the processed path does not alter the source
model. GM `model_version: 2` is explicit for the improved guitar/bass models,
while Electric Piano uses its existing version 1 behavior.

The examples use 48 kHz, 112 BPM, PCM24 output, and the `standard` Resource
Profile. Each has sixteen or fewer notes, runs in a few seconds, and has a
repeatable generator at
[`benchmarks/mp10d/create_recipe_projects.py`](../benchmarks/mp10d/create_recipe_projects.py).
The generated Project JSON is the copy-and-edit starting point; rerunning the
generator overwrites all seven JSON files. Change the generator when a change
should be shared by regenerated examples; change an individual JSON when
keeping a local variation. WAV output is intentionally not checked in.

## Recipes

| ID | Source and use | EQ, in order | Compressor | Reverb and channels |
|---|---|---|---|---|
| `warm_jazz_guitar` | GM 27 v2, warm jazz comping/arpeggio | HPF 70 Hz; peak 300 Hz, Q 0.8, −2 dB; high shelf 4 kHz, −2 dB | 2.5:1; −24 dBFS; 20 ms / 960 frames attack; 120 ms / 5760 frames release; +1 dB makeup | Room: decay 0.9 s, damping 0.55, size 0.25, wet mix 0.15, width 0.65, predelay 8 ms, early mix 0.35; 48,000-frame (1 s) pad. Mono source/dry, Stereo processed. |
| `clean_electric_guitar` | GM 28 v2, clean melodic line | HPF 80 Hz; peak 3.2 kHz, Q 0.9, +1.5 dB | 2.3:1; −24 dBFS; 12 ms / 576 frames; 90 ms / 4320 frames; +0.8 dB | Chamber: 1.3 s, damping 0.42, size 0.50, mix 0.18, width 0.85, predelay 12 ms, early mix 0.35; 48,000-frame (1 s) pad. Mono to Stereo. |
| `funk_guitar` | GM 29 v2, short syncopated muted-guitar figure | HPF 100 Hz; peak 2.5 kHz, Q 0.9, +1.5 dB | 3:1; −29 dBFS; 5 ms / 240 frames; 70 ms / 3360 frames; +1 dB | Room: 0.7 s, damping 0.55, size 0.25, mix 0.10, width 0.55, predelay 5 ms, early mix 0.45; 36,000-frame (0.75 s) pad. Mono to Stereo. |
| `acoustic_guitar` | GM 25 v2, lightly picked arpeggio | HPF 70 Hz; low shelf 180 Hz, −1.5 dB; peak 2.5 kHz, Q 0.9, +1 dB | 1.6:1; −27 dBFS; 30 ms / 1440 frames; 180 ms / 8640 frames; +0.5 dB | Room: 0.7 s, damping 0.55, size 0.25, mix 0.12, width 0.70, predelay 6 ms, early mix 0.45; 48,000-frame (1 s) pad. Mono to Stereo. |
| `jazz_bass` | GM 34 v2, mono walking/eighth-note bass line | HPF 32 Hz; peak 100 Hz, Q 0.8, +1.5 dB; LPF 5 kHz | 2.5:1; −26 dBFS; 25 ms / 1200 frames; 120 ms / 5760 frames; +0.8 dB | No reverb and no stereo conversion. Mono in/out. |
| `electric_piano` | GM 5 v1, compact chord progression | HPF 45 Hz; peak 1.8 kHz, Q 0.8, +1.5 dB; high shelf 6 kHz, −1 dB | 2:1; −24 dBFS; 18 ms / 864 frames; 150 ms / 7200 frames; +0.5 dB | Room: 0.8 s, damping 0.50, size 0.30, mix 0.16, width 0.75, predelay 10 ms, early mix 0.35; 48,000-frame (1 s) pad. Mono to Stereo. |
| `vocal` | FormantSynth with the static IPA `/ɑ/` formant target, matching the `ipa_vowel_script_a` centers; not a sung word/lyric model | HPF 80 Hz; peak 3 kHz, Q 0.9, +1 dB | 2.5:1; −38 dBFS; 12 ms / 576 frames; 100 ms / 4800 frames; +1 dB | Chamber: 1.3 s, damping 0.42, size 0.50, mix 0.17, width 0.75, predelay 12 ms, early mix 0.35; 72,000-frame (1.5 s) pad. Mono to Stereo. |

Compressor times are converted at the examples' 48 kHz sample rate. The
threshold is tied to the level reaching the compressor after EQ. Adjust it
from measured Node Output statistics and the intended dynamics. Makeup gain
is modest and does not replace setting a useful threshold. The measured
compressor input and output taps are included in the benchmark CSV so that
compression is observable rather than inferred from the final mix.

The Vocal example uses one FormantSynth with IPA `/ɑ/` reference centers
754/1214/2468 Hz, bandwidths 80/120/180 Hz, and relative amplitudes
1/0.55/0.25. Its Note amplitude and FormantSynth amplitude binding are both
set to 0.03 for this fixture's headroom. The centers are catalog reference
values; this short example does not model consonants, lyrics, or coarticulation.

The stereo FDN accepts Mono or Stereo, always outputs Stereo, and preserves
the input extent. In these projects, `audio_pad` is immediately before the
FDN so its wet tail has frames to render. The dry output stays Mono; Bass is
Mono on both paths. Move or remove the pad only when the shorter extent is
intended. EQ gains, threshold, makeup and reverb mix are initial values, not
matched loudness targets. Change them for the instrument's role, source level,
arrangement density, and available headroom. No limiter or fixed effect is
embedded into the GM model.

## Re-run and measure

From the repository root, use the native Release CLI. The harness validates
all projects with `standard`, renders dry and processed outputs twice, uses
Node Output taps for every top-level node, runs WAV
analysis, and verifies render hashes. It writes the compact result table to
`benchmarks/mp10d/recipe_measurements.csv`; temporary WAVs are created under
the system temporary directory and removed at exit.

```sh
python3 benchmarks/mp10d/create_recipe_projects.py
functone validate examples/authoring/instrument_effect_recipes/warm_jazz_guitar.json --profile standard --json
python3 benchmarks/mp10d/run_recipes.py --binary target/release/functone
```

The CSV records PCM peak/RMS, crest factor, PCM full-scale count, stereo
correlation, Side/Mid RMS ratio, repeat hashes, and Node Output's Q4.28
internal peak / PCM out-of-range counts. Node Output does not expose a direct
Q4.28 endpoint counter, but every rendered Node's reported peak magnitude is
below 0.80 while the Q4.28 i32 rail is magnitude 8, proving zero endpoint
samples for these fixtures. Reverb rows compare RMS over the first and second
half of the explicit pad.

These measurements document these fixtures only; they do not rank timbral
quality or establish universally suitable settings.

See [`GM_INSTRUMENT_GUIDE.md`](GM_INSTRUMENT_GUIDE.md) for source-model
measurements and the [AI Authoring Guide](AI_AUTHORING_GUIDE.md) for general
project workflow.
