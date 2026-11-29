# Analysis DSP (M4.5)

This document records the M4.5 analysis contracts. Analysis is offline and
portable: `functone-dsp` consumes immutable `PositionedAudio` values and has no
filesystem, network, clock, or entropy access. Analysis outputs are shared
immutable tagged values, not log text or generic tensors.

## Typed analysis values and graph behavior

The graph has `Analysis(AnalysisKind)` ports alongside Audio and Control.
Kinds identify Statistics, Waveform, Spectrum, Spectrogram, NoiseFloor,
DynamicRange, Loudness, and PeakNormalization data. A connection to an
analysis port with a different kind is rejected. Analysis values are stored
behind `Arc`, hashed as render inputs, included in process-local cache entries,
and returned as ordinary requested render outputs. An explicit
Analysis-to-Control operation is the only conversion path.

Graph operations may return multiple differently typed outputs. The M4.5
peak-normalization operation returns both normalized Audio and a structured
normalization record. Cache entries represent the complete node output bundle;
all declared outputs are generated once per node execution. Pure calculations
use the existing same-process runtime-identity cache policy. No approximate
comparison participates in cache identity.

## Statistics and levels

An optional absolute `FrameRange [start,end)` is intersected with the
PositionedAudio range. With no explicit range the audio range is used. Samples
outside the actual audio are never implicitly counted as silence. Empty
intersection is distinct from a nonempty silent range: counts are zero and
undefined fields are tagged `None`/Unavailable for empty data; silence has
valid zero-valued raw/linear statistics and a tagged negative-infinity dBFS
level. Peak ties select the earliest absolute frame.

Exact peak statistics use widened integers and report raw minimum/maximum,
unsigned maximum absolute Q4.28 magnitude, peak frame, count above nominal
±1.0 PCM full scale, and counts equal to the representational i32 endpoints.
`above_full_scale` is strict (`abs(raw) > 2^28`); exactly ±1.0 is not above
full scale. Endpoint counts mean a sample equals `i32::MIN` or `i32::MAX` and
do not prove prior arithmetic saturation. PCM16/24 saturation need is a
separate per-format predicate based on whether nearest-even quantization
requires clamping to that format's signed endpoints. A statistic cannot infer
whether an earlier operation clipped.

Pure level statistics report normalized linear peak, RMS and DC/mean values,
and dBFS. Normalized linear magnitude is raw Q4.28 divided by 2^28; dBFS is
`20 log10(magnitude)`, with zero represented as `NegativeInfinity`, not a
finite Control value. Empty ranges use an unavailable tag. RMS accumulation
uses `u128` sum of squares, safe for every representable i32 sample; division
and square root are f64 and classify the aggregate as Pure. Statistics are
per channel.

## Waveform reduction

Waveform reduction divides the selected actual intersection into consecutive
bins of a caller-specified positive frame count. Each bin stores its absolute
half-open source range and exact raw Q4.28 min/max for a chosen channel. The
last bin may be shorter. No image rendering or multiresolution cache is part
of M4.5.

## Spectrum and spectrogram

Spectrum uses RustFFT with f64 arithmetic, FFT size `N >= 2`, and no
power-of-two requirement. Windows are Rectangular or periodic Hann
`w[n]=0.5-0.5 cos(2πn/N)`. Analysis begins at the selected range start; frames
not present in the selected range are zero-padded and samples beyond that
range are never read. Spectrum accepts at most N selected frames. A
Spectrogram emits windows beginning at range start and then every positive
Hop Size while the start is before range end; the final window is zero-padded.
Empty ranges yield zero time windows.

The one-sided linear-amplitude bins are `N/2+1`, indexed by `k`, with
frequency `k * sample_rate / N`. Magnitude is `abs(FFT[k])/sum(w[n])`,
multiplied by two except DC and, for even N, Nyquist. For odd N all positive
frequency bins are doubled. This corrects for the window coherent gain and
uses normalized Q4.28 amplitude 1.0 as 0 dBFS. The same rule applies to
zero-padded frames: the denominator remains the sum of the complete N-point
window, not the count of nonzero source samples. dB conversion is left to
callers. STFT frame coordinates identify window starts; center is start plus
`floor(N/2)` frames.

Arrays are immutable and channel-major; Spectrogram order within each channel
is time-window then frequency-bin. FFT plans and window coefficients are
reused per request by size/window, rather than regenerated for each channel
or frame. Limits are 65,536 FFT points, 65,536 spectrogram windows, 64
channels, and 4,194,304 output f64 values per result. Every dimension and
product is checked before allocation; over-limit requests return an error
without truncation or reduced resolution.

