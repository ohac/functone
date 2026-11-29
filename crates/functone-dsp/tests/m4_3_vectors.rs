use functone_core::{AudioBuffer, FrameCount, FramePosition, Sample, SampleRate};
use functone_dsp::{
    ControlSignal, SamplerInterpolation, SamplerLoop, SamplerRange, SamplerSpec, sampler,
};

/// Specification-derived identity vector: at equal rates and 1.0 playback,
/// nearest-neighbor sampling reads source frame n for output frame n.
pub fn verify_m4_3_exact_vectors() {
    let expected = [0, i32::MIN, i32::MAX, 268_435_456, -268_435_456];
    let source = AudioBuffer::from_channels(vec![
        expected.iter().copied().map(Sample::from_raw).collect(),
    ])
    .expect("valid mono PCM source");
    let rendered = sampler(
        &source,
        &ControlSignal::constant(1.0).expect("finite playback rate"),
        &ControlSignal::constant(1.0).expect("finite unity amplitude"),
        SamplerSpec {
            source_range: SamplerRange::new(0, expected.len() as u64)
                .expect("ordered source range"),
            initial_position: 0.0,
            output_start: FramePosition::new(-3),
            output_frames: FrameCount::new(expected.len() as u64),
            source_rate: SampleRate::new(48_000).expect("positive sample rate"),
            output_rate: SampleRate::new(48_000).expect("positive sample rate"),
            interpolation: SamplerInterpolation::NearestNeighbor,
            loop_mode: SamplerLoop::OneShot,
        },
    )
    .expect("valid identity sampling");
    assert_eq!(rendered.start(), FramePosition::new(-3));
    assert_eq!(
        rendered
            .buffer()
            .channel(0)
            .expect("mono rendered output")
            .iter()
            .map(|sample| sample.raw())
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn m4_3_exact_vectors_match_the_documented_contract() {
    verify_m4_3_exact_vectors();
}
