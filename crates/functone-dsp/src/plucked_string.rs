//! Time-decay and pick-position controlled plucked-string synthesis.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

const MAX_DELAY_BUFFER_FRAMES: usize = 1_048_576;

/// Parameters for [`plucked_string`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PluckedStringSpec {
    /// Fundamental frequency in Hz, strictly between zero and Nyquist.
    pub frequency_hz: f64,
    /// Nominal time in seconds for a 60 dB loop-amplitude reduction.
    /// Low-pass and fractional-interpolation losses shorten measured decay.
    pub decay_seconds: f64,
    /// Normalized pluck position along the string, in `(0, 0.5]`.
    pub pick_position: f64,
    /// Loop low-pass brightness in `[0, 1]`; lower values damp highs faster.
    pub brightness: f64,
    /// Nonnegative Q4.28 excitation amplitude in `[0, 1]`.
    pub amplitude: Sample,
    /// Deterministic excitation seed.
    pub seed: u64,
    /// Number of output frames.
    pub frames: FrameCount,
    /// Explicit output sample rate.
    pub sample_rate: SampleRate,
}

/// Validation or generation error for [`plucked_string`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PluckedStringError {
    InvalidFrequency,
    InvalidDecay,
    InvalidPickPosition,
    InvalidBrightness,
    InvalidAmplitude,
    Allocation,
    NonFinite,
}

impl core::fmt::Display for PluckedStringError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PluckedStringError {}

