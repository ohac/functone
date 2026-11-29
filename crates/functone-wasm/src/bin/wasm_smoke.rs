use functone_core::{FrameCount, Q28_SCALE, Sample, SampleRate};
use functone_dsp::{SineSpec, sine};

fn main() {
    assert_eq!(
        Sample::from_raw(3)
            .saturating_mul(Sample::from_raw(Q28_SCALE as i32 / 2))
            .raw(),
        2
    );
    assert_eq!(
        Sample::from_raw(i32::MAX).saturating_add(Sample::ONE).raw(),
        i32::MAX
    );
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
