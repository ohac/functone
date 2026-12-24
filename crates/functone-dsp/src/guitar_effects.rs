//! Generic deterministic guitar amplifier and cabinet tone-shaping models.
//!
//! These are algorithmic tone models, not circuit, manufacturer, cabinet, or
//! microphone-position simulations. They are built from the existing
//! Biquad, Waveshaper, and oversampled Distortion implementations.

use crate::{
    BiquadKind, BiquadSpec, ControlSignal, DistortionError, DistortionSpec, DynamicsError,
    WaveshaperKind, biquad, distortion,
};
use functone_core::{AudioBuffer, PositionedAudio, Sample, SampleRate};

/// Maximum aggregate auxiliary memory used by a nonlinear guitar amplifier.
/// It reuses the existing Distortion ceiling, including the amp's one Biquad
/// output scratch buffer.
pub const MAX_GUITAR_AMP_AUXILIARY_BYTES: u64 = crate::MAX_DISTORTION_AUXILIARY_BYTES;

const AMP_HPF_HZ: f64 = 75.0;
const AMP_BASS_HZ: f64 = 120.0;
const AMP_MID_HZ: f64 = 750.0;
const AMP_TREBLE_HZ: f64 = 3_000.0;
const CABINET_RESONANCE_Q: f64 = 1.0;
const CABINET_MID_Q: f64 = 0.9;
const CABINET_LOWPASS_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Nonlinear curve selected by a guitar amplifier model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuitarAmpKind {
    /// High-pass, linear preamp gain, EQ, and master gain. Oversampling must be 1.
    Clean,
    Tanh,
    Cubic,
    HardClip,
}

/// Parameters for [`guitar_amp`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuitarAmpSpec {
    pub kind: GuitarAmpKind,
    /// Finite linear gain in `[0, 12]` before nonlinear processing (or the
    /// clean linear preamp gain).
    pub drive: f64,
    /// Bass Low Shelf gain, finite in `[-12, 12]` dB.
    pub bass_db: f64,
    /// Mid Peaking EQ gain, finite in `[-12, 12]` dB.
    pub mid_db: f64,
    /// Treble High Shelf gain, finite in `[-12, 12]` dB.
    pub treble_db: f64,
    /// Final finite linear-domain gain in `[-24, 12]` dB.
    pub master_db: f64,
    /// Distortion oversample factor: 1, 2, 4, or 8. Clean requires 1.
    pub oversample_factor: usize,
    pub sample_rate: SampleRate,
}

/// Parameters for [`guitar_cabinet`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuitarCabinetSpec {
    pub low_cut_hz: f64,
    pub resonance_hz: f64,
    pub resonance_gain_db: f64,
    pub mid_hz: f64,
    pub mid_gain_db: f64,
    pub high_cut_hz: f64,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuitarEffectError {
    InvalidParameter,
    NonFinite,
    Allocation,
    PositionOverflow,
    Biquad(DynamicsError),
    Distortion(DistortionError),
}

impl core::fmt::Display for GuitarEffectError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GuitarEffectError {}

/// Checked peak auxiliary-memory estimate for sequential guitar-effect stages.
/// `biquad_scratch_bytes` is one transient Q4.28 channel buffer; graph output
/// channel-frames remain accounted by the normal Resource plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GuitarEffectBufferPlan {
    pub biquad_scratch_bytes: u64,
    pub distortion: Option<crate::DistortionBufferPlan>,
    pub peak_auxiliary_bytes: u64,
}

fn finite_db_range(value: f64, low: f64, high: f64) -> bool {
    value.is_finite() && (low..=high).contains(&value)
}

fn validate_frequency(frequency: f64, rate: SampleRate) -> bool {
    frequency.is_finite() && frequency > 0.0 && frequency < rate.get() as f64 / 2.0
}

