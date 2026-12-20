//! 8-line Feedback Delay Network (FDN) algorithmic reverb effect.
//!
//! Uses 8 mutually-coprime (prime) delay lines coupled by a normalized 8×8
//! orthogonal Walsh-Hadamard feedback matrix (`H_8 / sqrt(8)`), with a passive
//! one-pole low-pass damping filter and T60-calibrated feedback gain in every
//! delay line.
//!
//! # Tuning and formulas
//!
//! - **Reference delay lengths at 48 kHz** (all prime, ~24.7 ms to ~71.9 ms):
//!   `[1187, 1381, 1607, 1871, 2179, 2539, 2957, 3449]` frames.
//! - **Size scaling (`size` in `[0.0, 1.0]`)**:
//!   `size_scale = 0.25 + 1.25 * size` (spanning `0.25x` small rooms up to
//!   `1.5x` large halls). Each line length is
//!   `delay_i = max(1, round(base_i * (sample_rate / 48_000) * size_scale))`.
//! - **Per-line T60 feedback gain (`decay_seconds > 0`)**:
//!   For line `i` with delay time `d_i = delay_i / sample_rate` seconds,
//!   `g_i = 10^(-3 * d_i / decay_seconds)`, yielding `-60 dB` attenuation over
//!   `decay_seconds` regardless of individual line length.
//! - **Per-line damping (`damping` in `[0.0, 1.0)`)**:
//!   One-pole low-pass `s_i[n] = (1 - damping) * x_i[n] + damping * s_i[n - 1]`.

use functone_core::{AudioBuffer, Sample, SampleRate};

const NUM_LINES: usize = 8;
const REFERENCE_SAMPLE_RATE: f64 = 48_000.0;
/// 8 prime reference delay lengths at 48 kHz (~24.7 ms to ~71.9 ms).
const BASE_DELAYS_48000: [usize; NUM_LINES] = [1187, 1381, 1607, 1871, 2179, 2539, 2957, 3449];
/// Minimum room-size delay multiplier at `size = 0.0`.
const SIZE_SCALE_MIN: f64 = 0.25;
/// Additional room-size delay multiplier range across `size in [0.0, 1.0]` (`0.25..=1.50`).
const SIZE_SCALE_SPAN: f64 = 1.25;
/// Normalization factor `1 / sqrt(8)` for the orthogonal 8×8 Hadamard matrix
/// and unit-norm input/output vectors.
const INV_SQRT_8: f64 = core::f64::consts::FRAC_1_SQRT_2 * 0.5;

/// Parameters for a multichannel 8-line Hadamard Feedback Delay Network reverb.
///
/// Each channel is processed independently with no cross-channel crosstalk.
/// Output frame count matches `input.frame_count()` (reverb tails beyond the
/// input buffer are truncated, matching [`crate::reverb`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FdnReverbSpec {
    /// Target `-60 dB` reverberation time (`T60`) in seconds (finite, `> 0.0`).
    /// Per-line feedback gain is `g_i = 10^(-3 * delay_i / decay_seconds)`.
    pub decay_seconds: f64,
    /// Per-line one-pole low-pass damping coefficient in `[0.0, 1.0)`.
    /// Larger values attenuate high frequencies more rapidly.
    pub damping: f64,
    /// Room size in `[0.0, 1.0]`, scaling all delay lengths by
    /// `0.25 + 1.25 * size`.
    pub size: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`dry * (1.0 - mix) + wet * mix`).
    pub mix: f64,
    /// Explicit sample rate used to scale reference delay lengths and compute
    /// per-line T60 feedback gains.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FdnReverbError {
    InvalidDecay,
    InvalidDamping,
    InvalidSize,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for FdnReverbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for FdnReverbError {}

struct DelayLine {
    buffer: Vec<f64>,
    index: usize,
    lp_state: f64,
    gain: f64,
}

impl DelayLine {
    fn new(len: usize, gain: f64) -> Result<Self, FdnReverbError> {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(len)
            .map_err(|_| FdnReverbError::Allocation)?;
        buffer.resize(len, 0.0_f64);
        Ok(Self {
            buffer,
            index: 0,
            lp_state: 0.0,
            gain,
        })
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
        self.lp_state = 0.0;
    }

    fn read_damped(&mut self, damp_in: f64, damp_fb: f64) -> f64 {
        let delayed = self.buffer[self.index];
        self.lp_state = damp_in * delayed + damp_fb * self.lp_state;
        self.lp_state * self.gain
    }

    fn write_and_advance(&mut self, value: f64) {
        self.buffer[self.index] = value;
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
    }
}

/// Applies the normalized orthogonal 8×8 Walsh-Hadamard transform (`H_8 / sqrt(8)`)
/// in place using 3 butterfly stages.
fn hadamard8_normalized(v: &mut [f64; NUM_LINES]) {
    // Stage 1: stride 1.
    for pair in v.chunks_exact_mut(2) {
        let a = pair[0];
        let b = pair[1];
        pair[0] = a + b;
        pair[1] = a - b;
    }
    // Stage 2: stride 2.
    for block in v.chunks_exact_mut(4) {
        for i in 0..2 {
            let a = block[i];
            let b = block[i + 2];
            block[i] = a + b;
            block[i + 2] = a - b;
        }
    }
    // Stage 3: stride 4 + orthogonal normalization.
    for i in 0..4 {
        let a = v[i];
        let b = v[i + 4];
        v[i] = (a + b) * INV_SQRT_8;
        v[i + 4] = (a - b) * INV_SQRT_8;
    }
}

/// Applies an 8-line Hadamard Feedback Delay Network reverb independently to
/// every channel of `input`.
///
/// Output channel count and frame count match `input` (callers that need tails
/// beyond the dry signal should pad `input` with silence). Floating-point
/// matrix mixing, delay-line filtering, and dry/wet blending classify this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn fdn_reverb(input: &AudioBuffer, spec: FdnReverbSpec) -> Result<AudioBuffer, FdnReverbError> {
    if !spec.decay_seconds.is_finite() || spec.decay_seconds <= 0.0 {
        return Err(FdnReverbError::InvalidDecay);
    }
    if !spec.damping.is_finite() || !(0.0..1.0).contains(&spec.damping) {
        return Err(FdnReverbError::InvalidDamping);
    }
    if !spec.size.is_finite() || !(0.0..=1.0).contains(&spec.size) {
        return Err(FdnReverbError::InvalidSize);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(FdnReverbError::InvalidMix);
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| FdnReverbError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let size_scale = SIZE_SCALE_MIN + SIZE_SCALE_SPAN * spec.size;
    let rate_scale = rate / REFERENCE_SAMPLE_RATE;

    let mut lines = Vec::new();
    lines
        .try_reserve_exact(NUM_LINES)
        .map_err(|_| FdnReverbError::Allocation)?;
    for &base_len in &BASE_DELAYS_48000 {
        let scaled = (base_len as f64 * rate_scale * size_scale).round();
        if !scaled.is_finite() || scaled > usize::MAX as f64 {
            return Err(FdnReverbError::Allocation);
        }
        let delay_frames = (scaled as usize).max(1);
        let delay_seconds = delay_frames as f64 / rate;
        let gain = 10.0_f64.powf(-3.0 * delay_seconds / spec.decay_seconds);
        if !gain.is_finite() {
            return Err(FdnReverbError::NonFinite);
        }
        lines.push(DelayLine::new(delay_frames, gain)?);
    }

    let damp_fb = spec.damping;
    let damp_in = 1.0 - damp_fb;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| FdnReverbError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(FdnReverbError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| FdnReverbError::Allocation)?;

        for line in &mut lines {
            line.reset();
        }

        for &sample in source {
            let dry = sample.to_f64();
            let mut taps = [0.0_f64; NUM_LINES];
            for (slot, line) in taps.iter_mut().zip(lines.iter_mut()) {
                *slot = line.read_damped(damp_in, damp_fb);
            }

            // Alternating-sign unit-norm output summation reduces DC buildup.
            let mut wet = 0.0_f64;
            for (i, &tap) in taps.iter().enumerate() {
                if i % 2 == 0 {
                    wet += tap;
                } else {
                    wet -= tap;
                }
            }
            wet *= INV_SQRT_8;

            hadamard8_normalized(&mut taps);
            let injected = dry * INV_SQRT_8;
            for (line, &fb) in lines.iter_mut().zip(&taps) {
                line.write_and_advance(injected + fb);
            }

            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(FdnReverbError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(FdnReverbError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| FdnReverbError::Allocation)
}

/// Parameters for a shared-network stereo 8-line Hadamard FDN reverb.
///
/// The input transform is `Mid=(L+R)/2`, `Side=(L-R)/2`; the subsequent
/// Hadamard injection/output vectors are distinct normalized orthogonal rows.
/// The operation always
/// returns stereo audio. `predelay_seconds` delays only the signal injected
/// into the network; the dry path remains at its original frame positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoFdnReverbSpec {
    /// Target `-60 dB` reverberation time in seconds (finite and positive).
    pub decay_seconds: f64,
    /// One-pole low-pass coefficient in `[0, 1)`.
    pub damping: f64,
    /// Room size in `[0, 1]`, with the same delay scaling as [`fdn_reverb`].
    pub size: f64,
    /// Dry/wet mix in `[0, 1]`.
    pub mix: f64,
    /// Wet Side multiplier in `[0, 1]`; does not affect feedback or dry audio.
    pub width: f64,
    /// Input-to-network delay in `[0, 0.25]` seconds. Conversion to frames
    /// uses nearest ties-to-even rounding.
    pub predelay_seconds: f64,
    /// Sample rate used for delay scaling, T60, and predelay conversion.
    pub sample_rate: SampleRate,
}

/// Internal f64 buffer dimensions for a Stereo FDN render. These values are
/// not PCM channel-frames and do not include the output buffer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StereoFdnReverbBufferPlan {
    pub delay_line_frames: [usize; NUM_LINES],
    pub predelay_frames: usize,
    pub internal_f64_frames: u64,
}