/// Generates a deterministic mono plucked-string buffer.
///
/// A seeded, zero-mean noise period is shaped by a fractional comb whose
/// spacing follows `pick_position * period`. The comb is energy-normalized so
/// changing pick position primarily changes the excitation spectrum. A
/// two-tap fractional delay and one-pole loop filter produce the sustained
/// string. The nominal per-period loop gain is `10^(-3 / (frequency *
/// decay_seconds))`; loop-filter and interpolation losses are additional, so
/// `decay_seconds` is a design target and not a guaranteed measured T60.
/// Samples are quantized once to Q4.28 with the shared `Sample` conversion.
pub fn plucked_string(spec: PluckedStringSpec) -> Result<AudioBuffer, PluckedStringError> {
    let rate = f64::from(spec.sample_rate.get());
    if !spec.frequency_hz.is_finite()
        || spec.frequency_hz <= 0.0
        || spec.frequency_hz >= rate * 0.5
        || rate / spec.frequency_hz <= 2.0
    {
        return Err(PluckedStringError::InvalidFrequency);
    }
    if !spec.decay_seconds.is_finite() || !(0.02..=30.0).contains(&spec.decay_seconds) {
        return Err(PluckedStringError::InvalidDecay);
    }
    if !spec.pick_position.is_finite()
        || !(0.0..=0.5).contains(&spec.pick_position)
        || spec.pick_position == 0.0
    {
        return Err(PluckedStringError::InvalidPickPosition);
    }
    if !spec.brightness.is_finite() || !(0.0..=1.0).contains(&spec.brightness) {
        return Err(PluckedStringError::InvalidBrightness);
    }
    let amplitude = spec.amplitude.to_f64();
    if !amplitude.is_finite() || !(0.0..=1.0).contains(&amplitude) {
        return Err(PluckedStringError::InvalidAmplitude);
    }
    let frames = usize::try_from(spec.frames.get()).map_err(|_| PluckedStringError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| PluckedStringError::Allocation);
    }

    let period = rate / spec.frequency_hz;
    let omega = core::f64::consts::TAU * spec.frequency_hz / rate;
    let w0 = 0.5 * (1.0 + spec.brightness);
    let w1 = 0.5 * (1.0 - spec.brightness);
    let filter_phase = (w1 * omega.sin()).atan2(w0 + w1 * omega.cos());
    let delay_samples = (core::f64::consts::TAU - filter_phase) / omega;
    if !delay_samples.is_finite()
        || delay_samples < 1.0
        || delay_samples.floor() > usize::MAX as f64
    {
        return Err(PluckedStringError::InvalidFrequency);
    }
    let integer_delay = delay_samples.floor() as usize;
    let fraction = (delay_samples - integer_delay as f64).clamp(0.0, 1.0);
    let ring_len = integer_delay
        .checked_add(2)
        .ok_or(PluckedStringError::Allocation)?;
    if ring_len > MAX_DELAY_BUFFER_FRAMES {
        return Err(PluckedStringError::Allocation);
    }
    let burst_len_f = period.ceil();
    if !burst_len_f.is_finite() || burst_len_f < 2.0 || burst_len_f > usize::MAX as f64 {
        return Err(PluckedStringError::Allocation);
    }
    let burst_len = burst_len_f as usize;
    let pick_delay = spec.pick_position * period;
    if !pick_delay.is_finite() || pick_delay >= burst_len as f64 {
        return Err(PluckedStringError::InvalidPickPosition);
    }

    let mut raw = Vec::new();
    raw.try_reserve_exact(burst_len)
        .map_err(|_| PluckedStringError::Allocation)?;
    let mut state = spec.seed;
    let mut mean = 0.0;
    for _ in 0..burst_len {
        let value = (next_splitmix64(&mut state) >> 32) as u32 as i32 as f64 / (1_u64 << 31) as f64;
        raw.push(value);
        mean += value;
    }
    mean /= burst_len as f64;
    for value in &mut raw {
        *value -= mean;
    }

    let mut excitation = Vec::new();
    excitation
        .try_reserve_exact(burst_len)
        .map_err(|_| PluckedStringError::Allocation)?;
    let mut source_squares = 0.0;
    let mut shaped_sum = 0.0;
    for (index, value) in raw.iter().copied().enumerate() {
        let source_position = index as f64 - pick_delay;
        let previous = if source_position >= 0.0 {
            let lower = source_position.floor() as usize;
            let alpha = source_position - lower as f64;
            let a = raw.get(lower).copied().unwrap_or(0.0);
            let b = raw.get(lower.saturating_add(1)).copied().unwrap_or(0.0);
            a + (b - a) * alpha
        } else {
            0.0
        };
        let shaped = value - previous;
        source_squares += value * value;
        shaped_sum += shaped;
        excitation.push(shaped);
    }
    let shaped_mean = shaped_sum / burst_len as f64;
    let mut shaped_squares = 0.0;
    for value in &mut excitation {
        *value -= shaped_mean;
        shaped_squares += *value * *value;
    }
    if !source_squares.is_finite() || !shaped_squares.is_finite() || shaped_squares <= f64::EPSILON
    {
        return Err(PluckedStringError::NonFinite);
    }
    let excitation_scale = (source_squares / shaped_squares).sqrt() * amplitude;
    if !excitation_scale.is_finite() {
        return Err(PluckedStringError::NonFinite);
    }
    for value in &mut excitation {
        *value *= excitation_scale;
    }

    let mut ring = Vec::new();
    ring.try_reserve_exact(ring_len)
        .map_err(|_| PluckedStringError::Allocation)?;
    ring.resize(ring_len, 0.0_f64);
    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| PluckedStringError::Allocation)?;
    let feedback = 10.0_f64.powf(-3.0 / (spec.frequency_hz * spec.decay_seconds));
    if !feedback.is_finite() || !(0.0..1.0).contains(&feedback) {
        return Err(PluckedStringError::InvalidDecay);
    }
    let mut write_index = 0_usize;
    let mut previous_delayed = 0.0;
    for frame in 0..frames {
        let idx0 = if write_index < ring_len - 2 {
            write_index + 2
        } else {
            write_index - (ring_len - 2)
        };
        let idx1 = if write_index < ring_len - 1 {
            write_index + 1
        } else {
            0
        };
        let delayed = (1.0 - fraction) * ring[idx0] + fraction * ring[idx1];
        let filtered = w0 * delayed + w1 * previous_delayed;
        previous_delayed = delayed;
        let value = excitation.get(frame).copied().unwrap_or(0.0) + feedback * filtered;
        if !value.is_finite() {
            return Err(PluckedStringError::NonFinite);
        }
        ring[write_index] = value;
        write_index = idx1;
        channel.push(Sample::from_f64(value).ok_or(PluckedStringError::NonFinite)?);
    }
    AudioBuffer::from_channels(vec![channel]).map_err(|_| PluckedStringError::Allocation)
}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> PluckedStringSpec {
        PluckedStringSpec {
            frequency_hz: 329.627_556_912_869_9,
            decay_seconds: 2.4,
            pick_position: 0.18,
            brightness: 0.45,
            amplitude: Sample::from_f64(0.6).unwrap(),
            seed: 0x1020_3040_5060_7080,
            frames: FrameCount::new(24_000),
            sample_rate: SampleRate::new(48_000).unwrap(),
        }
    }

    #[test]
    fn rendering_is_deterministic_mono_and_exact_extent() {
        let first = plucked_string(spec()).unwrap();
        let second = plucked_string(spec()).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.channel_count(), 1);
        assert_eq!(first.frame_count(), 24_000);
    }

    #[test]
    fn pick_position_and_decay_change_samples_without_changing_extent() {
        let base = plucked_string(spec()).unwrap();
        let mut other_pick = spec();
        other_pick.pick_position = 0.31;
        let picked = plucked_string(other_pick).unwrap();
        assert_ne!(base, picked);
        let mut other_decay = spec();
        other_decay.decay_seconds = 0.8;
        let shorter = plucked_string(other_decay).unwrap();
        assert_ne!(base, shorter);
        assert_eq!(base.frame_count(), picked.frame_count());
        assert_eq!(base.frame_count(), shorter.frame_count());
    }

    #[test]
    fn rejects_invalid_parameters_and_accepts_empty_output() {
        let mut invalid = spec();
        invalid.decay_seconds = f64::NAN;
        assert_eq!(
            plucked_string(invalid),
            Err(PluckedStringError::InvalidDecay)
        );
        let mut invalid = spec();
        invalid.pick_position = 0.0;
        assert_eq!(
            plucked_string(invalid),
            Err(PluckedStringError::InvalidPickPosition)
        );
        let mut invalid = spec();
        invalid.brightness = 1.1;
        assert_eq!(
            plucked_string(invalid),
            Err(PluckedStringError::InvalidBrightness)
        );
        let mut empty = spec();
        empty.frames = FrameCount::new(0);
        assert_eq!(plucked_string(empty).unwrap().frame_count(), 0);
    }

    #[test]
    fn rejects_pathologically_long_delay_buffers_before_allocation() {
        let mut low = spec();
        low.frequency_hz = 0.02;
        assert_eq!(plucked_string(low), Err(PluckedStringError::Allocation));
    }
}
