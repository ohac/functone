#[path = "../../../functone-core/tests/exact_vectors.rs"]
mod exact_vectors;
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};
use functone_dsp::{SineSpec, gain, mix, reverse, sine};

fn main() {
    exact_vectors::verify_exact_vectors();
    let audio = sine(SineSpec {
        frequency_hz: 440.5,
        amplitude: Sample::ONE,
        frames: FrameCount::new(8),
        sample_rate: SampleRate::new(48_000).unwrap(),
        phase_cycles: 0.25,
    })
    .unwrap();
    assert_eq!(audio.channel(0).unwrap()[0], Sample::ONE);
    assert_eq!(audio.frame_count(), 8);
    let input = AudioBuffer::from_channels(vec![vec![Sample::ONE, Sample::NEG_ONE]]).unwrap();
    assert_eq!(gain(&input, Sample::ONE).unwrap(), input);
    assert_eq!(
        reverse(&input).unwrap().channel(0).unwrap(),
        &[Sample::NEG_ONE, Sample::ONE]
    );
    let positioned = PositionedAudio::new(FramePosition::new(-2), input).unwrap();
    let mixed = mix(&[positioned], &[vec![Sample::ONE]]).unwrap();
    assert_eq!(mixed.start().get(), -2);
    assert_eq!(
        mixed.buffer().channel(0).unwrap(),
        &[Sample::ONE, Sample::NEG_ONE]
    );
}