/// Stereo FDN parameters with an optional-in-Project, deterministic early
/// reflection contribution mixed into the Wet Mid/Side signal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoFdnReverbEarlyReflectionsSpec {
    pub reverb: StereoFdnReverbSpec,
    /// Linear Early/Late Wet blend in `[0, 1]`.
    pub early_reflections_mix: f64,
}

/// Frame offsets for the fixed early-reflection taps. No tap buffer is
/// allocated; these offsets address the original input planes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StereoFdnReverbEarlyReflectionsPlan {
    pub fdn: StereoFdnReverbBufferPlan,
    pub tap_delay_frames: [usize; 8],
}

/// Errors returned by [`stereo_fdn_reverb`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StereoFdnReverbError {
    InvalidDecay,
    InvalidDamping,
    InvalidSize,
    InvalidMix,
    InvalidWidth,
    InvalidPredelay,
    InvalidEarlyReflectionsMix,
    UnsupportedChannelCount,
    UnstableFeedback,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for StereoFdnReverbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StereoFdnReverbError {}

impl From<FdnReverbError> for StereoFdnReverbError {
    fn from(value: FdnReverbError) -> Self {
        match value {
            FdnReverbError::InvalidDecay => Self::InvalidDecay,
            FdnReverbError::InvalidDamping => Self::InvalidDamping,
            FdnReverbError::InvalidSize => Self::InvalidSize,
            FdnReverbError::InvalidMix => Self::InvalidMix,
            FdnReverbError::NonFinite => Self::NonFinite,
            FdnReverbError::Allocation => Self::Allocation,
        }
    }
}

const MS_INV_SQRT_8: f64 = core::f64::consts::FRAC_1_SQRT_2 * 0.5;
const MS_INPUT_MID: [f64; NUM_LINES] = [1.0; NUM_LINES];
const MS_INPUT_SIDE: [f64; NUM_LINES] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const MS_OUTPUT_MID: [f64; NUM_LINES] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
const MS_OUTPUT_SIDE: [f64; NUM_LINES] = [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0];

/// Applies one 8-line Hadamard FDN to mono or stereo input in Mid/Side space.
///
/// The `1/2` Mid/Side transform is followed by distinct normalized Hadamard rows 0
/// and 1. Wet Mid and Side are decoded using rows 2 and 3 respectively. Every
/// vector has coefficient magnitude `1/sqrt(8)`. The input transform is
/// `Mid=(L+R)/2`, `Side=(L-R)/2`; mono uses its sample as Mid and zero as Side.
/// Wet output is `L=Mid + width*Side`, `R=Mid - width*Side`. Dry audio is
/// blended independently and is never affected by width. Each output is
/// quantized once to Q4.28 using the existing `Sample::from_f64` ties-to-even
/// and saturation contract. No tail frames are appended.
pub fn stereo_fdn_reverb(
    input: &AudioBuffer,
    spec: StereoFdnReverbSpec,
) -> Result<AudioBuffer, StereoFdnReverbError> {
    stereo_fdn_reverb_internal(input, spec, None)
}

/// Renders Stereo FDN Reverb with a fixed, deterministic eight-tap early
/// reflection network in parallel with the late FDN output. The early taps
/// read the original input planes directly and do not feed the FDN.
pub fn stereo_fdn_reverb_with_early_reflections(
    input: &AudioBuffer,
    spec: StereoFdnReverbEarlyReflectionsSpec,
) -> Result<AudioBuffer, StereoFdnReverbError> {
    if !spec.early_reflections_mix.is_finite() || !(0.0..=1.0).contains(&spec.early_reflections_mix)
    {
        return Err(StereoFdnReverbError::InvalidEarlyReflectionsMix);
    }
    if spec.early_reflections_mix == 0.0 {
        return stereo_fdn_reverb(input, spec.reverb);
    }
    stereo_fdn_reverb_internal(input, spec.reverb, Some(spec))
}