FFT/STFT are Pure. The implementation uses RustFFT's portable f64 algorithm
and does not enable architecture-specific SIMD features in this crate. The
cache still includes the existing process-local runtime identity for Pure
nodes; cross-process Pure cache portability is not claimed. Numerical tests
use tolerances, never cache-key equality.

## Noise floor and dynamic range estimates

These are descriptive, per-channel signal-level heuristics, not calibrated
acoustic noise measurements. For each consecutive one-second block (the last
partial block is included), absolute normalized sample magnitudes are sorted.
The noise-floor estimate is the nearest-rank 10th percentile; dynamic range
is the nearest-rank 95th percentile divided by the 10th percentile, reported
as a linear ratio and dB. A zero linear percentile is finite zero; its dBFS
equivalent is tagged NegativeInfinity, and the ratio/dB range is Unavailable
when the denominator is zero. Each result is attached to its
absolute block range. No single whole-program number is inferred from these
curves. Short blocks and nonstationary content can make the heuristic
misleading; callers should use an explicitly scoped segment and interpret the
method as an amplitude-distribution descriptor, not a psychoacoustic or
spectral noise-floor meter.

## Loudness

Loudness accepts an explicit channel layout: Mono or Stereo, with exactly one
or two channels respectively. There is no guessed speaker mapping, surround
layout, or implicit LFE handling. Both supported layouts use weight 1.0 per
channel. Input is passed through the BS.1770 K-weighting cascade: an RBJ high
shelf at 1681.974450955533 Hz, +3.999843853973347 dB, slope 1 (Q-equivalent
0.7071752369554196), followed by an RBJ high-pass at 38.13547087602444 Hz,
Q 0.5003270373238773. The coefficients are recomputed for the declared sample
rate by the bilinear RBJ equations; filter histories start at zero for each
channel and selected range. Filtered window
mean-square energies are combined as `-0.691 + 10 log10(sum(weight * energy))`
LKFS/LUFS. Momentary uses a 400 ms rectangular window; Short-term uses 3 s.
Both produce 100 ms updates and only complete windows are emitted. Duration-to-
frame conversion uses nearest-even integer rounding. Integrated
uses 400 ms blocks with 75% overlap (100 ms hop), discards an incomplete tail,
applies the −70 LKFS absolute gate, then a relative gate 10 LU below the
absolute-gated loudness. Loudness Range uses 3 s blocks updated every 100 ms,
the −70 LUFS absolute and −20 LU relative gates, then the 10th-to-95th
percentile range of gated levels using nearest-rank percentiles. With fewer
than two gated values LRA is unavailable. Filter state starts at zero at the
selected range start; this is a range-local analysis. The result separately
flags Loudness Range as not stable until the analyzed span reaches 60 seconds,
following EBU meter guidance; a short-scope numeric estimate may still be
returned and must be interpreted cautiously.

Measured silence/underflow is a tagged `NegativeInfinity`; absent measurements
are `Unavailable`. Integrated Loudness, Loudness Range and True Peak are
distinct fields. True Peak is tagged `NotMeasured` in M4.5; there is no
oversampled/inter-sample peak claim. The equations follow ITU-R BS.1770-5
(November 2023) and the EBU Mode window/gating and LRA procedures in EBU Tech
3341 v4 and Tech 3342 v4 (November 2023), summarized here for implementation.
This implementation is not claimed to be fully EBU R128 compliant: supported
channel layouts, full normative test corpus/tolerances, meter lifecycle, and
True Peak measurement are outside scope. Program loudness is also not a
reliable subjective loudness estimate for pure tones.

## Peak normalization

Peak normalization is explicit, global across all channels, and uses the
integer peak magnitude as its denominator. The target is a positive Q4.28
sample magnitude; one nearest-even `i128` rational scaling per sample is
performed and then Q4.28 saturation is applied. Empty and all-silent input
are unchanged. The node preserves sample rate context, start, channels, and
length. It returns Audio plus a normalization record containing the source
peak and exact rational scale. This operation is Exact under the Q4.28
arithmetic contract; it is never applied implicitly.

## References

- ITU-R, *Recommendation BS.1770-5: Algorithms to measure audio programme
  loudness and true-peak audio level* (November 2023),
  <https://www.itu.int/rec/R-REC-BS.1770-5-202311-I/en>.
- EBU Tech 3341 v4, *EBU Mode metering*, November 2023,
  <https://tech.ebu.ch/publications/tech3341>.
- EBU Tech 3342 v4, *Loudness Range*, November 2023,
  <https://tech.ebu.ch/publications/tech3342>.
