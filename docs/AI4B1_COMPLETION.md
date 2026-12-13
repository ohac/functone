# AI4b.1 — FFT & Band Energy Completion

AI4b.1 adds optional frequency-domain analysis to the native `functone analyze`
command. It extends Analysis Report v1 only when `--spectral` is present; the
time-domain-only report and its calculations remain unchanged. This completes
AI4b.1 only. AI4b.2, AI4b.3, AI4c, AI4d, AI4 overall, AI5 and AI6 remain
planned.

## Implementation and CLI

The portable `functone-analysis::spectral` module consumes decoded planar
Q4.28 samples. It has no file access or JSON code. It uses the existing
Workspace `rustfft` 6.4 dependency with f64 FFT calculations. The CLI enables
the `time-domain` and `spectral` features and leaves `matching-pursuit`
disabled. The analysis crate's default feature contract is unchanged.

```sh
functone analyze FILE --spectral --json
functone analyze FILE --spectral --fft-size 16384 --fft-hop 8192 --json
functone analyze FILE --range 8s:12s --spectral --json
functone analyze FILE --range 8s:12s --window 0.1s --spectral --json
functone analyze FILE --spectral --spectrum-bins --json
```

FFT-specific options require `--spectral`. `--window` still requests the
AI4a non-overlapping time-domain envelope. With both options, envelope
windows and the average Spectrum are computed independently; Spectrum covers
the entire selected `--range`. Per-window Spectrum is deferred to AI4b.2.
Full bin arrays are omitted unless `--spectrum-bins` is requested. JSON failure
reports retain the existing diagnostic envelope and include `spectral: null`
when spectral analysis was requested but could not be completed.

## Numeric contract

FFT size is a power of two from 256 through 32,768; default 4096. Hop is from
FFT-size/4 through FFT size; default FFT-size/2. The analysis applies the
periodic Hann `0.5 - 0.5*cos(2*pi*n/M)`, no detrending and no DC removal. For
full FFT windows, `M` is FFT size. Only complete windows beginning at the
selected Range start and advancing by Hop are used. An incomplete final tail
is omitted and reported. A non-empty Range shorter than the FFT uses a
periodic Hann over the observed frames, zero-pads to FFT size and normalizes
by the observed window's coefficient-square sum. A one-frame Range uses a
unit coefficient to avoid zero normalization. Empty Range has zero FFT
windows and undefined (`null`) power, rather than a measured zero Spectrum.
Padding does not add frequency information.

The f64 forward FFT is unnormalized. One-sided bin power is
`c[k]*abs(X[k])^2/(fft_size*sum(window^2))`; `c` is one at DC and Nyquist and
two elsewhere. Bin power is neither PSD nor amplitude spectrum. Window
Spectra are averaged per Bin in linear Power. Each channel is transformed
separately; the aggregate Spectrum is the arithmetic mean of per-channel
Power, not a mono downmix. `total_power` is the sum of one-sided bins, and
`power_dbfs` is `10*log10(power)` with zero represented as null. Windowed
Spectral Power need not equal the AI4a time-domain RMS square because the
window coverage, Hann weighting and overlap differ.

Band membership uses exact rational comparisons of bin-center frequency to
half-open boundaries: below 20 Hz, 20–60 Hz, 60–250 Hz, 250–500 Hz,
500–2000 Hz, 2000–4000 Hz, 4000–6000 Hz, 6000–20000 Hz, and above 20000 Hz.
Nyquist is assigned once. Reports provide nominal bounds, the lowest/highest
represented bin centers, bin count and `full`, `partial` or `unavailable`
coverage. Bands without represented bins or above Nyquist have null power;
measured zero is distinct. Power ratios divide by aggregate total power and
are null when that total is zero. Fixed bands are an authoring aid, not
standard perceptual bands.

Peaks are positive-power local maxima from the average Spectrum; DC is
reported as a component/band and excluded from tonal peak candidates. An
equal-power local plateau is represented by its lowest Bin. Nyquist may be a
peak. Peaks sort by descending Power, ties by ascending Bin; default limit is
10 and maximum is 64. Frequencies are Bin centers and do not identify notes,
fundamentals or instruments. Bin spacing (`sample_rate / fft_size`) is not a
guarantee of frequency resolution.

## Resource bounds and reproducibility

