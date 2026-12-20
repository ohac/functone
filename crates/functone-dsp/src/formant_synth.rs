//! Glottal-source plus time-varying parallel formant resonator vowel synthesizer.
//!
//! Combines a Rosenberg glottal pulse train (via [`crate::glottal_pulse`] when
//! vibrato is inactive, or its analytic vibrato-modulated phase generalization
//! when vibrato is enabled) with a parallel bank of time-varying 2-pole modal
//! resonators matching [`crate::resonator_bank`]'s difference equation and pole
//! damping relationship `damping_rate_per_second = π * bandwidth_hz`.

use crate::{ControlSignal, GlottalPulseError, GlottalPulseSpec, glottal_pulse};
use functone_core::{AudioBuffer, FrameCount, FramePosition, Sample, SampleRate};

/// Parameters for one vocal-tract formant resonator at a keyframe.
///
/// Matches [`crate::ResonatorMode`]'s 2-pole resonant bandpass formulation with
/// `damping_rate_per_second = π * bandwidth_hz`, so the pole radius is
/// `R = exp(-π * bandwidth_hz / sample_rate)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Formant {
    /// Formant center frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Formant 3 dB bandwidth in Hz (`damping = π * bandwidth_hz`). Must be finite and `> 0.0`.
    pub bandwidth_hz: f64,
    /// Linear resonator output gain multiplier. Must be finite.
    pub amplitude: f64,
}

/// Snapshot of vocal-tract formants at an integer frame offset.
#[derive(Clone, Debug, PartialEq)]
pub struct FormantKeyframe {
    /// Non-negative frame offset from the start of the rendered buffer.
    pub at_frame: u64,
    /// Non-empty formant list. Every keyframe in a [`FormantSynthSpec`] must
    /// have the same number of formants.
    pub formants: Vec<Formant>,
}