/// Validates amp settings without allocating or rendering audio.
pub fn validate_guitar_amp_spec(spec: GuitarAmpSpec) -> Result<(), GuitarEffectError> {
    if !spec.drive.is_finite() || !(0.0..=12.0).contains(&spec.drive) {
        return Err(GuitarEffectError::InvalidParameter);
    }
    if !finite_db_range(spec.bass_db, -12.0, 12.0)
        || !finite_db_range(spec.mid_db, -12.0, 12.0)
        || !finite_db_range(spec.treble_db, -12.0, 12.0)
        || !finite_db_range(spec.master_db, -24.0, 12.0)
        || !matches!(spec.oversample_factor, 1 | 2 | 4 | 8)
        || (spec.kind == GuitarAmpKind::Clean && spec.oversample_factor != 1)
    {
        return Err(GuitarEffectError::InvalidParameter);
    }
    for frequency in [AMP_HPF_HZ, AMP_BASS_HZ, AMP_MID_HZ, AMP_TREBLE_HZ] {
        if !validate_frequency(frequency, spec.sample_rate) {
            return Err(GuitarEffectError::InvalidParameter);
        }
    }
    Ok(())
}

/// Validates cabinet settings without allocating or rendering audio.
pub fn validate_guitar_cabinet_spec(spec: GuitarCabinetSpec) -> Result<(), GuitarEffectError> {
    let nyquist = spec.sample_rate.get() as f64 / 2.0;
    if !validate_frequency(spec.low_cut_hz, spec.sample_rate)
        || !validate_frequency(spec.resonance_hz, spec.sample_rate)
        || !validate_frequency(spec.mid_hz, spec.sample_rate)
        || !validate_frequency(spec.high_cut_hz, spec.sample_rate)
        || spec.low_cut_hz >= spec.high_cut_hz
        || spec.high_cut_hz >= nyquist
        || !finite_db_range(spec.resonance_gain_db, -12.0, 12.0)
        || !finite_db_range(spec.mid_gain_db, -12.0, 12.0)
    {
        return Err(GuitarEffectError::InvalidParameter);
    }
    Ok(())
}

fn checked_audio_bytes(frames: usize, channels: usize) -> Result<u64, GuitarEffectError> {
    let samples = frames
        .checked_mul(channels)
        .ok_or(GuitarEffectError::Allocation)?;
    if samples > isize::MAX as usize {
        return Err(GuitarEffectError::Allocation);
    }
    u64::try_from(samples)
        .ok()
        .and_then(|n| n.checked_mul(core::mem::size_of::<Sample>() as u64))
        .ok_or(GuitarEffectError::Allocation)
}

/// Plans amp scratch and nonlinear oversampling allocations before rendering.
pub fn guitar_amp_buffer_plan(
    spec: GuitarAmpSpec,
    frames: usize,
    channels: usize,
) -> Result<GuitarEffectBufferPlan, GuitarEffectError> {
    validate_guitar_amp_spec(spec)?;
    let scratch = checked_audio_bytes(frames, channels)?;
    let distortion = if spec.kind == GuitarAmpKind::Clean || frames == 0 || channels == 0 {
        None
    } else {
        let plan = crate::distortion_buffer_plan(
            DistortionSpec {
                kind: match spec.kind {
                    GuitarAmpKind::Clean => unreachable!(),
                    GuitarAmpKind::Tanh => WaveshaperKind::Tanh,
                    GuitarAmpKind::Cubic => WaveshaperKind::Cubic,
                    GuitarAmpKind::HardClip => WaveshaperKind::HardClip,
                },
                drive: spec.drive,
                tone: 1.0,
                mix: 1.0,
                oversample_factor: spec.oversample_factor,
                sample_rate: spec.sample_rate,
            },
            frames,
            channels,
        )
        .map_err(GuitarEffectError::Distortion)?;
        Some(plan)
    };
    let peak_auxiliary_bytes = scratch
        .checked_add(distortion.map_or(0, |p| p.auxiliary_bytes))
        .ok_or(GuitarEffectError::Allocation)?;
    if peak_auxiliary_bytes > MAX_GUITAR_AMP_AUXILIARY_BYTES {
        return Err(GuitarEffectError::Allocation);
    }
    Ok(GuitarEffectBufferPlan {
        biquad_scratch_bytes: scratch,
        distortion,
        peak_auxiliary_bytes,
    })
}