AI4a limits continue to apply: 64 MiB WAV input, up to 64 channels and
16,000,000 aggregate decoded channel-frames. Spectral analysis additionally
caps FFT size at 32,768, FFT windows at 16,384, the work estimate at
250,000,000 units, peak count at 64 and explicitly returned overall plus
per-channel Bin values at 65,536. Work is estimated as
`channel_count * fft_window_count * fft_size * log2(fft_size)`. This is a
bounded work proxy, not a count of actual instructions or a memory estimate.
Requests over limits fail before decoded audio/FFT allocation when the WAV
header and options suffice to determine the bound. No FFT size reduction,
Hop expansion, Channel dropping, Bin truncation or resampling is performed.

Within one analysis call, the FFT plan, complex working array, scratch array,
Hann coefficients and per-channel accumulators are reused. The algorithm
retains accumulated per-Bin values, not every window Spectrum. Same binary,
input and options produced byte-identical reports in repeated CLI runs.
f64 backends may differ slightly across architectures; byte-identical JSON
across Native/WASI/WASM is not promised. Peak ordering for extremely close
floating-point powers can therefore be backend-sensitive.

## Verification

The spectral Unit Tests cover constant/DC and bin-centered sine power,
off-bin tones, multiple-window linear averaging, Nyquist scaling, stereo
channel averaging, integer band boundaries, Nyquist coverage, plateau peak
ordering, selected-range isolation, short/one-frame/empty Ranges, padding and
tail accounting, repeated results, full-bin opt-in, and window/work/bin
resource boundaries. CLI integration covers PCM16 and PCM24, Range plus
time-domain Window plus Spectral mode, full-bin output, deterministic JSON,
the opt-in compatibility path, empty Range, unsupported encoding and input
immutability.

Release WAVs generated during verification all matched their established
SHA-256 values:

| Input | Frames | SHA-256 | Render observation |
|---|---:|---|---:|
| 32-bar Jazz, `large` profile | 3,072,000 | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | 10.596 s |
| Afterglow | 1,562,034 | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | 3.681 s |
| Frequency of Blue | 1,536,000 | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | 1.255 s |
| Frequency preview 8–12 s | 192,000 | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | 0.171 s |

The Jazz fixture exceeds the existing `standard` voice-node-frame ceiling by
27,200 and was therefore rendered with its established `large` profile. The
failed standard-profile Preflight generated no WAV. Resource ceilings were
not modified.

Spectral observations below use the Release CLI directly, a single run per
case. Process startup is included; Nix launcher time and RSS were not measured.
They are observations, not benchmarks. All WAVs were 48 kHz stereo PCM24.

| Case | FFT/Hop | Windows | Total Power | JSON bytes | Analyze time |
|---|---:|---:|---:|---:|---:|
| Jazz, full | 4096/2048 | 1,499 | 0.0002363134 | 12,920 | 0.190 s |
| Afterglow, full | 4096/2048 | 761 | 0.0002168174 | 15,374 | 0.100 s |
| Frequency of Blue, full | 4096/2048 | 749 | 0.0008602419 | 14,131 | 0.096 s |
| Frequency of Blue, full | 16384/8192 | 186 | 0.0008631325 | 14,294 | 0.105 s |
| Full WAV, 8–12 s | 4096/2048 | 92 | 0.0010759502 | 12,941 | 0.042 s |
| Frequency of Blue, all Bins | 4096/2048 | 749 | 0.0008602419 | 93,464 | 0.107 s |
| Frequency preview as its own WAV | 4096/2048 | 92 | 0.0010758819 | 12,925 | 0.014 s |
| Frequency of Blue, time-domain only | — | — | — | 3,779 | 0.080 s |

The 8–12 s full-WAV selection and standalone four-second Preview both contain
92 default FFT windows but are separate WAV signals; their total Power and
band ratios differ slightly because Preview effect history starts at its own
boundary. The 4096 and 16384 runs also differ in windows and Bin centers, so
their peak frequencies and band ratios are not directly interchangeable.
For the 4096 Frequency run, the largest reported bin centers were 199.22,
128.91, 175.78, 527.34 and 621.09 Hz. No musical or listening conclusion is
implied by these values.

Full `spectrum-bins` JSON added about 79 KiB over the compact Frequency
report. The CLI Capability and help output now describe opt-in spectral
analysis. `AI4b.2` can build on the typed Spectrum result, but should decide
its temporal-window source/aggregation contract separately. AI4b.1 does not
provide Spectrograms, spectral descriptors, loudness/True Peak, Stems,
Streaming WAV access, persistent analysis caching or automatic interpretation.
AI4c still uses DAG Audio Outputs without imposing Tracks and does not promise
Stem reconstruction across nonlinear effects and quantization. M5.1 deferrals
remain unchanged.