fn stereo_fdn_reverb_internal(
    input: &AudioBuffer,
    spec: StereoFdnReverbSpec,
    early_spec: Option<StereoFdnReverbEarlyReflectionsSpec>,
) -> Result<AudioBuffer, StereoFdnReverbError> {
    let channels = input.channel_count();
    if !(1..=2).contains(&channels) {
        return Err(StereoFdnReverbError::UnsupportedChannelCount);
    }
    let frames = input.frame_count();
    let (buffer_plan, early_plan) = if let Some(early) = early_spec {
        let plan = stereo_fdn_reverb_early_reflections_plan(early, frames)?;
        (plan.fdn, Some(plan))
    } else {
        (stereo_fdn_reverb_buffer_plan(spec, frames)?, None)
    };
    if spec.mix == 0.0 {
        let mut output = Vec::new();
        output
            .try_reserve_exact(2)
            .map_err(|_| StereoFdnReverbError::Allocation)?;
        let left = input.channel(0).ok_or(StereoFdnReverbError::Allocation)?;
        let mut left_copy = Vec::new();
        left_copy
            .try_reserve_exact(left.len())
            .map_err(|_| StereoFdnReverbError::Allocation)?;
        left_copy.extend_from_slice(left);
        output.push(left_copy);
        if channels == 2 {
            let right = input.channel(1).ok_or(StereoFdnReverbError::Allocation)?;
            let mut right_copy = Vec::new();
            right_copy
                .try_reserve_exact(right.len())
                .map_err(|_| StereoFdnReverbError::Allocation)?;
            right_copy.extend_from_slice(right);
            output.push(right_copy);
        } else {
            let mut right_copy = Vec::new();
            right_copy
                .try_reserve_exact(left.len())
                .map_err(|_| StereoFdnReverbError::Allocation)?;
            right_copy.extend_from_slice(left);
            output.push(right_copy);
        }
        return AudioBuffer::from_channels(output).map_err(|_| StereoFdnReverbError::Allocation);
    }
    if frames == 0 {
        return AudioBuffer::silence(2, 0).map_err(|_| StereoFdnReverbError::Allocation);
    }

    let rate = f64::from(spec.sample_rate.get());
    let predelay_frames = buffer_plan.predelay_frames;
    let mut lines = Vec::new();
    lines
        .try_reserve_exact(NUM_LINES)
        .map_err(|_| StereoFdnReverbError::Allocation)?;
    for &delay_frames in &buffer_plan.delay_line_frames {
        let delay_seconds = delay_frames as f64 / rate;
        let gain = 10.0_f64.powf(-3.0 * delay_seconds / spec.decay_seconds);
        if !gain.is_finite() {
            return Err(StereoFdnReverbError::NonFinite);
        }
        if !(0.0..1.0).contains(&gain) {
            return Err(StereoFdnReverbError::UnstableFeedback);
        }
        lines.push(DelayLine::new(delay_frames, gain).map_err(StereoFdnReverbError::from)?);
    }

    let mut predelay_mid = if predelay_frames == 0 {
        Vec::new()
    } else {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(predelay_frames)
            .map_err(|_| StereoFdnReverbError::Allocation)?;
        buffer.resize(predelay_frames, 0.0_f64);
        buffer
    };
    let mut predelay_side = if predelay_frames == 0 {
        Vec::new()
    } else {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(predelay_frames)
            .map_err(|_| StereoFdnReverbError::Allocation)?;
        buffer.resize(predelay_frames, 0.0_f64);
        buffer
    };
    let mut predelay_index = 0_usize;
    let damp_fb = spec.damping;
    let damp_in = 1.0 - damp_fb;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;
    let left = input.channel(0).ok_or(StereoFdnReverbError::Allocation)?;
    let right = if channels == 2 {
        input.channel(1)
    } else {
        None
    };
    let mut out_left = Vec::new();
    let mut out_right = Vec::new();
    out_left
        .try_reserve_exact(frames)
        .map_err(|_| StereoFdnReverbError::Allocation)?;
    out_right
        .try_reserve_exact(frames)
        .map_err(|_| StereoFdnReverbError::Allocation)?;

    for frame in 0..frames {
        let dry_l = left[frame].to_f64();
        let dry_r = right.map_or(dry_l, |plane| plane[frame].to_f64());
        let dry_mid = if channels == 1 {
            dry_l
        } else {
            (dry_l + dry_r) * 0.5
        };
        let dry_side = if channels == 1 {
            0.0
        } else {
            (dry_l - dry_r) * 0.5
        };
        let (in_mid, in_side) = if predelay_frames == 0 {
            (dry_mid, dry_side)
        } else {
            let delayed_mid = predelay_mid[predelay_index];
            let delayed_side = predelay_side[predelay_index];
            predelay_mid[predelay_index] = dry_mid;
            predelay_side[predelay_index] = dry_side;
            predelay_index += 1;
            if predelay_index == predelay_frames {
                predelay_index = 0;
            }
            (delayed_mid, delayed_side)
        };

        let mut taps = [0.0_f64; NUM_LINES];
        for (tap, line) in taps.iter_mut().zip(lines.iter_mut()) {
            *tap = line.read_damped(damp_in, damp_fb);
        }
        let mut wet_mid = 0.0;
        let mut wet_side = 0.0;
        for i in 0..NUM_LINES {
            wet_mid += taps[i] * MS_OUTPUT_MID[i];
            wet_side += taps[i] * MS_OUTPUT_SIDE[i];
        }
        wet_mid *= MS_INV_SQRT_8;
        wet_side *= MS_INV_SQRT_8;

        hadamard8_normalized(&mut taps);
        for i in 0..NUM_LINES {
            let injected = (in_mid * MS_INPUT_MID[i] + in_side * MS_INPUT_SIDE[i]) * MS_INV_SQRT_8;
            lines[i].write_and_advance(injected + taps[i]);
        }

        let (wet_mid, wet_side) = if let (Some(early), Some(plan)) = (early_spec, early_plan) {
            let mut early_left = 0.0_f64;
            let mut early_right = 0.0_f64;
            for (index, tap) in EARLY_REFLECTION_TAPS.iter().enumerate() {
                if let Some(source_frame) = frame.checked_sub(plan.tap_delay_frames[index]) {
                    let source = if tap.input_channel == 0 {
                        left[source_frame]
                    } else {
                        right.map_or(left[source_frame], |plane| plane[source_frame])
                    };
                    let value = source.to_f64() * tap.gain;
                    if tap.output_channel == 0 {
                        early_left += value;
                    } else {
                        early_right += value;
                    }
                }
            }
            let early_mid = (early_left + early_right) * 0.5;
            let early_side = (early_left - early_right) * 0.5;
            let mix = early.early_reflections_mix;
            (
                (1.0 - mix) * wet_mid + mix * early_mid,
                (1.0 - mix) * wet_side + mix * early_side,
            )
        } else {
            (wet_mid, wet_side)
        };
        let wet_l = wet_mid + spec.width * wet_side;
        let wet_r = wet_mid - spec.width * wet_side;
        let value_l = dry_gain * dry_l + wet_gain * wet_l;
        let value_r = dry_gain * dry_r + wet_gain * wet_r;
        if !wet_mid.is_finite()
            || !wet_side.is_finite()
            || !wet_l.is_finite()
            || !wet_r.is_finite()
            || !value_l.is_finite()
            || !value_r.is_finite()
        {
            return Err(StereoFdnReverbError::NonFinite);
        }
        out_left.push(Sample::from_f64(value_l).ok_or(StereoFdnReverbError::NonFinite)?);
        out_right.push(Sample::from_f64(value_r).ok_or(StereoFdnReverbError::NonFinite)?);
    }

    AudioBuffer::from_channels(vec![out_left, out_right])
        .map_err(|_| StereoFdnReverbError::Allocation)
}

#[derive(Clone, Copy)]
struct EarlyReflectionTap {
    output_channel: usize,
    input_channel: usize,
    delay_ms: u32,
    gain: f64,
}

const EARLY_REFLECTION_TAPS: [EarlyReflectionTap; 8] = [
    EarlyReflectionTap {
        output_channel: 0,
        input_channel: 0,
        delay_ms: 5,
        gain: 0.35,
    },
    EarlyReflectionTap {
        output_channel: 1,
        input_channel: 1,
        delay_ms: 7,
        gain: 0.35,
    },
    EarlyReflectionTap {
        output_channel: 0,
        input_channel: 1,
        delay_ms: 13,
        gain: 0.20,
    },
    EarlyReflectionTap {
        output_channel: 1,
        input_channel: 0,
        delay_ms: 17,
        gain: 0.20,
    },
    EarlyReflectionTap {
        output_channel: 0,
        input_channel: 0,
        delay_ms: 23,
        gain: 0.15,
    },
    EarlyReflectionTap {
        output_channel: 1,
        input_channel: 1,
        delay_ms: 29,
        gain: 0.15,
    },
    EarlyReflectionTap {
        output_channel: 0,
        input_channel: 1,
        delay_ms: 37,
        gain: 0.10,
    },
    EarlyReflectionTap {
        output_channel: 1,
        input_channel: 0,
        delay_ms: 41,
        gain: 0.10,
    },
];

/// Validates and computes fixed Early Reflection offsets using the FDN's
/// ties-to-even predelay conversion plus independently rounded, Size-scaled
/// tap delays. No additional audio buffer is required.
pub fn stereo_fdn_reverb_early_reflections_plan(
    spec: StereoFdnReverbEarlyReflectionsSpec,
    input_frames: usize,
) -> Result<StereoFdnReverbEarlyReflectionsPlan, StereoFdnReverbError> {
    if !spec.early_reflections_mix.is_finite() || !(0.0..=1.0).contains(&spec.early_reflections_mix)
    {
        return Err(StereoFdnReverbError::InvalidEarlyReflectionsMix);
    }
    let fdn = stereo_fdn_reverb_buffer_plan(spec.reverb, input_frames)?;
    let mut plan = StereoFdnReverbEarlyReflectionsPlan {
        fdn,
        tap_delay_frames: [0; 8],
    };
    if spec.early_reflections_mix == 0.0 || spec.reverb.mix == 0.0 || input_frames == 0 {
        return Ok(plan);
    }
    let rate = f64::from(spec.reverb.sample_rate.get());
    let size_scale = 0.25 + 1.25 * spec.reverb.size;
    for (index, tap) in EARLY_REFLECTION_TAPS.iter().enumerate() {
        let scaled = (f64::from(tap.delay_ms) * size_scale * rate / 1000.0).round_ties_even();
        if !scaled.is_finite() || scaled < 0.0 || scaled > usize::MAX as f64 {
            return Err(StereoFdnReverbError::Allocation);
        }
        let tap_frames = (scaled as usize).max(1);
        plan.tap_delay_frames[index] = fdn
            .predelay_frames
            .checked_add(tap_frames)
            .ok_or(StereoFdnReverbError::Allocation)?;
        u64::try_from(plan.tap_delay_frames[index])
            .map_err(|_| StereoFdnReverbError::Allocation)?;
    }
    Ok(plan)
}