/// Checks cabinet's transient Biquad output allocation before processing.
pub fn guitar_cabinet_buffer_plan(
    spec: GuitarCabinetSpec,
    frames: usize,
    channels: usize,
) -> Result<GuitarEffectBufferPlan, GuitarEffectError> {
    validate_guitar_cabinet_spec(spec)?;
    let bytes = checked_audio_bytes(frames, channels)?;
    Ok(GuitarEffectBufferPlan {
        biquad_scratch_bytes: bytes,
        distortion: None,
        peak_auxiliary_bytes: bytes,
    })
}

fn apply_filter(
    input: &PositionedAudio,
    kind: BiquadKind,
    frequency: f64,
    q: f64,
    gain_db: f64,
    slope: f64,
    rate: SampleRate,
) -> Result<PositionedAudio, GuitarEffectError> {
    let frequency = ControlSignal::constant(frequency).map_err(|_| GuitarEffectError::NonFinite)?;
    let q = ControlSignal::constant(q).map_err(|_| GuitarEffectError::NonFinite)?;
    let gain = ControlSignal::constant(gain_db).map_err(|_| GuitarEffectError::NonFinite)?;
    let slope = ControlSignal::constant(slope).map_err(|_| GuitarEffectError::NonFinite)?;
    biquad(
        input,
        &frequency,
        &q,
        &gain,
        &slope,
        BiquadSpec {
            kind,
            sample_rate: rate,
        },
    )
    .map_err(GuitarEffectError::Biquad)
}

fn apply_linear_gain(
    input: &PositionedAudio,
    linear: f64,
) -> Result<PositionedAudio, GuitarEffectError> {
    if !linear.is_finite() || linear < 0.0 {
        return Err(GuitarEffectError::InvalidParameter);
    }
    let mut channels = Vec::new();
    channels
        .try_reserve_exact(input.buffer().channel_count())
        .map_err(|_| GuitarEffectError::Allocation)?;
    for channel_index in 0..input.buffer().channel_count() {
        let source = input
            .buffer()
            .channel(channel_index)
            .ok_or(GuitarEffectError::Allocation)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(source.len())
            .map_err(|_| GuitarEffectError::Allocation)?;
        for sample in source {
            let value = sample.to_f64() * linear;
            if !value.is_finite() {
                return Err(GuitarEffectError::NonFinite);
            }
            output.push(Sample::from_f64(value).ok_or(GuitarEffectError::NonFinite)?);
        }
        channels.push(output);
    }
    let buffer = AudioBuffer::from_channels(channels).map_err(|_| GuitarEffectError::Allocation)?;
    PositionedAudio::new(input.start(), buffer).ok_or(GuitarEffectError::PositionOverflow)
}

/// Applies a generic deterministic amp tone model. Stages are High-pass at
/// 75 Hz; linear preamp gain for Clean or the existing Distortion DSP for the
/// other kinds; 120 Hz Low Shelf, 750 Hz Peaking, 3 kHz High Shelf; then master
/// gain. EQ Q values are 0.707, 0.9, 1.0 and shelf slope is 1.0 respectively.
pub fn guitar_amp(
    input: &PositionedAudio,
    spec: GuitarAmpSpec,
) -> Result<PositionedAudio, GuitarEffectError> {
    validate_guitar_amp_spec(spec)?;
    guitar_amp_buffer_plan(
        spec,
        input.buffer().frame_count(),
        input.buffer().channel_count(),
    )?;

    let mut current = apply_filter(
        input,
        BiquadKind::HighPass,
        AMP_HPF_HZ,
        CABINET_LOWPASS_Q,
        0.0,
        1.0,
        spec.sample_rate,
    )?;
    current = if spec.kind == GuitarAmpKind::Clean {
        apply_linear_gain(&current, spec.drive)?
    } else {
        let shaped = distortion(
            current.buffer(),
            DistortionSpec {
                kind: match spec.kind {
                    GuitarAmpKind::Clean => unreachable!(),
                    GuitarAmpKind::Tanh => WaveshaperKind::Tanh,
                    GuitarAmpKind::Cubic => WaveshaperKind::Cubic,
                    GuitarAmpKind::HardClip => WaveshaperKind::HardClip,
                },
                drive: spec.drive,
                tone: 1.0,
                mix: 1.0,
                oversample_factor: spec.oversample_factor,
                sample_rate: spec.sample_rate,
            },
        )
        .map_err(GuitarEffectError::Distortion)?;
        PositionedAudio::new(current.start(), shaped).ok_or(GuitarEffectError::PositionOverflow)?
    };
    current = apply_filter(
        &current,
        BiquadKind::LowShelf,
        AMP_BASS_HZ,
        1.0,
        spec.bass_db,
        1.0,
        spec.sample_rate,
    )?;
    current = apply_filter(
        &current,
        BiquadKind::Peaking,
        AMP_MID_HZ,
        0.9,
        spec.mid_db,
        1.0,
        spec.sample_rate,
    )?;
    current = apply_filter(
        &current,
        BiquadKind::HighShelf,
        AMP_TREBLE_HZ,
        1.0,
        spec.treble_db,
        1.0,
        spec.sample_rate,
    )?;
    let master = 10_f64.powf(spec.master_db / 20.0);
    apply_linear_gain(&current, master)
}

