#[path = "../../../functone-core/tests/exact_vectors.rs"]
mod exact_vectors;
use functone_core::{FrameCount, Sample, SampleRate};
use functone_dsp::{SineSpec, sine};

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
}
