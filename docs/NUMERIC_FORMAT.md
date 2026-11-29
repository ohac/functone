# Numeric format

## Internal samples

`Sample` stores signed Q4.28 in `i32`: 28 fractional bits and four integer
bits including sign. Zero is silence; +1.0 is 268435456 and -1.0 is
-268435456. The representable interval is [-8, 8), providing about 18.06 dB
of headroom above the PCM full-scale reference. Values above ±1 are valid.

## Arithmetic

Quantization uses round to nearest, ties to even for positive and negative
values. Results outside `i32` saturate. Operations use widened intermediates;
wraparound and debug/release-dependent overflow are forbidden. Division by
zero returns an explicit error. PCM full-scale clipping is distinct from
internal Q4.28 saturation. DSP may use f64/i64/i128 internally. Multi-input
accumulation must retain wide precision and quantize/saturate once at its
defined output boundary; a mix implementation is deferred beyond M1.

## PCM conversion

PCM16 to Q4.28 shifts left 13 bits; PCM24 shifts left 5 bits. The inverse
conversion rounds ties-to-even and saturates to the destination PCM range.
No implicit normalization, dithering, channel conversion, or resampling is
performed. M1 WAV supports signed integer PCM16 and PCM24.

## Mix matrix (M2)

Each Q4.28 input sample is multiplied by its Q4.28 coefficient without
intermediate rounding or saturation. All products for one output sample are
summed in i128; the sum is divided by 2^28 once using ties-to-even, then
saturated to i32. Matrix columns follow ordered input ports and their channel
order; rows are output channels.

## Diff statistics (M3)

Errors are signed `i64` differences in raw Q4.28 units. Maximum absolute
error is reported in those same integer units. RMS is the square root of the
mean squared raw-unit error, expressed in Q4.28 integer units as `f64`; the
sum of squares uses `u128`. Null output is A-B and saturates to Q4.28 only
when converted to `AudioBuffer`.
