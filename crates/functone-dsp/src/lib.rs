//! Portable DSP crate; processing is introduced in a later milestone.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SineSpec {
    pub frequency_hz: f64,
    pub amplitude: Sample,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    pub phase_cycles: f64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SineError {
    InvalidFrequency,
    InvalidAmplitude,
}

/// Generates one mono sine buffer. Floating point evaluation is classified Pure.
pub fn sine(spec: SineSpec) -> Result<AudioBuffer, SineError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite()
        || spec.frequency_hz < 0.0
        || spec.frequency_hz >= rate / 2.0
        || !spec.phase_cycles.is_finite()
    {
        return Err(SineError::InvalidFrequency);
    }
    let frames = usize::try_from(spec.frames.get()).map_err(|_| SineError::InvalidAmplitude)?;
    let mut out = AudioBuffer::silence(1, frames).map_err(|_| SineError::InvalidAmplitude)?;
    let channel = out.channel_mut(0).expect("one channel was constructed");
    for (n, sample) in channel.iter_mut().enumerate() {
        let phase =
            core::f64::consts::TAU * (spec.phase_cycles + spec.frequency_hz * n as f64 / rate);
        *sample = Sample::from_f64(spec.amplitude.to_f64() * phase.sin())
            .ok_or(SineError::InvalidAmplitude)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_metadata_is_available() {
        assert_eq!(env!("CARGO_PKG_NAME"), "functone-dsp");
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
    }
    #[test]
    fn sine_length_amplitude_and_fractional_frequency() {
        let a = sine(SineSpec {
            frequency_hz: 440.5,
            amplitude: Sample::ONE,
            frames: FrameCount::new(100),
            sample_rate: SampleRate::new(48_000).unwrap(),
            phase_cycles: 0.25,
        })
        .unwrap();
        assert_eq!(a.frame_count(), 100);
        assert_eq!(a.channel_count(), 1);
        assert_eq!(a.channel(0).unwrap()[0], Sample::ONE);
    }
    #[test]
    fn rejects_invalid_frequency() {
        let spec = SineSpec {
            frequency_hz: f64::NAN,
            amplitude: Sample::ONE,
            frames: FrameCount::new(1),
            sample_rate: SampleRate::new(48_000).unwrap(),
            phase_cycles: 0.0,
        };
        assert_eq!(sine(spec), Err(SineError::InvalidFrequency));
    }
}