/// Parameters for a mono glottal-plus-formant vowel synthesizer.
///
/// Between consecutive keyframes, formant frequencies are interpolated in the
/// logarithmic domain (`f0 * (f1 / f0)^t`), while formant bandwidths and
/// amplitudes are interpolated linearly. After the final keyframe, its values
/// are held constant.
#[derive(Clone, Debug, PartialEq)]
pub struct FormantSynthSpec {
    /// Glottal fundamental frequency in Hz, in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Rosenberg glottal open quotient in `(0, 1]`.
    pub open_quotient: f64,
    /// Rosenberg glottal opening-phase skew in `(0, 1)`.
    pub skew: f64,
    /// Glottal excitation peak amplitude in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Time-varying vocal-tract formant keyframes. Must be non-empty, start at
    /// `at_frame = 0`, have strictly increasing `at_frame`, and share a
    /// consistent non-zero formant count.
    pub keyframes: Vec<FormantKeyframe>,
    /// Vibrato LFO rate in Hz (finite, `>= 0.0`; `0.0` disables vibrato).
    pub vibrato_rate_hz: f64,
    /// Relative vibrato pitch depth (`f(t) = frequency_hz * (1 + depth * sin(2π * rate * t))`).
    /// Must be finite and in `[0.0, 1.0)`; `0.0` disables vibrato.
    pub vibrato_depth: f64,
    /// Number of mono output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormantSynthError {
    InvalidFrequency,
    InvalidOpenQuotient,
    InvalidSkew,
    InvalidVibrato,
    EmptyKeyframes,
    EmptyFormants,
    FormantCountMismatch,
    InvalidKeyframeOrder,
    InvalidFormantFrequency,
    InvalidFormantBandwidth,
    InvalidFormantAmplitude,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for FormantSynthError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for FormantSynthError {}

struct ResonatorState {
    y1: f64,
    y2: f64,
}

fn map_glottal_error(err: GlottalPulseError) -> FormantSynthError {
    match err {
        GlottalPulseError::InvalidFrequency => FormantSynthError::InvalidFrequency,
        GlottalPulseError::InvalidOpenQuotient => FormantSynthError::InvalidOpenQuotient,
        GlottalPulseError::InvalidSkew => FormantSynthError::InvalidSkew,
        GlottalPulseError::InvalidPhase => FormantSynthError::InvalidFrequency,
        GlottalPulseError::NonFinite => FormantSynthError::NonFinite,
        GlottalPulseError::Allocation => FormantSynthError::Allocation,
    }
}

/// Evaluates the Rosenberg glottal flow pulse shape `g(p)` in `[0, 1]`, matching
/// [`crate::glottal_pulse`].
fn rosenberg_pulse(p: f64, t_open: f64, t_peak: f64, t_close: f64) -> f64 {
    if p < t_peak {
        let u = p / t_peak;
        u * u * (3.0 - 2.0 * u)
    } else if p < t_open {
        let v = (p - t_peak) / t_close;
        (1.0 - v * v).max(0.0)
    } else {
        0.0
    }
}

fn generate_glottal_excitation(
    spec: &FormantSynthSpec,
    frequency_control: Option<&ControlSignal>,
) -> Result<AudioBuffer, FormantSynthError> {
    let vibrato_active = spec.vibrato_depth > 0.0 && spec.vibrato_rate_hz > 0.0;
    if let Some(control) = frequency_control {
        if vibrato_active {
            return Err(FormantSynthError::InvalidVibrato);
        }
        return generate_controlled_glottal_excitation(spec, control);
    }
    if !vibrato_active {
        return glottal_pulse(GlottalPulseSpec {
            frequency_hz: spec.frequency_hz,
            open_quotient: spec.open_quotient,
            skew: spec.skew,
            amplitude: spec.amplitude,
            phase_cycles: 0.0,
            frames: spec.frames,
            sample_rate: spec.sample_rate,
        })
        .map_err(map_glottal_error);
    }

    // Validate base Rosenberg parameters consistently through `glottal_pulse`.
    glottal_pulse(GlottalPulseSpec {
        frequency_hz: spec.frequency_hz,
        open_quotient: spec.open_quotient,
        skew: spec.skew,
        amplitude: spec.amplitude,
        phase_cycles: 0.0,
        frames: FrameCount::new(0),
        sample_rate: spec.sample_rate,
    })
    .map_err(map_glottal_error)?;

    let frames = usize::try_from(spec.frames.get()).map_err(|_| FormantSynthError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| FormantSynthError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let t_open = spec.open_quotient;
    let t_peak = t_open * spec.skew;
    let t_close = t_open * (1.0 - spec.skew);
    let amplitude = spec.amplitude.to_f64();
    let vib_omega = core::f64::consts::TAU * spec.vibrato_rate_hz;
    let vib_phase_scale = spec.frequency_hz * spec.vibrato_depth / vib_omega;

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| FormantSynthError::Allocation)?;

    for n in 0..frames {
        let t = n as f64 / rate;
        // Exact integral of f(t) = f0 * (1 + depth * sin(2π * rate * t)) from 0 to t.
        let phase = spec.frequency_hz * t + vib_phase_scale * (1.0 - (vib_omega * t).cos());
        if !phase.is_finite() {
            return Err(FormantSynthError::NonFinite);
        }
        let p = phase.rem_euclid(1.0);
        let value = amplitude * rosenberg_pulse(p, t_open, t_peak, t_close);
        let sample = Sample::from_f64(value).ok_or(FormantSynthError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| FormantSynthError::Allocation)
}

fn generate_controlled_glottal_excitation(
    spec: &FormantSynthSpec,
    frequency_control: &ControlSignal,
) -> Result<AudioBuffer, FormantSynthError> {
    let frames = usize::try_from(spec.frames.get()).map_err(|_| FormantSynthError::Allocation)?;
    let rate = f64::from(spec.sample_rate.get());
    let nyquist = rate / 2.0;
    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| FormantSynthError::Allocation)?;

    let t_open = spec.open_quotient;
    let t_peak = t_open * spec.skew;
    let t_close = t_open * (1.0 - spec.skew);
    if !t_peak.is_finite() || t_peak <= 0.0 || !t_close.is_finite() || t_close <= 0.0 {
        return Err(FormantSynthError::InvalidSkew);
    }
    let amplitude = spec.amplitude.to_f64();
    let mut phase_cycles = 0.0_f64;

    for frame in 0..frames {
        let frame_i64 = i64::try_from(frame).map_err(|_| FormantSynthError::Allocation)?;
        let frequency_hz = frequency_control.value_at(FramePosition::new(frame_i64));
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 || frequency_hz >= nyquist {
            return Err(FormantSynthError::InvalidFrequency);
        }
        let phase = phase_cycles.rem_euclid(1.0);
        let value = amplitude * rosenberg_pulse(phase, t_open, t_peak, t_close);
        channel.push(Sample::from_f64(value).ok_or(FormantSynthError::NonFinite)?);
        phase_cycles += frequency_hz / rate;
        if !phase_cycles.is_finite() {
            return Err(FormantSynthError::NonFinite);
        }
    }
    AudioBuffer::from_channels(vec![channel]).map_err(|_| FormantSynthError::Allocation)
}

/// Synthesizes one mono buffer by driving a time-varying parallel 2-pole
/// formant resonator bank with a Rosenberg glottal pulse source.
///
/// Floating-point waveform generation, keyframe interpolation, and resonator
/// recursion classify this operation as `Pure`. Each output sample is quantized
/// once to signed Q4.28 using ties-to-even rounding and saturation.
pub fn formant_synth(spec: &FormantSynthSpec) -> Result<AudioBuffer, FormantSynthError> {
    formant_synth_inner(spec, None)
}

/// Synthesizes a vowel using a Note-local time-varying glottal fundamental.
/// Formant center frequencies and bandwidth keyframes remain independent of
/// this control. Existing Vibrato is rejected while the external control is
/// active so the two frequency trajectories are never combined implicitly.
/// A constant control uses the original analytic fixed-frequency path.
pub fn formant_synth_with_frequency_control(
    spec: &FormantSynthSpec,
    frequency_control: &ControlSignal,
) -> Result<AudioBuffer, FormantSynthError> {
    if spec.vibrato_depth > 0.0 && spec.vibrato_rate_hz > 0.0 {
        return Err(FormantSynthError::InvalidVibrato);
    }
    if let Some(frequency_hz) = frequency_control.constant_value() {
        let mut fixed = spec.clone();
        fixed.frequency_hz = frequency_hz;
        return formant_synth(&fixed);
    }
    let nyquist = f64::from(spec.sample_rate.get()) / 2.0;
    for frame in 0..spec.frames.get() {
        let frame = i64::try_from(frame).map_err(|_| FormantSynthError::Allocation)?;
        let frequency_hz = frequency_control.value_at(FramePosition::new(frame));
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 || frequency_hz >= nyquist {
            return Err(FormantSynthError::InvalidFrequency);
        }
    }
    let mut controlled = spec.clone();
    controlled.frequency_hz = frequency_control.value_at(FramePosition::new(0));
    formant_synth_inner(&controlled, Some(frequency_control))
}

fn formant_synth_inner(
    spec: &FormantSynthSpec,
    frequency_control: Option<&ControlSignal>,
) -> Result<AudioBuffer, FormantSynthError> {
    validate_formant_synth_spec(spec)?;
    let rate = f64::from(spec.sample_rate.get());
    let formant_count = spec.keyframes[0].formants.len();

    let frames = usize::try_from(spec.frames.get()).map_err(|_| FormantSynthError::Allocation)?;
    if frames == 0 {
        // Still validate Rosenberg boundaries via `glottal_pulse` (e.g. underflow in t_peak/t_close).
        let _ = generate_glottal_excitation(spec, frequency_control)?;
        return AudioBuffer::silence(1, 0).map_err(|_| FormantSynthError::Allocation);
    }

    let excitation = generate_glottal_excitation(spec, frequency_control)?;
    let exc_ch = excitation.channel(0).ok_or(FormantSynthError::Allocation)?;

    let mut states = Vec::new();
    states
        .try_reserve_exact(formant_count)
        .map_err(|_| FormantSynthError::Allocation)?;
    for _ in 0..formant_count {
        states.push(ResonatorState { y1: 0.0, y2: 0.0 });
    }

    let mut out_channel = Vec::new();
    out_channel
        .try_reserve_exact(frames)
        .map_err(|_| FormantSynthError::Allocation)?;

    let (mut x1, mut x2) = (0.0_f64, 0.0_f64);
    let mut seg = 0_usize;
    let last_seg = spec.keyframes.len() - 1;

    for (n, &exc_sample) in exc_ch.iter().enumerate() {
        let frame_u64 = n as u64;
        while seg < last_seg && frame_u64 >= spec.keyframes[seg + 1].at_frame {
            seg += 1;
        }

        let x = exc_sample.to_f64();
        let x_diff = x - x2;
        let mut sum = 0.0_f64;

        if seg == last_seg {
            let kf = &spec.keyframes[last_seg];
            for (state, formant) in states.iter_mut().zip(&kf.formants) {
                let omega = core::f64::consts::TAU * formant.frequency_hz / rate;
                let damping = core::f64::consts::PI * formant.bandwidth_hz;
                let radius = (-damping / rate).exp();
                let b0 = 0.5 * formant.amplitude;
                let a1 = -2.0 * radius * omega.cos();
                let a2 = radius * radius;
                let y = b0 * x_diff - a1 * state.y1 - a2 * state.y2;
                if !y.is_finite() {
                    return Err(FormantSynthError::NonFinite);
                }
                state.y2 = state.y1;
                state.y1 = y;
                sum += y;
            }
        } else {
            let kf0 = &spec.keyframes[seg];
            let kf1 = &spec.keyframes[seg + 1];
            let span = (kf1.at_frame - kf0.at_frame) as f64;
            let alpha = (frame_u64 - kf0.at_frame) as f64 / span;

            for ((state, f0), f1) in states.iter_mut().zip(&kf0.formants).zip(&kf1.formants) {
                // Logarithmic frequency interpolation, linear bandwidth and amplitude interpolation.
                let freq = f0.frequency_hz * (f1.frequency_hz / f0.frequency_hz).powf(alpha);
                let bw = f0.bandwidth_hz + (f1.bandwidth_hz - f0.bandwidth_hz) * alpha;
                let amp = f0.amplitude + (f1.amplitude - f0.amplitude) * alpha;

                let omega = core::f64::consts::TAU * freq / rate;
                let damping = core::f64::consts::PI * bw;
                let radius = (-damping / rate).exp();
                let b0 = 0.5 * amp;
                let a1 = -2.0 * radius * omega.cos();
                let a2 = radius * radius;
                let y = b0 * x_diff - a1 * state.y1 - a2 * state.y2;
                if !y.is_finite() {
                    return Err(FormantSynthError::NonFinite);
                }
                state.y2 = state.y1;
                state.y1 = y;
                sum += y;
            }
        }

        x2 = x1;
        x1 = x;

        if !sum.is_finite() {
            return Err(FormantSynthError::NonFinite);
        }
        let sample = Sample::from_f64(sum).ok_or(FormantSynthError::NonFinite)?;
        out_channel.push(sample);
    }

    AudioBuffer::from_channels(vec![out_channel]).map_err(|_| FormantSynthError::Allocation)
}

/// Validates a FormantSynth configuration without allocating or rendering
/// audio. Returns the number of Formants shared by every keyframe.
pub fn validate_formant_synth_spec(spec: &FormantSynthSpec) -> Result<usize, FormantSynthError> {
    let rate = f64::from(spec.sample_rate.get());
    let nyquist = rate / 2.0;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 || spec.frequency_hz >= nyquist {
        return Err(FormantSynthError::InvalidFrequency);
    }
    if !spec.amplitude.to_f64().is_finite() {
        return Err(FormantSynthError::NonFinite);
    }
    if !spec.open_quotient.is_finite() || spec.open_quotient <= 0.0 || spec.open_quotient > 1.0 {
        return Err(FormantSynthError::InvalidOpenQuotient);
    }
    if !spec.skew.is_finite() || spec.skew <= 0.0 || spec.skew >= 1.0 {
        return Err(FormantSynthError::InvalidSkew);
    }
    if !spec.vibrato_rate_hz.is_finite()
        || spec.vibrato_rate_hz < 0.0
        || !spec.vibrato_depth.is_finite()
        || spec.vibrato_depth < 0.0
        || spec.vibrato_depth >= 1.0
        || (spec.vibrato_depth > 0.0 && spec.frequency_hz * (1.0 + spec.vibrato_depth) >= nyquist)
    {
        return Err(FormantSynthError::InvalidVibrato);
    }
    if spec.keyframes.is_empty() {
        return Err(FormantSynthError::EmptyKeyframes);
    }
    if spec.keyframes[0].at_frame != 0 {
        return Err(FormantSynthError::InvalidKeyframeOrder);
    }
    if spec
        .keyframes
        .windows(2)
        .any(|pair| pair[0].at_frame >= pair[1].at_frame)
    {
        return Err(FormantSynthError::InvalidKeyframeOrder);
    }
    let count = spec.keyframes[0].formants.len();
    if count == 0 {
        return Err(FormantSynthError::EmptyFormants);
    }
    for keyframe in &spec.keyframes {
        if keyframe.formants.len() != count {
            return Err(FormantSynthError::FormantCountMismatch);
        }
        for formant in &keyframe.formants {
            if !formant.frequency_hz.is_finite()
                || formant.frequency_hz <= 0.0
                || formant.frequency_hz >= nyquist
            {
                return Err(FormantSynthError::InvalidFormantFrequency);
            }
            if !formant.bandwidth_hz.is_finite() || formant.bandwidth_hz <= 0.0 {
                return Err(FormantSynthError::InvalidFormantBandwidth);
            }
            if !formant.amplitude.is_finite() {
                return Err(FormantSynthError::InvalidFormantAmplitude);
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, ResonatorBankSpec,
        ResonatorMode, resonator_bank,
    };
    use functone_core::{FramePosition, FrameRange, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn vowel_a_formants() -> Vec<Formant> {
        vec![
            Formant {
                frequency_hz: 730.0,
                bandwidth_hz: 90.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 1_090.0,
                bandwidth_hz: 110.0,
                amplitude: 0.9,
            },
            Formant {
                frequency_hz: 2_440.0,
                bandwidth_hz: 170.0,
                amplitude: 0.7,
            },
        ]
    }

    fn vowel_i_formants() -> Vec<Formant> {
        vec![
            Formant {
                frequency_hz: 300.0,
                bandwidth_hz: 70.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 2_250.0,
                bandwidth_hz: 120.0,
                amplitude: 0.9,
            },
            Formant {
                frequency_hz: 3_000.0,
                bandwidth_hz: 180.0,
                amplitude: 0.7,
            },
        ]
    }

    fn base_spec() -> FormantSynthSpec {
        FormantSynthSpec {
            frequency_hz: 120.0,
            open_quotient: 0.6,
            skew: 0.7,
            amplitude: Sample::from_f64(0.15).unwrap(),
            keyframes: vec![FormantKeyframe {
                at_frame: 0,
                formants: vowel_a_formants(),
            }],
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.0,
            frames: FrameCount::new(24_000),
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn controlled_formant_vowel_is_deterministic_and_constant_control_uses_legacy_path() {
        let frames = FrameCount::new(4_800);
        let spec = base_spec();
        let fixed_control = ControlSignal::constant(spec.frequency_hz).unwrap();
        assert_eq!(
            formant_synth_with_frequency_control(&spec, &fixed_control).unwrap(),
            formant_synth(&spec).unwrap()
        );

        let curve = ControlSignal::curve(
            crate::Envelope::new(vec![
                crate::ControlPoint {
                    position: FramePosition::new(0),
                    value: 120.0,
                    interpolation: crate::Interpolation::Linear,
                },
                crate::ControlPoint {
                    position: FramePosition::new(2_400),
                    value: 240.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let mut variable_spec = spec.clone();
        variable_spec.frames = frames;
        let first = formant_synth_with_frequency_control(&variable_spec, &curve).unwrap();
        let repeated = formant_synth_with_frequency_control(&variable_spec, &curve).unwrap();
        let fixed = formant_synth(&variable_spec).unwrap();
        assert_eq!(first, repeated);
        assert_ne!(first, fixed);
        assert_eq!(first.frame_count(), frames.get() as usize);

        let mut shifted_formant = variable_spec.clone();
        shifted_formant.keyframes[0].formants[0].frequency_hz += 300.0;
        let shifted = formant_synth_with_frequency_control(&shifted_formant, &curve).unwrap();
        assert_ne!(first, shifted);
        assert_eq!(
            variable_spec.keyframes[0].formants[0].frequency_hz,
            spec.keyframes[0].formants[0].frequency_hz
        );
    }

    #[test]
    fn controlled_glottal_phase_is_continuous_at_pitch_keyframes() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(500);
        let control = ControlSignal::curve(
            crate::Envelope::new(vec![
                crate::ControlPoint {
                    position: FramePosition::new(0),
                    value: 120.0,
                    interpolation: crate::Interpolation::Linear,
                },
                crate::ControlPoint {
                    position: FramePosition::new(199),
                    value: 120.0,
                    interpolation: crate::Interpolation::Linear,
                },
                crate::ControlPoint {
                    position: FramePosition::new(200),
                    value: 240.0,
                    interpolation: crate::Interpolation::Linear,
                },
                crate::ControlPoint {
                    position: FramePosition::new(400),
                    value: 180.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let excitation = generate_controlled_glottal_excitation(&spec, &control).unwrap();
        let phase_at_200 = 120.0 * 200.0 / f64::from(spec.sample_rate.get());
        let expected = Sample::from_f64(
            spec.amplitude.to_f64()
                * rosenberg_pulse(
                    phase_at_200.rem_euclid(1.0),
                    spec.open_quotient,
                    spec.open_quotient * spec.skew,
                    spec.open_quotient * (1.0 - spec.skew),
                ),
        )
        .unwrap();
        assert_eq!(excitation.channel(0).unwrap()[200], expected);
    }

    #[test]
    fn controlled_formant_frequency_rejects_nyquist_and_active_vibrato() {
        let spec = base_spec();
        let nyquist = ControlSignal::constant(24_000.0).unwrap();
        assert_eq!(
            formant_synth_with_frequency_control(&spec, &nyquist),
            Err(FormantSynthError::InvalidFrequency)
        );

        let control = ControlSignal::constant(spec.frequency_hz).unwrap();
        let mut vibrato = spec;
        vibrato.vibrato_rate_hz = 5.0;
        vibrato.vibrato_depth = 0.02;
        assert_eq!(
            formant_synth_with_frequency_control(&vibrato, &control),
            Err(FormantSynthError::InvalidVibrato)
        );
    }

    fn band_peak_hz(
        spec_data: &crate::analysis::SpectrumData,
        rate: SampleRate,
        fft_size: usize,
        low_hz: f64,
        high_hz: f64,
    ) -> (f64, f64) {
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let low_bin = (low_hz / bin_hz).floor().max(1.0) as usize;
        let high_bin = (high_hz / bin_hz).ceil() as usize;
        let (bin, mag) = (low_bin..=high_bin)
            .map(|b| (b, spec_data.magnitudes[b]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        (bin as f64 * bin_hz, mag)
    }

    #[test]
    fn single_keyframe_vowel_produces_spectral_peaks_near_formants_and_matches_static_chain() {
        let rate = sample_rate();
        let spec = base_spec();
        let out = formant_synth(&spec).unwrap();
        assert_eq!(out.channel_count(), 1);
        assert_eq!(out.frame_count(), 24_000);

        // Exact equivalence with static GlottalPulse -> ResonatorBank when vibrato is disabled.
        let exc = glottal_pulse(GlottalPulseSpec {
            frequency_hz: spec.frequency_hz,
            open_quotient: spec.open_quotient,
            skew: spec.skew,
            amplitude: spec.amplitude,
            phase_cycles: 0.0,
            frames: spec.frames,
            sample_rate: rate,
        })
        .unwrap();
        let modes = spec.keyframes[0]
            .formants
            .iter()
            .map(|f| ResonatorMode {
                frequency_hz: f.frequency_hz,
                damping_rate_per_second: core::f64::consts::PI * f.bandwidth_hz,
                amplitude: f.amplitude,
            })
            .collect();
        let expected_static = resonator_bank(
            &exc,
            &ResonatorBankSpec {
                modes,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(out, expected_static);

        // Verify spectral peaks near F1=730, F2=1090, F3=2440 Hz.
        let fft_size = 16_384;
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + 16_384),
        )
        .unwrap();
        let spec_data = spectrum(
            &audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let (f1_hz, f1_mag) = band_peak_hz(&spec_data, rate, fft_size, 550.0, 900.0);
        let (f2_hz, f2_mag) = band_peak_hz(&spec_data, rate, fft_size, 920.0, 1_300.0);
        let (f3_hz, f3_mag) = band_peak_hz(&spec_data, rate, fft_size, 2_200.0, 2_700.0);
        let (_, valley_mag) = band_peak_hz(&spec_data, rate, fft_size, 1_550.0, 1_850.0);

        // Nearest harmonics of 120 Hz are 720, 1080, 2400 Hz -> within 65 Hz of each formant.
        assert!(
            (f1_hz - 730.0).abs() <= 65.0,
            "expected F1 peak near 730 Hz, got {f1_hz} Hz"
        );
        assert!(
            (f2_hz - 1_090.0).abs() <= 65.0,
            "expected F2 peak near 1090 Hz, got {f2_hz} Hz"
        );
        assert!(
            (f3_hz - 2_440.0).abs() <= 65.0,
            "expected F3 peak near 2440 Hz, got {f3_hz} Hz"
        );
        assert!(f1_mag > valley_mag * 2.0);
        assert!(f2_mag > valley_mag * 2.0);
        assert!(f3_mag > valley_mag);
    }

    #[test]
    fn two_keyframes_shift_formant_peaks_between_first_and_second_half() {
        let rate = sample_rate();
        let frames = 48_000_u64;
        let spec = FormantSynthSpec {
            frequency_hz: 120.0,
            open_quotient: 0.6,
            skew: 0.7,
            amplitude: Sample::from_f64(0.15).unwrap(),
            keyframes: vec![
                FormantKeyframe {
                    at_frame: 0,
                    formants: vowel_a_formants(),
                },
                FormantKeyframe {
                    at_frame: 28_000,
                    formants: vowel_i_formants(),
                },
            ],
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.0,
            frames: FrameCount::new(frames),
            sample_rate: rate,
        };

        let out = formant_synth(&spec).unwrap();
        assert_eq!(out.frame_count(), frames as usize);

        let fft_size = 8_192;
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let early_spec = spectrum(
            &audio,
            rate,
            0,
            Some(
                FrameRange::new(FramePosition::new(1_024), FramePosition::new(1_024 + 8_192))
                    .unwrap(),
            ),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let late_spec = spectrum(
            &audio,
            rate,
            0,
            Some(
                FrameRange::new(
                    FramePosition::new(34_000),
                    FramePosition::new(34_000 + 8_192),
                )
                .unwrap(),
            ),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        // F1 moves downward (/a/ ~730 Hz -> /i/ ~300 Hz).
        let (early_f1, _) = band_peak_hz(&early_spec, rate, fft_size, 200.0, 900.0);
        let (late_f1, _) = band_peak_hz(&late_spec, rate, fft_size, 200.0, 900.0);
        assert!(
            early_f1 > late_f1 + 200.0,
            "expected F1 peak to move downward: early={early_f1} Hz, late={late_f1} Hz"
        );
        assert!(
            (late_f1 - 300.0).abs() <= 70.0,
            "expected held late F1 near 300 Hz, got {late_f1} Hz"
        );

        // F2 moves upward (/a/ ~1090 Hz -> /i/ ~2250 Hz).
        let (early_f2, _) = band_peak_hz(&early_spec, rate, fft_size, 900.0, 2_500.0);
        let (late_f2, _) = band_peak_hz(&late_spec, rate, fft_size, 900.0, 2_500.0);
        assert!(
            late_f2 > early_f2 + 700.0,
            "expected F2 peak to move upward: early={early_f2} Hz, late={late_f2} Hz"
        );
        assert!(
            (late_f2 - 2_250.0).abs() <= 90.0,
            "expected held late F2 near 2250 Hz, got {late_f2} Hz"
        );

        // Vibrato modulates output deterministically and differs from unmodulated synthesis.
        let vib_spec = FormantSynthSpec {
            vibrato_rate_hz: 6.0,
            vibrato_depth: 0.03,
            frames: FrameCount::new(8_000),
            ..base_spec()
        };
        let dry_spec = FormantSynthSpec {
            frames: FrameCount::new(8_000),
            ..base_spec()
        };
        let vib_a = formant_synth(&vib_spec).unwrap();
        let vib_b = formant_synth(&vib_spec).unwrap();
        let dry = formant_synth(&dry_spec).unwrap();
        assert_eq!(vib_a, vib_b);
        assert_ne!(vib_a, dry);
    }

    #[test]
    fn rejects_invalid_keyframes_formants_and_parameters() {
        let base = base_spec();

        // Zero frames succeeds for valid spec and still validates parameters.
        let mut zero_spec = base.clone();
        zero_spec.frames = FrameCount::new(0);
        let empty = formant_synth(&zero_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        // Empty keyframes.
        let mut s = base.clone();
        s.keyframes = vec![];
        assert_eq!(formant_synth(&s), Err(FormantSynthError::EmptyKeyframes));

        // Empty formants inside keyframe.
        let mut s = base.clone();
        s.keyframes = vec![FormantKeyframe {
            at_frame: 0,
            formants: vec![],
        }];
        assert_eq!(formant_synth(&s), Err(FormantSynthError::EmptyFormants));

        // Formant count mismatch across keyframes.
        let mut s = base.clone();
        s.keyframes = vec![
            FormantKeyframe {
                at_frame: 0,
                formants: vowel_a_formants(),
            },
            FormantKeyframe {
                at_frame: 1_000,
                formants: vowel_i_formants()[..2].to_vec(),
            },
        ];
        assert_eq!(
            formant_synth(&s),
            Err(FormantSynthError::FormantCountMismatch)
        );

        // First keyframe not at frame 0.
        let mut s = base.clone();
        s.keyframes = vec![FormantKeyframe {
            at_frame: 10,
            formants: vowel_a_formants(),
        }];
        assert_eq!(
            formant_synth(&s),
            Err(FormantSynthError::InvalidKeyframeOrder)
        );

        // Non-monotonic (duplicate and decreasing) at_frame.
        for second_frame in [0_u64, 500] {
            let mut s = base.clone();
            s.keyframes = vec![
                FormantKeyframe {
                    at_frame: 0,
                    formants: vowel_a_formants(),
                },
                FormantKeyframe {
                    at_frame: 1_000,
                    formants: vowel_i_formants(),
                },
                FormantKeyframe {
                    at_frame: second_frame,
                    formants: vowel_a_formants(),
                },
            ];
            assert_eq!(
                formant_synth(&s),
                Err(FormantSynthError::InvalidKeyframeOrder)
            );
        }
        let mut dup = base.clone();
        dup.keyframes = vec![
            FormantKeyframe {
                at_frame: 0,
                formants: vowel_a_formants(),
            },
            FormantKeyframe {
                at_frame: 0,
                formants: vowel_i_formants(),
            },
        ];
        assert_eq!(
            formant_synth(&dup),
            Err(FormantSynthError::InvalidKeyframeOrder)
        );

        // Invalid fundamental frequency, open_quotient, skew.
        for bad_f in [f64::NAN, f64::INFINITY, -10.0, 0.0, 24_000.0] {
            let mut s = base.clone();
            s.frequency_hz = bad_f;
            assert_eq!(formant_synth(&s), Err(FormantSynthError::InvalidFrequency));
        }
        for bad_oq in [f64::NAN, 0.0, -0.1, 1.1] {
            let mut s = base.clone();
            s.open_quotient = bad_oq;
            assert_eq!(
                formant_synth(&s),
                Err(FormantSynthError::InvalidOpenQuotient)
            );
        }
        for bad_skew in [f64::NAN, 0.0, 1.0, -0.5] {
            let mut s = base.clone();
            s.skew = bad_skew;
            assert_eq!(formant_synth(&s), Err(FormantSynthError::InvalidSkew));
        }

        // Invalid vibrato.
        for (rate_hz, depth) in [
            (-1.0, 0.0),
            (f64::NAN, 0.0),
            (5.0, -0.01),
            (5.0, 1.0),
            (5.0, f64::INFINITY),
        ] {
            let mut s = base.clone();
            s.vibrato_rate_hz = rate_hz;
            s.vibrato_depth = depth;
            assert_eq!(formant_synth(&s), Err(FormantSynthError::InvalidVibrato));
        }

        // Invalid formant parameters.
        for bad_ff in [f64::NAN, 0.0, -50.0, 24_000.0] {
            let mut s = base.clone();
            s.keyframes[0].formants[0].frequency_hz = bad_ff;
            assert_eq!(
                formant_synth(&s),
                Err(FormantSynthError::InvalidFormantFrequency)
            );
        }
        for bad_bw in [f64::NAN, f64::INFINITY, 0.0, -10.0] {
            let mut s = base.clone();
            s.keyframes[0].formants[0].bandwidth_hz = bad_bw;
            assert_eq!(
                formant_synth(&s),
                Err(FormantSynthError::InvalidFormantBandwidth)
            );
        }
        for bad_amp in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut s = base.clone();
            s.keyframes[0].formants[0].amplitude = bad_amp;
            assert_eq!(
                formant_synth(&s),
                Err(FormantSynthError::InvalidFormantAmplitude)
            );
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(1_024);
        spec.keyframes.push(FormantKeyframe {
            at_frame: 512,
            formants: vowel_i_formants(),
        });
        spec.vibrato_rate_hz = 5.0;
        spec.vibrato_depth = 0.02;

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::FormantSynth(spec.clone()), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::FormantSynth(spec.clone()), 0, 1)
            .unwrap();
        assert_eq!(
            graph.intrinsic_reproducibility(1),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((1, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((1, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(0));
        assert_eq!(uncached.buffer(), &formant_synth(&spec).unwrap());

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((1, 0), spec.sample_rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((1, 0), spec.sample_rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(cache.stats().renders, 1);

        let before_env = cache.stats().renders;
        graph
            .render_cached((1, 0), spec.sample_rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let mut variants = Vec::new();
        let mut s = spec.clone();
        s.frequency_hz = 150.0;
        variants.push(s);
        let mut s = spec.clone();
        s.open_quotient = 0.8;
        variants.push(s);
        let mut s = spec.clone();
        s.skew = 0.5;
        variants.push(s);
        let mut s = spec.clone();
        s.amplitude = Sample::from_f64(0.1).unwrap();
        variants.push(s);
        let mut s = spec.clone();
        s.vibrato_rate_hz = 7.0;
        variants.push(s);
        let mut s = spec.clone();
        s.vibrato_depth = 0.05;
        variants.push(s);
        let mut s = spec.clone();
        s.keyframes[1].at_frame = 700;
        variants.push(s);
        let mut s = spec.clone();
        s.keyframes[0].formants[0].frequency_hz = 650.0;
        variants.push(s);
        let mut s = spec.clone();
        s.keyframes[0].formants[0].bandwidth_hz = 140.0;
        variants.push(s);
        let mut s = spec.clone();
        s.keyframes[0].formants[0].amplitude = 0.5;
        variants.push(s);
        let mut s = spec.clone();
        s.frames = FrameCount::new(1_025);
        variants.push(s);
        let mut s = spec.clone();
        s.sample_rate = SampleRate::new(44_100).unwrap();
        variants.push(s);

        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::FormantSynth(variant.clone()), 0, 1)
                .unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.keyframes.clear();
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::FormantSynth(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