/// Validates a Stereo FDN specification and computes exact internal buffer
/// dimensions using the same conversions and feedback-stability check as the
/// renderer. `internal_f64_frames` is a count of f64 elements, not PCM
/// channel-frames or bytes. It excludes the output planes.
pub fn stereo_fdn_reverb_buffer_plan(
    spec: StereoFdnReverbSpec,
    input_frames: usize,
) -> Result<StereoFdnReverbBufferPlan, StereoFdnReverbError> {
    if !spec.decay_seconds.is_finite() || spec.decay_seconds <= 0.0 {
        return Err(StereoFdnReverbError::InvalidDecay);
    }
    if !spec.damping.is_finite() || !(0.0..1.0).contains(&spec.damping) {
        return Err(StereoFdnReverbError::InvalidDamping);
    }
    if !spec.size.is_finite() || !(0.0..=1.0).contains(&spec.size) {
        return Err(StereoFdnReverbError::InvalidSize);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(StereoFdnReverbError::InvalidMix);
    }
    if !spec.width.is_finite() || !(0.0..=1.0).contains(&spec.width) {
        return Err(StereoFdnReverbError::InvalidWidth);
    }
    if !spec.predelay_seconds.is_finite() || !(0.0..=0.25).contains(&spec.predelay_seconds) {
        return Err(StereoFdnReverbError::InvalidPredelay);
    }

    let mut plan = StereoFdnReverbBufferPlan {
        delay_line_frames: [0; NUM_LINES],
        predelay_frames: 0,
        internal_f64_frames: 0,
    };
    if spec.mix == 0.0 || input_frames == 0 {
        return Ok(plan);
    }

    let rate = f64::from(spec.sample_rate.get());
    let predelay_frames = (spec.predelay_seconds * rate).round_ties_even();
    let maximum = (rate * 0.25).round_ties_even();
    if !predelay_frames.is_finite()
        || predelay_frames < 0.0
        || predelay_frames > maximum
        || predelay_frames > usize::MAX as f64
    {
        return Err(StereoFdnReverbError::InvalidPredelay);
    }
    plan.predelay_frames = predelay_frames as usize;
    let size_scale = SIZE_SCALE_MIN + SIZE_SCALE_SPAN * spec.size;
    let rate_scale = rate / REFERENCE_SAMPLE_RATE;
    let mut count = 0_u64;
    for (index, &base_len) in BASE_DELAYS_48000.iter().enumerate() {
        let scaled = (base_len as f64 * rate_scale * size_scale).round();
        if !scaled.is_finite() || scaled > usize::MAX as f64 {
            return Err(StereoFdnReverbError::Allocation);
        }
        let delay_frames = (scaled as usize).max(1);
        let delay_seconds = delay_frames as f64 / rate;
        let gain = 10.0_f64.powf(-3.0 * delay_seconds / spec.decay_seconds);
        if !gain.is_finite() {
            return Err(StereoFdnReverbError::NonFinite);
        }
        if !(0.0..1.0).contains(&gain) {
            return Err(StereoFdnReverbError::UnstableFeedback);
        }
        plan.delay_line_frames[index] = delay_frames;
        count = count
            .checked_add(u64::try_from(delay_frames).map_err(|_| StereoFdnReverbError::Allocation)?)
            .ok_or(StereoFdnReverbError::Allocation)?;
    }
    let predelay_count = u64::try_from(plan.predelay_frames)
        .map_err(|_| StereoFdnReverbError::Allocation)?
        .checked_mul(2)
        .ok_or(StereoFdnReverbError::Allocation)?;
    plan.internal_f64_frames = count
        .checked_add(predelay_count)
        .ok_or(StereoFdnReverbError::Allocation)?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, FrameRange, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn impulse(frames: usize) -> AudioBuffer {
        let mut ch = vec![Sample::SILENCE; frames];
        if !ch.is_empty() {
            ch[0] = Sample::ONE;
        }
        AudioBuffer::from_channels(vec![ch]).unwrap()
    }

    fn rms_linear(audio: &PositionedAudio, range: FrameRange) -> f64 {
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(value) => value,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    #[test]
    fn impulse_produces_extended_monotonically_decaying_tail() {
        let rate = sample_rate();
        let input = impulse(48_000);
        let output = fdn_reverb(
            &input,
            FdnReverbSpec {
                decay_seconds: 1.2,
                damping: 0.3,
                size: 0.6,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(output.channel_count(), 1);
        assert_eq!(output.frame_count(), 48_000);

        let audio = PositionedAudio::new(FramePosition::new(0), output).unwrap();
        let early = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(2_000), FramePosition::new(14_000)).unwrap(),
        );
        let mid = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(16_000), FramePosition::new(30_000)).unwrap(),
        );
        let late = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(32_000), FramePosition::new(48_000)).unwrap(),
        );
        assert!(
            early > 1e-3,
            "expected audible early reverb tail, got {early}"
        );
        assert!(
            late > 0.0,
            "expected reverb tail to persist into late window"
        );
        assert!(
            early > mid && mid > late,
            "expected monotonic RMS decay: early={early}, mid={mid}, late={late}"
        );
        println!(
            "stereo-fdn mono impulse decay=1.2s damping=0.3 rms_early={early:.9} rms_mid={mid:.9} rms_late={late:.9}"
        );
    }

    #[test]
    fn longer_decay_seconds_increases_late_rms() {
        let rate = sample_rate();
        let input = impulse(48_000);
        let late_range =
            FrameRange::new(FramePosition::new(24_000), FramePosition::new(48_000)).unwrap();

        let short_audio = PositionedAudio::new(
            FramePosition::new(0),
            fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 0.4,
                    damping: 0.2,
                    size: 0.6,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();
        let long_audio = PositionedAudio::new(
            FramePosition::new(0),
            fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 2.5,
                    damping: 0.2,
                    size: 0.6,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();

        let short_rms = rms_linear(&short_audio, late_range);
        let long_rms = rms_linear(&long_audio, late_range);
        assert!(
            long_rms > short_rms * 5.0,
            "expected longer decay_seconds to yield larger late RMS: long={long_rms}, short={short_rms}"
        );
    }

    #[test]
    fn higher_damping_attenuates_high_frequency_energy_faster() {
        let rate = sample_rate();
        let input = impulse(32_768);
        let fft_size = 16_384;
        let tail_range = FrameRange::new(
            FramePosition::new(12_000),
            FramePosition::new(12_000 + 16_384),
        )
        .unwrap();

        let high_to_low_ratio = |damping| {
            let out = fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 2.0,
                    damping,
                    size: 0.6,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(tail_range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = rate.get() as f64 / fft_size as f64;
            let low_end = (1_000.0 / bin_hz) as usize;
            let high_start = (4_000.0 / bin_hz) as usize;
            let low_energy: f64 = spec_data.magnitudes[1..=low_end]
                .iter()
                .map(|m| m * m)
                .sum();
            let high_energy: f64 = spec_data.magnitudes[high_start..]
                .iter()
                .map(|m| m * m)
                .sum();
            high_energy / low_energy
        };

        let bright = high_to_low_ratio(0.0);
        let damped = high_to_low_ratio(0.85);
        println!(
            "stereo-fdn tail spectral high-low ratio damping0={bright:.9} damping0.85={damped:.9}"
        );
        assert!(
            damped < bright * 0.2,
            "expected higher damping to attenuate high frequencies much faster: damped={damped}, bright={bright}"
        );
    }

    #[test]
    fn preserves_frame_count_silence_dry_mix_and_multichannel_independence() {
        let rate = sample_rate();
        let spec = FdnReverbSpec {
            decay_seconds: 1.5,
            damping: 0.4,
            size: 0.5,
            mix: 1.0,
            sample_rate: rate,
        };

        for frames in [0_usize, 1, 100, 4_096] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            let out = fdn_reverb(&silent, spec).unwrap();
            assert_eq!(out.channel_count(), 2);
            assert_eq!(out.frame_count(), frames);
            assert_eq!(out, silent);
        }

        // mix = 0 returns exact dry signal, and channels have zero crosstalk.
        let mut left = vec![Sample::SILENCE; 4_096];
        left[0] = Sample::ONE;
        let right = vec![Sample::SILENCE; 4_096];
        let stereo = AudioBuffer::from_channels(vec![left, right]).unwrap();

        let dry = fdn_reverb(&stereo, FdnReverbSpec { mix: 0.0, ..spec }).unwrap();
        assert_eq!(dry, stereo);

        let wet_a = fdn_reverb(&stereo, spec).unwrap();
        let wet_b = fdn_reverb(&stereo, spec).unwrap();
        assert_eq!(wet_a, wet_b);
        assert!(
            wet_a
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );
        assert!(
            wet_a
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn rejects_invalid_parameters() {
        let rate = sample_rate();
        let input = impulse(64);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = FdnReverbSpec {
            decay_seconds: 1.0,
            damping: 0.3,
            size: 0.5,
            mix: 0.5,
            sample_rate: rate,
        };

        for bad_decay in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let spec = FdnReverbSpec {
                decay_seconds: bad_decay,
                ..valid
            };
            assert_eq!(fdn_reverb(&input, spec), Err(FdnReverbError::InvalidDecay));
            assert_eq!(fdn_reverb(&empty, spec), Err(FdnReverbError::InvalidDecay));
        }

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, 1.0, 1.5] {
            let spec = FdnReverbSpec {
                damping: bad_damping,
                ..valid
            };
            assert_eq!(
                fdn_reverb(&input, spec),
                Err(FdnReverbError::InvalidDamping)
            );
        }

        for bad_size in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = FdnReverbSpec {
                size: bad_size,
                ..valid
            };
            assert_eq!(fdn_reverb(&input, spec), Err(FdnReverbError::InvalidSize));
        }

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = FdnReverbSpec {
                mix: bad_mix,
                ..valid
            };
            assert_eq!(fdn_reverb(&input, spec), Err(FdnReverbError::InvalidMix));
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = FdnReverbSpec {
            decay_seconds: 1.2,
            damping: 0.3,
            size: 0.6,
            mix: 0.5,
            sample_rate: rate,
        };
        let source =
            Arc::new(PositionedAudio::new(FramePosition::new(-22), impulse(4_096)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::FdnReverb(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::FdnReverb(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::FdnReverb(spec), 1, 1).unwrap();
        graph.connect(1, 0, 2, 0).unwrap();

        assert_eq!(
            graph.intrinsic_reproducibility(2),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((2, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((2, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(-22));
        assert_eq!(
            uncached.buffer(),
            &fdn_reverb(source.buffer(), spec).unwrap()
        );

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 2);
        assert_eq!(cache.stats().renders, 2);

        let before_env = cache.stats().renders;
        graph
            .render_cached((2, 0), rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let variants = [
            FdnReverbSpec {
                decay_seconds: 2.5,
                ..spec
            },
            FdnReverbSpec {
                damping: 0.7,
                ..spec
            },
            FdnReverbSpec { size: 0.2, ..spec },
            FdnReverbSpec { mix: 0.8, ..spec },
            FdnReverbSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::FdnReverb(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::FdnReverb(FdnReverbSpec {
                    damping: 1.0,
                    ..spec
                }),
                1,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }

    #[test]
    fn stereo_graph_node_preserves_extent_is_pure_and_keys_all_parameters() {
        let rate = sample_rate();
        let spec = StereoFdnReverbSpec {
            decay_seconds: 1.8,
            damping: 0.45,
            size: 0.7,
            mix: 0.38,
            width: 0.8,
            predelay_seconds: 0.018,
            sample_rate: rate,
        };
        let source_audio = AudioBuffer::from_channels(vec![
            impulse(4_096).channel(0).unwrap().to_vec(),
            vec![Sample::SILENCE; 4_096],
        ])
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-72), source_audio).unwrap());
        let make_graph = |spec| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            graph
                .add_node(2, AudioOp::StereoFdnReverb(spec), 1, 1)
                .unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
        };
        let mut graph = make_graph(spec);
        assert_eq!(
            graph.add_node(3, AudioOp::StereoFdnReverb(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(3, AudioOp::StereoFdnReverb(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.intrinsic_reproducibility(2),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((2, 0)),
            Ok(Reproducibility::Pure)
        );
        let output = graph.render((2, 0)).unwrap();
        assert_eq!(output.start(), FramePosition::new(-72));
        assert_eq!(output.buffer().channel_count(), 2);
        assert_eq!(output.buffer().frame_count(), 4_096);
        assert_eq!(
            output.buffer(),
            &stereo_fdn_reverb(source.buffer(), spec).unwrap()
        );

        let mono_source = Arc::new(
            PositionedAudio::new(
                FramePosition::new(9),
                AudioBuffer::from_channels(vec![impulse(256).channel(0).unwrap().to_vec()])
                    .unwrap(),
            )
            .unwrap(),
        );
        let mut mono_graph = AudioGraph::default();
        mono_graph
            .add_node(10, AudioOp::Source(mono_source.clone()), 0, 1)
            .unwrap();
        let dry_spec = StereoFdnReverbSpec { mix: 0.0, ..spec };
        mono_graph
            .add_node(11, AudioOp::StereoFdnReverb(dry_spec), 1, 1)
            .unwrap();
        mono_graph.connect(10, 0, 11, 0).unwrap();
        let mono_output = mono_graph.render((11, 0)).unwrap();
        assert_eq!(mono_output.start(), FramePosition::new(9));
        assert_eq!(mono_output.buffer().frame_count(), 256);
        assert_eq!(mono_output.buffer().channel_count(), 2);
        assert_eq!(
            mono_output.buffer().channel(0),
            mono_output.buffer().channel(1)
        );
        assert_eq!(
            mono_output.buffer().channel(0),
            mono_source.buffer().channel(0)
        );

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((2, 0), rate, "stereo-fdn-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *output);
        let variants = vec![
            StereoFdnReverbSpec {
                decay_seconds: 2.1,
                ..spec
            },
            StereoFdnReverbSpec {
                damping: 0.6,
                ..spec
            },
            StereoFdnReverbSpec { size: 0.9, ..spec },
            StereoFdnReverbSpec { mix: 0.7, ..spec },
            StereoFdnReverbSpec { width: 0.2, ..spec },
            StereoFdnReverbSpec {
                predelay_seconds: 0.006,
                ..spec
            },
            StereoFdnReverbSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let graph = make_graph(variant);
            let rendered = graph
                .render_cached((2, 0), rate, "stereo-fdn-v1", &mut cache)
                .unwrap();
            assert_ne!(
                *rendered, *cached,
                "variant {variant:?} was cache-conflated"
            );
        }
    }

    fn stereo_spec(rate: SampleRate) -> StereoFdnReverbSpec {
        StereoFdnReverbSpec {
            decay_seconds: 1.4,
            damping: 0.35,
            size: 0.6,
            mix: 1.0,
            width: 0.8,
            predelay_seconds: 0.0,
            sample_rate: rate,
        }
    }

    #[test]
    fn stereo_fdn_mono_and_dual_mono_match_and_always_returns_stereo() {
        let rate = sample_rate();
        let mut mono = vec![Sample::SILENCE; 16_000];
        mono[0] = Sample::ONE;
        mono[2_000] = Sample::from_f64(-0.25).unwrap();
        let mono = AudioBuffer::from_channels(vec![mono]).unwrap();
        let dual = AudioBuffer::from_channels(vec![
            mono.channel(0).unwrap().to_vec(),
            mono.channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let from_mono = stereo_fdn_reverb(&mono, stereo_spec(rate)).unwrap();
        let from_dual = stereo_fdn_reverb(&dual, stereo_spec(rate)).unwrap();
        assert_eq!(from_mono.channel_count(), 2);
        assert_eq!(from_mono.frame_count(), mono.frame_count());
        assert_eq!(from_mono, from_dual);
        assert!(
            from_mono
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );
        assert!(
            from_mono
                .channel(1)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );
    }

    #[test]
    fn stereo_fdn_dry_mix_is_exact_and_width_only_changes_wet_side() {
        let rate = sample_rate();
        let left = vec![Sample::from_f64(0.4).unwrap(); 128];
        let right = vec![Sample::from_f64(-0.2).unwrap(); 128];
        let stereo = AudioBuffer::from_channels(vec![left.clone(), right.clone()]).unwrap();
        let dry = stereo_fdn_reverb(
            &stereo,
            StereoFdnReverbSpec {
                mix: 0.0,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        assert_eq!(dry.channel(0).unwrap(), left.as_slice());
        assert_eq!(dry.channel(1).unwrap(), right.as_slice());

        let mono = AudioBuffer::from_channels(vec![left.clone()]).unwrap();
        let mono_dry = stereo_fdn_reverb(
            &mono,
            StereoFdnReverbSpec {
                mix: 0.0,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        assert_eq!(mono_dry.channel(0).unwrap(), left.as_slice());
        assert_eq!(mono_dry.channel(1).unwrap(), left.as_slice());

        let frames = 12_000;
        let mut impulse = vec![Sample::SILENCE; frames];
        impulse[0] = Sample::ONE;
        let input = AudioBuffer::from_channels(vec![impulse.clone(), impulse]).unwrap();
        let width_zero = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                width: 0.0,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        assert_eq!(width_zero.channel(0), width_zero.channel(1));
        let width_full = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                width: 1.0,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        assert_ne!(width_full.channel(0), width_full.channel(1));
        let width_half = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                width: 0.5,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        let full_left = width_full.channel(0).unwrap();
        let full_right = width_full.channel(1).unwrap();
        let half_left = width_half.channel(0).unwrap();
        let half_right = width_half.channel(1).unwrap();
        let one_lsb = 1.0 / (1_u64 << 28) as f64;
        for i in 0..frames {
            let full_mid = (full_left[i].to_f64() + full_right[i].to_f64()) * 0.5;
            let half_mid = (half_left[i].to_f64() + half_right[i].to_f64()) * 0.5;
            let full_side = (full_left[i].to_f64() - full_right[i].to_f64()) * 0.5;
            let half_side = (half_left[i].to_f64() - half_right[i].to_f64()) * 0.5;
            assert!((full_mid - half_mid).abs() <= one_lsb);
            assert!((half_side - full_side * 0.5).abs() <= one_lsb);
        }

        let width_zero_dry = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                mix: 0.5,
                width: 0.0,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        let width_full_dry = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                mix: 0.5,
                width: 1.0,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        for i in 0..frames {
            let mid_zero = (width_zero_dry.channel(0).unwrap()[i].to_f64()
                + width_zero_dry.channel(1).unwrap()[i].to_f64())
                * 0.5;
            let mid_full = (width_full_dry.channel(0).unwrap()[i].to_f64()
                + width_full_dry.channel(1).unwrap()[i].to_f64())
                * 0.5;
            assert!((mid_zero - mid_full).abs() <= one_lsb);
        }
    }

    #[test]
    fn stereo_fdn_crossfeeds_single_sided_input_and_preserves_inverse_side() {
        let rate = sample_rate();
        let frames = 48_000;
        let mut left_impulse = vec![Sample::SILENCE; frames];
        left_impulse[0] = Sample::ONE;
        let left_only =
            AudioBuffer::from_channels(vec![left_impulse, vec![Sample::SILENCE; frames]]).unwrap();
        let left_out = stereo_fdn_reverb(&left_only, stereo_spec(rate)).unwrap();
        assert!(
            left_out
                .channel(1)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );

        let mut right_impulse = vec![Sample::SILENCE; frames];
        right_impulse[0] = Sample::ONE;
        let right_only =
            AudioBuffer::from_channels(vec![vec![Sample::SILENCE; frames], right_impulse]).unwrap();
        let right_out = stereo_fdn_reverb(&right_only, stereo_spec(rate)).unwrap();
        assert!(
            right_out
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );

        let mut anti_left = vec![Sample::SILENCE; frames];
        let mut anti_right = vec![Sample::SILENCE; frames];
        anti_left[0] = Sample::ONE;
        anti_right[0] = Sample::from_f64(-1.0).unwrap();
        let anti = AudioBuffer::from_channels(vec![anti_left, anti_right]).unwrap();
        let anti_out = stereo_fdn_reverb(&anti, stereo_spec(rate)).unwrap();
        let anti_left = anti_out.channel(0).unwrap();
        let anti_right = anti_out.channel(1).unwrap();
        let inverse_side_rms = (anti_left[4_000..]
            .iter()
            .zip(&anti_right[4_000..])
            .map(|(&l, &r)| ((l.to_f64() - r.to_f64()) * 0.5).powi(2))
            .sum::<f64>()
            / (frames - 4_000) as f64)
            .sqrt();
        assert!(
            inverse_side_rms > 1e-5,
            "inverse-polarity Side input was lost: {inverse_side_rms}"
        );
        let left_plane = left_out.channel(0).unwrap();
        let right_plane = left_out.channel(1).unwrap();
        let active = 4_000..frames;
        let active_left = &left_plane[active.clone()];
        let active_right = &right_plane[active];
        let dot = active_left
            .iter()
            .zip(active_right)
            .map(|(&l, &r)| l.to_f64() * r.to_f64())
            .sum::<f64>();
        let norm = (active_left
            .iter()
            .map(|&sample| sample.to_f64().powi(2))
            .sum::<f64>()
            * active_right
                .iter()
                .map(|&sample| sample.to_f64().powi(2))
                .sum::<f64>())
        .sqrt();
        let correlation = dot / norm;
        let mid_rms = (active_left
            .iter()
            .zip(active_right)
            .map(|(&l, &r)| ((l.to_f64() + r.to_f64()) * 0.5).powi(2))
            .sum::<f64>()
            / active_left.len() as f64)
            .sqrt();
        let side_rms = (active_left
            .iter()
            .zip(active_right)
            .map(|(&l, &r)| ((l.to_f64() - r.to_f64()) * 0.5).powi(2))
            .sum::<f64>()
            / active_left.len() as f64)
            .sqrt();
        println!(
            "stereo-fdn left-only active tail correlation={correlation:.9} side_mid_db={:.3} fold_down_rms={mid_rms:.9} inverse_stereo_side_rms={inverse_side_rms:.9}",
            20.0 * (side_rms / mid_rms).log10()
        );
    }

    #[test]
    fn stereo_fdn_predelay_is_input_side_only_and_ties_to_even() {
        let rate = SampleRate::new(48_000).unwrap();
        let mut impulse = vec![Sample::SILENCE; 8_000];
        impulse[0] = Sample::ONE;
        let input = AudioBuffer::from_channels(vec![impulse.clone()]).unwrap();
        let no_delay = stereo_fdn_reverb(&input, stereo_spec(rate)).unwrap();
        let delayed = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                predelay_seconds: 0.01,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        let first_no_delay = no_delay
            .channel(0)
            .unwrap()
            .iter()
            .position(|&s| s != Sample::SILENCE)
            .unwrap();
        let first_delayed = delayed
            .channel(0)
            .unwrap()
            .iter()
            .position(|&s| s != Sample::SILENCE)
            .unwrap();
        assert_eq!(first_delayed, first_no_delay + 480);

        // At 48 kHz, 0.5 frames rounds ties-to-even to 0, 1.5 to 2.
        let half_frame = 0.5 / 48_000.0;
        let one_and_half = 1.5 / 48_000.0;
        let half = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                predelay_seconds: half_frame,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        let one_and_half_out = stereo_fdn_reverb(
            &input,
            StereoFdnReverbSpec {
                predelay_seconds: one_and_half,
                ..stereo_spec(rate)
            },
        )
        .unwrap();
        assert_eq!(half, no_delay);
        assert_eq!(
            one_and_half_out
                .channel(0)
                .unwrap()
                .iter()
                .position(|&s| s != Sample::SILENCE),
            Some(first_no_delay + 2)
        );
    }

    #[test]
    fn stereo_fdn_validates_parameters_channels_and_feedback_stability() {
        let rate = sample_rate();
        let input = AudioBuffer::silence(1, 32).unwrap();
        let spec = stereo_spec(rate);
        assert_eq!(
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    decay_seconds: f64::NAN,
                    ..spec
                }
            ),
            Err(StereoFdnReverbError::InvalidDecay)
        );
        assert_eq!(
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    damping: 1.0,
                    ..spec
                }
            ),
            Err(StereoFdnReverbError::InvalidDamping)
        );
        assert_eq!(
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    width: f64::INFINITY,
                    ..spec
                }
            ),
            Err(StereoFdnReverbError::InvalidWidth)
        );
        assert_eq!(
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    predelay_seconds: 0.250_001,
                    ..spec
                }
            ),
            Err(StereoFdnReverbError::InvalidPredelay)
        );
        assert_eq!(
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    decay_seconds: 1e30,
                    ..spec
                }
            ),
            Err(StereoFdnReverbError::UnstableFeedback)
        );
        let three = AudioBuffer::silence(3, 32).unwrap();
        assert_eq!(
            stereo_fdn_reverb(&three, spec),
            Err(StereoFdnReverbError::UnsupportedChannelCount)
        );
    }

    #[test]
    fn stereo_fdn_is_deterministic_and_stable_at_common_rates() {
        for hz in [44_100, 48_000, 96_000] {
            let rate = SampleRate::new(hz).unwrap();
            let long_run_frames = hz as usize * 10;
            let mut left = vec![Sample::SILENCE; long_run_frames];
            left[0] = Sample::ONE;
            let input =
                AudioBuffer::from_channels(vec![left, vec![Sample::SILENCE; long_run_frames]])
                    .unwrap();
            let first = stereo_fdn_reverb(&input, stereo_spec(rate)).unwrap();
            let second = stereo_fdn_reverb(&input, stereo_spec(rate)).unwrap();
            assert_eq!(first, second);
            assert!(
                first
                    .channel(0)
                    .unwrap()
                    .iter()
                    .all(|s| s.to_f64().is_finite())
            );
            assert!(
                first
                    .channel(1)
                    .unwrap()
                    .iter()
                    .all(|s| s.to_f64().is_finite())
            );
            assert!(
                first
                    .channel(1)
                    .unwrap()
                    .iter()
                    .any(|&s| s != Sample::SILENCE)
            );
        }
    }

    #[test]
    fn early_reflection_taps_use_fixed_offsets_gains_and_predelay() {
        let rate = sample_rate();
        let spec = StereoFdnReverbEarlyReflectionsSpec {
            reverb: StereoFdnReverbSpec {
                decay_seconds: 1.8,
                damping: 0.45,
                size: 0.0,
                mix: 1.0,
                width: 1.0,
                predelay_seconds: 0.0,
                sample_rate: rate,
            },
            early_reflections_mix: 1.0,
        };
        let input = AudioBuffer::from_channels(vec![{
            let mut left = vec![Sample::SILENCE; 3_000];
            left[0] = Sample::from_f64(0.5).unwrap();
            left
        }])
        .unwrap();
        let plan = stereo_fdn_reverb_early_reflections_plan(spec, input.frame_count()).unwrap();
        assert_eq!(
            plan.tap_delay_frames,
            [60, 84, 156, 204, 276, 348, 444, 492]
        );
        let larger = stereo_fdn_reverb_early_reflections_plan(
            StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    size: 1.0,
                    ..spec.reverb
                },
                ..spec
            },
            input.frame_count(),
        )
        .unwrap();
        assert_eq!(larger.tap_delay_frames[0], 360);
        let output = stereo_fdn_reverb_with_early_reflections(&input, spec).unwrap();
        for (frame, gain) in [(60, 0.35), (156, 0.20), (276, 0.15), (444, 0.10)] {
            assert_eq!(
                output.channel(0).unwrap()[frame],
                Sample::from_f64(0.5 * gain).unwrap(),
                "left tap at {frame}"
            );
        }
        for (frame, gain) in [(84, 0.35), (204, 0.20), (348, 0.15), (492, 0.10)] {
            assert_eq!(
                output.channel(1).unwrap()[frame],
                Sample::from_f64(0.5 * gain).unwrap(),
                "right tap at {frame}"
            );
        }
        let nonzero = output
            .channel(0)
            .unwrap()
            .iter()
            .chain(output.channel(1).unwrap())
            .filter(|sample| **sample != Sample::SILENCE)
            .count();
        assert_eq!(
            nonzero, 8,
            "Early Mix 1 contains only the eight feedforward taps"
        );

        let predelayed = StereoFdnReverbEarlyReflectionsSpec {
            reverb: StereoFdnReverbSpec {
                predelay_seconds: 0.002,
                ..spec.reverb
            },
            ..spec
        };
        let predelay_plan =
            stereo_fdn_reverb_early_reflections_plan(predelayed, input.frame_count()).unwrap();
        assert_eq!(predelay_plan.tap_delay_frames[0], 156);
        let shifted = stereo_fdn_reverb_with_early_reflections(&input, predelayed).unwrap();
        assert_eq!(
            shifted.channel(0).unwrap()[156],
            Sample::from_f64(0.5 * 0.35).unwrap()
        );
        for hz in [44_100, 48_000, 96_000] {
            let at_rate = StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    sample_rate: SampleRate::new(hz).unwrap(),
                    ..spec.reverb
                },
                ..spec
            };
            let first = stereo_fdn_reverb_with_early_reflections(&input, at_rate).unwrap();
            let second = stereo_fdn_reverb_with_early_reflections(&input, at_rate).unwrap();
            assert_eq!(first, second);
        }
    }

    #[test]
    fn early_reflections_preserve_width_mix_channels_and_are_deterministic() {
        let spec = StereoFdnReverbEarlyReflectionsSpec {
            reverb: StereoFdnReverbSpec {
                decay_seconds: 1.8,
                damping: 0.45,
                size: 0.7,
                mix: 1.0,
                width: 0.8,
                predelay_seconds: 0.0,
                sample_rate: sample_rate(),
            },
            early_reflections_mix: 0.3,
        };
        let left =
            AudioBuffer::from_channels(vec![impulse(8_192).channel(0).unwrap().to_vec()]).unwrap();
        let right = AudioBuffer::from_channels(vec![
            vec![Sample::SILENCE; 8_192],
            impulse(8_192).channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let first = stereo_fdn_reverb_with_early_reflections(&left, spec).unwrap();
        let second = stereo_fdn_reverb_with_early_reflections(&left, spec).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.channel_count(), 2);
        assert_eq!(first.frame_count(), left.frame_count());
        let plan = stereo_fdn_reverb_early_reflections_plan(spec, left.frame_count()).unwrap();
        assert_ne!(
            first.channel(1).unwrap()[plan.tap_delay_frames[3]],
            Sample::SILENCE
        );
        let right_out = stereo_fdn_reverb_with_early_reflections(&right, spec).unwrap();
        assert_ne!(
            right_out.channel(0).unwrap()[plan.tap_delay_frames[2]],
            Sample::SILENCE
        );
        let inverse = AudioBuffer::from_channels(vec![
            impulse(8_192).channel(0).unwrap().to_vec(),
            impulse(8_192)
                .channel(0)
                .unwrap()
                .iter()
                .map(|sample| Sample::from_raw(-sample.raw()))
                .collect(),
        ])
        .unwrap();
        let inverse_out = stereo_fdn_reverb_with_early_reflections(&inverse, spec).unwrap();
        assert!(
            inverse_out
                .channel(0)
                .unwrap()
                .iter()
                .zip(inverse_out.channel(1).unwrap())
                .any(|(left, right)| left.raw() != right.raw())
        );

        let width_zero = stereo_fdn_reverb_with_early_reflections(
            &left,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    width: 0.0,
                    ..spec.reverb
                },
                ..spec
            },
        )
        .unwrap();
        assert_eq!(width_zero.channel(0), width_zero.channel(1));

        let width_zero = stereo_fdn_reverb_with_early_reflections(
            &left,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    width: 0.0,
                    ..spec.reverb
                },
                ..spec
            },
        )
        .unwrap();
        assert_eq!(width_zero.channel(0), width_zero.channel(1));

        let dry = stereo_fdn_reverb_with_early_reflections(
            &right,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    mix: 0.0,
                    width: 0.0,
                    ..spec.reverb
                },
                early_reflections_mix: 1.0,
            },
        )
        .unwrap();
        assert_eq!(dry, right);

        let narrow = stereo_fdn_reverb_with_early_reflections(
            &right,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    mix: 0.25,
                    width: 0.0,
                    ..spec.reverb
                },
                ..spec
            },
        )
        .unwrap();
        let wide = stereo_fdn_reverb_with_early_reflections(
            &right,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb: StereoFdnReverbSpec {
                    mix: 0.25,
                    width: 1.0,
                    ..spec.reverb
                },
                ..spec
            },
        )
        .unwrap();
        assert_eq!(narrow.channel(0).unwrap()[0], wide.channel(0).unwrap()[0]);
        assert_eq!(narrow.channel(1).unwrap()[0], wide.channel(1).unwrap()[0]);

        let silent = AudioBuffer::silence(1, 4_096).unwrap();
        let silent_out = stereo_fdn_reverb_with_early_reflections(&silent, spec).unwrap();
        assert!(
            silent_out
                .channel(0)
                .unwrap()
                .iter()
                .chain(silent_out.channel(1).unwrap())
                .all(|sample| *sample == Sample::SILENCE)
        );
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let empty_out = stereo_fdn_reverb_with_early_reflections(&empty, spec).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        let old = stereo_fdn_reverb(&left, spec.reverb).unwrap();
        let no_early = stereo_fdn_reverb_with_early_reflections(
            &left,
            StereoFdnReverbEarlyReflectionsSpec {
                early_reflections_mix: 0.0,
                ..spec
            },
        )
        .unwrap();
        assert_eq!(old, no_early);
    }

    #[test]
    fn early_reflections_reject_invalid_mix_and_unsupported_channels() {
        let spec = StereoFdnReverbEarlyReflectionsSpec {
            reverb: stereo_spec(sample_rate()),
            early_reflections_mix: f64::NAN,
        };
        let input = impulse(128);
        assert_eq!(
            stereo_fdn_reverb_with_early_reflections(&input, spec),
            Err(StereoFdnReverbError::InvalidEarlyReflectionsMix)
        );
        let spec = StereoFdnReverbEarlyReflectionsSpec {
            early_reflections_mix: 0.5,
            ..spec
        };
        let three = AudioBuffer::from_channels(vec![vec![Sample::SILENCE; 8]; 3]).unwrap();
        assert_eq!(
            stereo_fdn_reverb_with_early_reflections(&three, spec),
            Err(StereoFdnReverbError::UnsupportedChannelCount)
        );
    }

    #[test]
    fn early_reflection_graph_cache_keys_include_early_mix() {
        let source = Arc::new(PositionedAudio::new(FramePosition::new(0), impulse(2_048)).unwrap());
        let reverb = StereoFdnReverbSpec {
            decay_seconds: 1.5,
            damping: 0.3,
            size: 0.6,
            mix: 1.0,
            width: 1.0,
            predelay_seconds: 0.0,
            sample_rate: sample_rate(),
        };
        let make_graph = |early_reflections_mix| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            graph
                .add_node(
                    2,
                    AudioOp::StereoFdnReverbEarlyReflections(StereoFdnReverbEarlyReflectionsSpec {
                        reverb,
                        early_reflections_mix,
                    }),
                    1,
                    1,
                )
                .unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
        };
        let graph = make_graph(0.3);
        let mut cache = MemoryRenderCache::default();
        let first = graph
            .render_cached((2, 0), sample_rate(), "early-cache-test", &mut cache)
            .unwrap();
        let direct = stereo_fdn_reverb_with_early_reflections(
            source.buffer(),
            StereoFdnReverbEarlyReflectionsSpec {
                reverb,
                early_reflections_mix: 0.3,
            },
        )
        .unwrap();
        assert_eq!(first.buffer(), &direct);
        let alternate_graph = make_graph(1.0);
        let alternate = alternate_graph
            .render_cached((2, 0), sample_rate(), "early-cache-test", &mut cache)
            .unwrap();
        assert_ne!(*first, *alternate);
        assert_eq!(
            graph.intrinsic_reproducibility(2),
            Ok(Reproducibility::Pure)
        );
    }

    #[test]
    fn stereo_fdn_decay_and_damping_measurements_are_bounded_and_directional() {
        let rate = sample_rate();
        let frames = 48_000;
        let input = impulse(frames);
        let render = |decay_seconds, damping| {
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    decay_seconds,
                    damping,
                    size: 0.6,
                    mix: 1.0,
                    width: 1.0,
                    predelay_seconds: 0.0,
                    sample_rate: rate,
                },
            )
            .unwrap()
        };
        let short = render(0.45, 0.2);
        let long = render(2.2, 0.2);
        let window = 18_000..frames;
        let rms = |audio: &AudioBuffer| {
            let l = audio.channel(0).unwrap();
            let r = audio.channel(1).unwrap();
            (l[window.clone()]
                .iter()
                .zip(&r[window.clone()])
                .map(|(&l, &r)| {
                    let mono = (l.to_f64() + r.to_f64()) * 0.5;
                    mono * mono
                })
                .sum::<f64>()
                / (window.end - window.start) as f64)
                .sqrt()
        };
        let short_rms = rms(&short);
        let long_rms = rms(&long);
        assert!(
            long_rms > short_rms * 2.0,
            "short={short_rms} long={long_rms}"
        );

        let tail_range =
            FrameRange::new(FramePosition::new(12_000), FramePosition::new(28_384)).unwrap();
        let high_low = |damping| {
            let output = render(2.0, damping);
            let l = output.channel(0).unwrap();
            let r = output.channel(1).unwrap();
            let mono = AudioBuffer::from_channels(vec![
                l.iter()
                    .zip(r)
                    .map(|(&l, &r)| Sample::from_f64((l.to_f64() + r.to_f64()) * 0.5).unwrap())
                    .collect(),
            ])
            .unwrap();
            let positioned = PositionedAudio::new(FramePosition::new(0), mono).unwrap();
            let data = spectrum(
                &positioned,
                rate,
                0,
                Some(tail_range),
                16_384,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = rate.get() as f64 / 16_384.0;
            let low_end = (1_000.0 / bin_hz) as usize;
            let high_start = (4_000.0 / bin_hz) as usize;
            let low = data.magnitudes[1..=low_end]
                .iter()
                .map(|m| m * m)
                .sum::<f64>();
            let high = data.magnitudes[high_start..]
                .iter()
                .map(|m| m * m)
                .sum::<f64>();
            high / low
        };
        let bright_ratio = high_low(0.0);
        let dark_ratio = high_low(0.85);
        assert!(
            dark_ratio < bright_ratio * 0.2,
            "bright={bright_ratio} dark={dark_ratio}"
        );
        println!(
            "stereo-fdn mono-fold impulse T60 0.45s tail-rms={short_rms:.9}; T60 2.2s tail-rms={long_rms:.9}; high/low ratio damping0={bright_ratio:.9}, damping0.85={dark_ratio:.9}"
        );
    }
}