/// Applies a static cabinet approximation: High-pass, low resonance Peaking
/// EQ, mid Peaking EQ, then two cascaded second-order Low-pass filters. Both
/// Low-pass stages use Q=1/sqrt(2); the cascade is not a fourth-order
/// Butterworth alignment (it is about -6 dB at the common cutoff).
pub fn guitar_cabinet(
    input: &PositionedAudio,
    spec: GuitarCabinetSpec,
) -> Result<PositionedAudio, GuitarEffectError> {
    validate_guitar_cabinet_spec(spec)?;
    guitar_cabinet_buffer_plan(
        spec,
        input.buffer().frame_count(),
        input.buffer().channel_count(),
    )?;
    let mut current = apply_filter(
        input,
        BiquadKind::HighPass,
        spec.low_cut_hz,
        CABINET_LOWPASS_Q,
        0.0,
        1.0,
        spec.sample_rate,
    )?;
    current = apply_filter(
        &current,
        BiquadKind::Peaking,
        spec.resonance_hz,
        CABINET_RESONANCE_Q,
        spec.resonance_gain_db,
        1.0,
        spec.sample_rate,
    )?;
    current = apply_filter(
        &current,
        BiquadKind::Peaking,
        spec.mid_hz,
        CABINET_MID_Q,
        spec.mid_gain_db,
        1.0,
        spec.sample_rate,
    )?;
    current = apply_filter(
        &current,
        BiquadKind::LowPass,
        spec.high_cut_hz,
        CABINET_LOWPASS_Q,
        0.0,
        1.0,
        spec.sample_rate,
    )?;
    apply_filter(
        &current,
        BiquadKind::LowPass,
        spec.high_cut_hz,
        CABINET_LOWPASS_Q,
        0.0,
        1.0,
        spec.sample_rate,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::{AudioBuffer, FramePosition};

    fn rate(hz: u32) -> SampleRate {
        SampleRate::new(hz).unwrap()
    }

    fn amp(kind: GuitarAmpKind, rate: SampleRate) -> GuitarAmpSpec {
        GuitarAmpSpec {
            kind,
            drive: 3.0,
            bass_db: 0.0,
            mid_db: 0.0,
            treble_db: 0.0,
            master_db: 0.0,
            oversample_factor: if kind == GuitarAmpKind::Clean { 1 } else { 2 },
            sample_rate: rate,
        }
    }

    fn cabinet(rate: SampleRate) -> GuitarCabinetSpec {
        GuitarCabinetSpec {
            low_cut_hz: 80.0,
            resonance_hz: 120.0,
            resonance_gain_db: 2.0,
            mid_hz: 2_000.0,
            mid_gain_db: 2.0,
            high_cut_hz: 5_000.0,
            sample_rate: rate,
        }
    }

    fn sine(
        rate_hz: u32,
        frames: usize,
        channels: usize,
        hz: f64,
        amplitude: f64,
    ) -> PositionedAudio {
        let rate = rate(rate_hz);
        let channels = (0..channels)
            .map(|_| {
                (0..frames)
                    .map(|i| {
                        Sample::from_f64(
                            amplitude
                                * (2.0 * core::f64::consts::PI * hz * i as f64 / rate.get() as f64)
                                    .sin(),
                        )
                        .unwrap()
                    })
                    .collect()
            })
            .collect();
        PositionedAudio::new(
            FramePosition::new(37),
            AudioBuffer::from_channels(channels).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn amp_and_cabinet_preserve_position_dimensions_and_channel_independence() {
        let input = sine(48_000, 4_096, 2, 440.0, 0.1);
        let out = guitar_amp(&input, amp(GuitarAmpKind::Tanh, rate(48_000))).unwrap();
        assert_eq!(out.start(), input.start());
        assert_eq!(out.buffer().frame_count(), input.buffer().frame_count());
        assert_eq!(out.buffer().channel_count(), 2);
        let cabinet = guitar_cabinet(&out, cabinet(rate(48_000))).unwrap();
        assert_eq!(cabinet.start(), input.start());
        assert_eq!(cabinet.buffer().frame_count(), input.buffer().frame_count());
        assert_eq!(cabinet.buffer().channel_count(), 2);
    }

    #[test]
    fn clean_amp_is_linear_for_small_signals_and_nonlinear_kinds_generate_harmonics() {
        let rate = rate(48_000);
        let quiet = sine(48_000, 48_000, 1, 250.0, 0.015);
        let louder = sine(48_000, 48_000, 1, 250.0, 0.03);
        let clean_quiet = guitar_amp(
            &quiet,
            GuitarAmpSpec {
                drive: 1.0,
                ..amp(GuitarAmpKind::Clean, rate)
            },
        )
        .unwrap();
        let clean_louder = guitar_amp(
            &louder,
            GuitarAmpSpec {
                drive: 1.0,
                ..amp(GuitarAmpKind::Clean, rate)
            },
        )
        .unwrap();
        // Ignore filter startup and allow accumulated Q4.28 quantization error.
        let quiet_samples = &clean_quiet.buffer().channel(0).unwrap()[9_600..];
        let louder_samples = &clean_louder.buffer().channel(0).unwrap()[9_600..];
        let max_linearity_error = quiet_samples
            .iter()
            .zip(louder_samples)
            .map(|(small, large)| (large.to_f64() - 2.0 * small.to_f64()).abs())
            .fold(0.0, f64::max);
        assert!(
            max_linearity_error < 2.0e-7,
            "Q4.28-aware linearity error: {max_linearity_error}"
        );
        let clean_fundamental = projected_amplitude(quiet_samples, 250.0, 48_000.0);
        let clean_third = projected_amplitude(quiet_samples, 750.0, 48_000.0);
        assert!(
            clean_third / clean_fundamental < 1.0e-4,
            "clean-path harmonic leakage"
        );

        let nonlinear = guitar_amp(
            &louder,
            GuitarAmpSpec {
                drive: 6.0,
                oversample_factor: 4,
                ..amp(GuitarAmpKind::Tanh, rate)
            },
        )
        .unwrap();
        let output = &nonlinear.buffer().channel(0).unwrap()[9_600..];
        let fundamental = projected_amplitude(output, 250.0, 48_000.0);
        let third_harmonic = projected_amplitude(output, 750.0, 48_000.0);
        assert!(fundamental > 0.01);
        assert!(
            third_harmonic / fundamental > 0.001,
            "third harmonic ratio {}",
            third_harmonic / fundamental
        );
    }

    fn projected_amplitude(samples: &[Sample], frequency: f64, sample_rate: f64) -> f64 {
        let (mut real, mut imaginary) = (0.0, 0.0);
        for (frame, sample) in samples.iter().enumerate() {
            let phase = 2.0 * core::f64::consts::PI * frequency * frame as f64 / sample_rate;
            real += sample.to_f64() * phase.cos();
            imaginary -= sample.to_f64() * phase.sin();
        }
        2.0 * real.hypot(imaginary) / samples.len() as f64
    }

    #[test]
    fn stereo_amp_and_cabinet_channels_match_independent_mono_processing() {
        let rate = rate(48_000);
        let left = sine(48_000, 16_384, 1, 330.0, 0.18);
        let right = sine(48_000, 16_384, 1, 880.0, 0.11);
        let stereo = PositionedAudio::new(
            FramePosition::new(37),
            AudioBuffer::from_channels(vec![
                left.buffer().channel(0).unwrap().to_vec(),
                right.buffer().channel(0).unwrap().to_vec(),
            ])
            .unwrap(),
        )
        .unwrap();
        let amp_spec = amp(GuitarAmpKind::Tanh, rate);
        let amp_stereo = guitar_amp(&stereo, amp_spec).unwrap();
        let amp_left = guitar_amp(&left, amp_spec).unwrap();
        let amp_right = guitar_amp(&right, amp_spec).unwrap();
        assert_eq!(
            amp_stereo.buffer().channel(0).unwrap(),
            amp_left.buffer().channel(0).unwrap()
        );
        assert_eq!(
            amp_stereo.buffer().channel(1).unwrap(),
            amp_right.buffer().channel(0).unwrap()
        );

        let cab_spec = cabinet(rate);
        let cab_stereo = guitar_cabinet(&stereo, cab_spec).unwrap();
        let cab_left = guitar_cabinet(&left, cab_spec).unwrap();
        let cab_right = guitar_cabinet(&right, cab_spec).unwrap();
        assert_eq!(
            cab_stereo.buffer().channel(0).unwrap(),
            cab_left.buffer().channel(0).unwrap()
        );
        assert_eq!(
            cab_stereo.buffer().channel(1).unwrap(),
            cab_right.buffer().channel(0).unwrap()
        );
    }

    #[test]
    fn cabinet_reduces_high_frequency_energy_and_is_deterministic() {
        let input = sine(48_000, 48_000, 1, 8_000.0, 0.2);
        let spec = cabinet(rate(48_000));
        let a = guitar_cabinet(&input, spec).unwrap();
        let b = guitar_cabinet(&input, spec).unwrap();
        assert_eq!(a, b);
        let input_rms = input
            .buffer()
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64().powi(2))
            .sum::<f64>()
            .sqrt();
        let output_rms = a
            .buffer()
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64().powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(output_rms < input_rms * 0.2);
    }

    #[test]
    fn invalid_settings_and_oversized_amp_plan_fail_early() {
        let mut spec = amp(GuitarAmpKind::Clean, rate(48_000));
        spec.oversample_factor = 2;
        assert!(validate_guitar_amp_spec(spec).is_err());
        spec = amp(GuitarAmpKind::Clean, rate(48_000));
        spec.mid_db = 13.0;
        assert!(validate_guitar_amp_spec(spec).is_err());
        spec = amp(GuitarAmpKind::HardClip, rate(48_000));
        assert!(guitar_amp_buffer_plan(spec, usize::MAX, 2).is_err());
        let mut cabinet = cabinet(rate(48_000));
        cabinet.high_cut_hz = 24_000.0;
        assert!(validate_guitar_cabinet_spec(cabinet).is_err());
    }

    #[test]
    fn high_gain_amp_reports_q4_28_rail_samples_in_its_output() {
        let input = sine(48_000, 4_096, 1, 220.0, 2.0);
        let output = guitar_amp(
            &input,
            GuitarAmpSpec {
                kind: GuitarAmpKind::HardClip,
                drive: 12.0,
                bass_db: 12.0,
                mid_db: 12.0,
                treble_db: 12.0,
                master_db: 12.0,
                oversample_factor: 1,
                sample_rate: rate(48_000),
            },
        )
        .unwrap();
        let endpoints = output
            .buffer()
            .channel(0)
            .unwrap()
            .iter()
            .filter(|sample| matches!(sample.raw(), i32::MIN | i32::MAX))
            .count();
        assert!(
            endpoints > 0,
            "high-gain fixture should reach the Q4.28 rails"
        );
    }
}
