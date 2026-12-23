//! Deterministic manual, envelope-following, and sine-LFO wah filters.

use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

use crate::{BiquadKind, ControlSignal, DynamicsError, biquad_coefficients};

/// Smoothing time used by all Wah position sources.
pub const WAH_POSITION_SMOOTHING_SECONDS: f64 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WahSpec {
    pub min_frequency_hz: f64,
    pub max_frequency_hz: f64,
    pub q: f64,
    pub mix: f64,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoWahSpec {
    pub min_frequency_hz: f64,
    pub max_frequency_hz: f64,
    pub q: f64,
    pub mix: f64,
    pub attack_seconds: f64,
    pub release_seconds: f64,
    pub envelope_low_dbfs: f64,
    pub envelope_high_dbfs: f64,
    pub sweep_direction: WahSweepDirection,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoWahSpec {
    pub min_frequency_hz: f64,
    pub max_frequency_hz: f64,
    pub q: f64,
    pub mix: f64,
    pub rate_hz: f64,
    pub phase_cycles: f64,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WahSweepDirection {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WahError {
    InvalidFrequencyRange,
    InvalidQ,
    InvalidMix,
    InvalidPosition,
    InvalidEnvelope,
    InvalidLfo,
    NonFinite,
    PositionOverflow,
    Allocation,
}

impl core::fmt::Display for WahError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WahError {}

fn validate_common(spec: WahSpec) -> Result<(), WahError> {
    let nyquist = spec.sample_rate.get() as f64 / 2.0;
    if !spec.min_frequency_hz.is_finite()
        || !spec.max_frequency_hz.is_finite()
        || spec.min_frequency_hz < 20.0
        || spec.max_frequency_hz <= spec.min_frequency_hz
        || spec.max_frequency_hz >= nyquist
    {
        return Err(WahError::InvalidFrequencyRange);
    }
    if !spec.q.is_finite() || !(0.5..=12.0).contains(&spec.q) {
        return Err(WahError::InvalidQ);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(WahError::InvalidMix);
    }
    Ok(())
}

fn position_alpha(rate: SampleRate) -> f64 {
    1.0 - (-1.0 / (WAH_POSITION_SMOOTHING_SECONDS * rate.get() as f64)).exp()
}

/// Linked-peak envelope follower shared by envelope-controlled effects.
#[derive(Clone, Copy, Debug)]
struct LinkedPeakEnvelopeFollower {
    attack_keep: f64,
    release_keep: f64,
    value: f64,
}

impl LinkedPeakEnvelopeFollower {
    fn new(attack_seconds: f64, release_seconds: f64, sample_rate: SampleRate) -> Self {
        let rate = sample_rate.get() as f64;
        Self {
            attack_keep: (-1.0 / (attack_seconds * rate)).exp(),
            release_keep: (-1.0 / (release_seconds * rate)).exp(),
            value: 0.0,
        }
    }

    fn update(&mut self, linked_peak: f64) -> Result<f64, WahError> {
        if !linked_peak.is_finite() || linked_peak < 0.0 {
            return Err(WahError::NonFinite);
        }
        let keep = if linked_peak > self.value {
            self.attack_keep
        } else {
            self.release_keep
        };
        self.value = keep * self.value + (1.0 - keep) * linked_peak;
        if self.value.is_finite() {
            Ok(self.value)
        } else {
            Err(WahError::NonFinite)
        }
    }
}

fn center_frequency(spec: WahSpec, position: f64) -> Result<f64, WahError> {
    if !position.is_finite() || !(0.0..=1.0).contains(&position) {
        return Err(WahError::InvalidPosition);
    }
    let frequency =
        spec.min_frequency_hz * (spec.max_frequency_hz / spec.min_frequency_hz).powf(position);
    if frequency.is_finite() && frequency > 0.0 && frequency < spec.sample_rate.get() as f64 / 2.0 {
        Ok(frequency)
    } else {
        Err(WahError::NonFinite)
    }
}

/// Validate a common Wah configuration without rendering audio.
pub fn validate_wah_spec(spec: WahSpec) -> Result<(), WahError> {
    validate_common(spec)
}

/// Manual wah controlled by a frame-positioned normalized control signal.
pub fn wah(
    input: &PositionedAudio,
    position: &ControlSignal,
    spec: WahSpec,
) -> Result<PositionedAudio, WahError> {
    validate_common(spec)?;
    let frames = input.buffer().frame_count();
    input
        .start()
        .checked_add(FrameCount::new(
            u64::try_from(frames).map_err(|_| WahError::PositionOverflow)?,
        ))
        .ok_or(WahError::PositionOverflow)?;
    validate_positions(input, position)?;
    if spec.mix == 0.0 || frames == 0 {
        return Ok(input.clone());
    }
    let first_frame = input.start().get();
    let first_position = position.value_at(FramePosition::new(first_frame));
    let mut smooth = first_position;
    center_frequency(spec, smooth)?;
    render_with_positions(input, spec, |frame| {
        let target = position.value_at(FramePosition::new(frame));
        if !target.is_finite() || !(0.0..=1.0).contains(&target) {
            return Err(WahError::InvalidPosition);
        }
        smooth += position_alpha(spec.sample_rate) * (target - smooth);
        Ok(smooth)
    })
}

fn validate_positions(input: &PositionedAudio, position: &ControlSignal) -> Result<(), WahError> {
    for offset in 0..input.buffer().frame_count() {
        let frame = input
            .start()
            .get()
            .checked_add(i64::try_from(offset).map_err(|_| WahError::PositionOverflow)?)
            .ok_or(WahError::PositionOverflow)?;
        let value = position.value_at(FramePosition::new(frame));
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(WahError::InvalidPosition);
        }
    }
    Ok(())
}

/// Envelope-following wah. Linked peak detection uses one shared envelope for all channels.
pub fn auto_wah(input: &PositionedAudio, spec: AutoWahSpec) -> Result<PositionedAudio, WahError> {
    validate_auto_wah_spec(spec)?;
    let common = common_from_auto(spec);
    if common.mix == 0.0 || input.buffer().frame_count() == 0 {
        return Ok(input.clone());
    }
    let mut follower = LinkedPeakEnvelopeFollower::new(
        spec.attack_seconds,
        spec.release_seconds,
        spec.sample_rate,
    );
    let smooth_alpha = position_alpha(spec.sample_rate);
    let mut smooth_position = 0.0;
    render_with_positions(input, common, |frame| {
        let offset = usize::try_from(frame as i128 - input.start().get() as i128)
            .map_err(|_| WahError::PositionOverflow)?;
        let mut peak = 0.0_f64;
        for channel in 0..input.buffer().channel_count() {
            peak = peak.max(
                input
                    .buffer()
                    .channel(channel)
                    .ok_or(WahError::Allocation)?[offset]
                    .to_f64()
                    .abs(),
            );
        }
        let envelope = follower.update(peak)?;
        let mut position = if peak == 0.0 && envelope == 0.0 {
            0.0
        } else {
            let db = 20.0 * envelope.max(1.0e-6).log10();
            ((db - spec.envelope_low_dbfs) / (spec.envelope_high_dbfs - spec.envelope_low_dbfs))
                .clamp(0.0, 1.0)
        };
        if spec.sweep_direction == WahSweepDirection::Down {
            position = 1.0 - position;
        }
        smooth_position += smooth_alpha * (position - smooth_position);
        Ok(smooth_position)
    })
}

pub fn validate_auto_wah_spec(spec: AutoWahSpec) -> Result<(), WahError> {
    let common = common_from_auto(spec);
    validate_common(common)?;
    if !spec.attack_seconds.is_finite()
        || !(0.0001..=5.0).contains(&spec.attack_seconds)
        || !spec.release_seconds.is_finite()
        || !(0.0001..=10.0).contains(&spec.release_seconds)
        || !spec.envelope_low_dbfs.is_finite()
        || !spec.envelope_high_dbfs.is_finite()
        || spec.envelope_low_dbfs < -120.0
        || spec.envelope_high_dbfs > 0.0
        || spec.envelope_high_dbfs <= spec.envelope_low_dbfs
    {
        return Err(WahError::InvalidEnvelope);
    }
    Ok(())
}

/// Sine-LFO-controlled wah; phase is relative to the input's first frame.
pub fn lfo_wah(input: &PositionedAudio, spec: LfoWahSpec) -> Result<PositionedAudio, WahError> {
    validate_lfo_wah_spec(spec)?;
    let common = common_from_lfo(spec);
    if common.mix == 0.0 || input.buffer().frame_count() == 0 {
        return Ok(input.clone());
    }
    let alpha = position_alpha(spec.sample_rate);
    let mut smooth = 0.5;
    render_with_positions(input, common, |frame| {
        let offset = frame as i128 - input.start().get() as i128;
        let phase = (spec.phase_cycles.rem_euclid(1.0)
            + spec.rate_hz * (offset as f64 / spec.sample_rate.get() as f64))
            .rem_euclid(1.0);
        let target = (1.0 + (core::f64::consts::TAU * phase).sin()) * 0.5;
        smooth += alpha * (target - smooth);
        Ok(smooth)
    })
}

pub fn validate_lfo_wah_spec(spec: LfoWahSpec) -> Result<(), WahError> {
    validate_common(common_from_lfo(spec))?;
    if !spec.rate_hz.is_finite()
        || spec.rate_hz < 0.0
        || spec.rate_hz >= spec.sample_rate.get() as f64 / 2.0
        || !spec.phase_cycles.is_finite()
    {
        return Err(WahError::InvalidLfo);
    }
    Ok(())
}

fn common_from_auto(spec: AutoWahSpec) -> WahSpec {
    WahSpec {
        min_frequency_hz: spec.min_frequency_hz,
        max_frequency_hz: spec.max_frequency_hz,
        q: spec.q,
        mix: spec.mix,
        sample_rate: spec.sample_rate,
    }
}
fn common_from_lfo(spec: LfoWahSpec) -> WahSpec {
    WahSpec {
        min_frequency_hz: spec.min_frequency_hz,
        max_frequency_hz: spec.max_frequency_hz,
        q: spec.q,
        mix: spec.mix,
        sample_rate: spec.sample_rate,
    }
}

fn render_with_positions(
    input: &PositionedAudio,
    spec: WahSpec,
    mut position_at: impl FnMut(i64) -> Result<f64, WahError>,
) -> Result<PositionedAudio, WahError> {
    let channels = input.buffer().channel_count();
    if channels == 0 {
        return Err(WahError::Allocation);
    }
    let frames = input.buffer().frame_count();
    let mut output = Vec::new();
    output
        .try_reserve_exact(channels)
        .map_err(|_| WahError::Allocation)?;
    let mut states = Vec::new();
    states
        .try_reserve_exact(channels)
        .map_err(|_| WahError::Allocation)?;
    states.resize(channels, (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64));
    for _ in 0..channels {
        let mut channel = Vec::new();
        channel
            .try_reserve_exact(frames)
            .map_err(|_| WahError::Allocation)?;
        output.push(channel);
    }
    for offset in 0..frames {
        let frame = input
            .start()
            .get()
            .checked_add(i64::try_from(offset).map_err(|_| WahError::PositionOverflow)?)
            .ok_or(WahError::PositionOverflow)?;
        let position = position_at(frame)?;
        let frequency = center_frequency(spec, position)?;
        let c = biquad_coefficients(
            BiquadKind::BandPass,
            frequency,
            spec.q,
            0.0,
            1.0,
            spec.sample_rate,
        )
        .map_err(|error| match error {
            DynamicsError::NonFinite => WahError::NonFinite,
            _ => WahError::InvalidFrequencyRange,
        })?;
        for channel_index in 0..channels {
            let x = input
                .buffer()
                .channel(channel_index)
                .ok_or(WahError::Allocation)?[offset]
                .to_f64();
            let (x1, x2, y1, y2) = states[channel_index];
            let filtered = c.b0 * x + c.b1 * x1 + c.b2 * x2 - c.a1 * y1 - c.a2 * y2;
            if !filtered.is_finite() {
                return Err(WahError::NonFinite);
            }
            let mixed = x * (1.0 - spec.mix) + filtered * spec.mix;
            output[channel_index].push(Sample::from_f64(mixed).ok_or(WahError::NonFinite)?);
            states[channel_index] = (x, x1, filtered, y1);
        }
    }
    PositionedAudio::new(
        input.start(),
        AudioBuffer::from_channels(output).map_err(|_| WahError::Allocation)?,
    )
    .ok_or(WahError::PositionOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, MemoryRenderCache};

    fn rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }
    fn positioned(values: &[f64], start: i64) -> PositionedAudio {
        PositionedAudio::new(
            FramePosition::new(start),
            AudioBuffer::from_channels(vec![
                values
                    .iter()
                    .map(|v| Sample::from_f64(*v).unwrap())
                    .collect(),
            ])
            .unwrap(),
        )
        .unwrap()
    }
    fn common(mix: f64) -> WahSpec {
        WahSpec {
            min_frequency_hz: 350.0,
            max_frequency_hz: 2_000.0,
            q: 4.0,
            mix,
            sample_rate: rate(),
        }
    }

    #[test]
    fn manual_wah_uses_absolute_control_frames_and_mix_zero_is_exact() {
        let input = positioned(&[0.25; 128], 100);
        let control = ControlSignal::samples(
            FramePosition::new(100),
            vec![0.0; 64].into_iter().chain(vec![1.0; 64]).collect(),
        )
        .unwrap();
        let output = wah(&input, &control, common(1.0)).unwrap();
        assert_eq!(output.start(), input.start());
        assert_eq!(output.buffer().frame_count(), 128);
        assert!(
            output
                .buffer()
                .channel(0)
                .unwrap()
                .iter()
                .any(|sample| sample.raw() != 0)
        );
        assert_eq!(wah(&input, &control, common(0.0)).unwrap(), input);
        let invalid = ControlSignal::constant(1.1).unwrap();
        assert_eq!(
            wah(&input, &invalid, common(0.0)),
            Err(WahError::InvalidPosition)
        );
    }

    #[test]
    fn auto_wah_sweeps_in_opposite_directions_and_handles_silence() {
        let input = positioned(&[0.8; 1024], 0);
        let base = AutoWahSpec {
            min_frequency_hz: 350.0,
            max_frequency_hz: 2_000.0,
            q: 4.0,
            mix: 1.0,
            attack_seconds: 0.005,
            release_seconds: 0.120,
            envelope_low_dbfs: -45.0,
            envelope_high_dbfs: -18.0,
            sweep_direction: WahSweepDirection::Up,
            sample_rate: rate(),
        };
        let up = auto_wah(&input, base).unwrap();
        let down = auto_wah(
            &input,
            AutoWahSpec {
                sweep_direction: WahSweepDirection::Down,
                ..base
            },
        )
        .unwrap();
        assert_ne!(up, down);
        assert_eq!(
            auto_wah(&positioned(&[0.0; 64], 0), base)
                .unwrap()
                .buffer()
                .frame_count(),
            64
        );
    }

    #[test]
    fn linked_peak_follower_has_separate_attack_and_release_and_auto_wah_responds_to_level() {
        let mut follower = LinkedPeakEnvelopeFollower::new(0.01, 0.1, rate());
        let mut fast_attack = LinkedPeakEnvelopeFollower::new(0.01, 0.1, rate());
        let mut slow_attack = LinkedPeakEnvelopeFollower::new(0.1, 0.1, rate());
        assert!(fast_attack.update(1.0).unwrap() > slow_attack.update(1.0).unwrap());
        for _ in 0..24_000 {
            follower.update(1.0).unwrap();
        }
        let held = follower.value;
        for _ in 0..2_400 {
            follower.update(0.0).unwrap();
        }
        assert!(follower.value < held && follower.value > 0.0);

        let render_level = |amplitude: f64| {
            let input = (0..24_000)
                .map(|frame| {
                    Sample::from_f64(
                        amplitude
                            * (core::f64::consts::TAU * 1_000.0 * frame as f64 / 48_000.0).sin(),
                    )
                    .unwrap()
                })
                .collect::<Vec<_>>();
            let source = PositionedAudio::new(
                FramePosition::new(0),
                AudioBuffer::from_channels(vec![input]).unwrap(),
            )
            .unwrap();
            let output = auto_wah(
                &source,
                AutoWahSpec {
                    min_frequency_hz: 350.0,
                    max_frequency_hz: 2_000.0,
                    q: 4.0,
                    mix: 1.0,
                    attack_seconds: 0.005,
                    release_seconds: 0.120,
                    envelope_low_dbfs: -40.0,
                    envelope_high_dbfs: -10.0,
                    sweep_direction: WahSweepDirection::Up,
                    sample_rate: rate(),
                },
            )
            .unwrap();
            let samples = &output.buffer().channel(0).unwrap()[12_000..];
            (samples.iter().map(|s| s.to_f64().powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
                / amplitude
        };
        let low_level_transfer = render_level(0.01);
        let high_level_transfer = render_level(0.1);
        assert!(
            high_level_transfer > low_level_transfer * 1.5,
            "higher linked input level should sweep the 1 kHz test tone upward: low={low_level_transfer}, high={high_level_transfer}"
        );
    }

    #[test]
    fn lfo_wah_is_deterministic_and_graph_cache_tracks_rate() {
        let input = positioned(&[0.2; 512], -20);
        let spec = LfoWahSpec {
            min_frequency_hz: 350.0,
            max_frequency_hz: 2_000.0,
            q: 4.0,
            mix: 1.0,
            rate_hz: 2.0,
            phase_cycles: 0.0,
            sample_rate: rate(),
        };
        assert_eq!(
            lfo_wah(&input, spec).unwrap(),
            lfo_wah(&input, spec).unwrap()
        );
        let mut cache = MemoryRenderCache::default();
        for changed in [
            spec,
            LfoWahSpec {
                rate_hz: 1.0,
                ..spec
            },
        ] {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(std::sync::Arc::new(input.clone())), 0, 1)
                .unwrap();
            graph.add_node(2, AudioOp::LfoWah(changed), 1, 1).unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
                .render_cached((2, 0), rate(), "test", &mut cache)
                .unwrap();
        }
        assert_eq!(cache.stats().misses, 3);
    }

    #[test]
    fn static_wah_position_tracks_exponential_center_frequency() {
        let samples = (0..9_600)
            .map(|frame| {
                Sample::from_f64(
                    0.5 * (core::f64::consts::TAU * 1_000.0 * frame as f64 / 48_000.0).sin(),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        let input = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![samples]).unwrap(),
        )
        .unwrap();
        let position_for_1khz = (1_000.0_f64 / 350.0).ln() / (2_000.0_f64 / 350.0).ln();
        let mut levels = Vec::new();
        for position in [0.0, position_for_1khz, 1.0] {
            let output = wah(
                &input,
                &ControlSignal::constant(position).unwrap(),
                common(1.0),
            )
            .unwrap();
            let tail = &output.buffer().channel(0).unwrap()[4_800..];
            let rms = (tail
                .iter()
                .map(|sample| sample.to_f64().powi(2))
                .sum::<f64>()
                / tail.len() as f64)
                .sqrt();
            levels.push(rms);
        }
        assert!(
            levels[1] > levels[0] * 3.0,
            "1 kHz center should pass more than 350 Hz center: {levels:?}"
        );
        assert!(
            levels[1] > levels[2] * 3.0,
            "1 kHz center should pass more than 2 kHz center: {levels:?}"
        );
    }

    #[test]
    fn rejects_unstable_or_out_of_range_configuration() {
        let input = positioned(&[0.1; 4], 0);
        for spec in [
            WahSpec {
                max_frequency_hz: 24_000.0,
                ..common(1.0)
            },
            WahSpec {
                q: 12.1,
                ..common(1.0)
            },
            WahSpec {
                mix: f64::NAN,
                ..common(1.0)
            },
        ] {
            assert!(wah(&input, &ControlSignal::constant(0.5).unwrap(), spec).is_err());
        }
    }
}
