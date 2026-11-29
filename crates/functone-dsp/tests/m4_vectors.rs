use functone_core::FrameCount;
use functone_dsp::{ControlSignal, white_noise};

/// Fixed specification-derived vectors shared by native test runs and the
/// WASI smoke executable. These assert the documented SplitMix64 word mapping
/// and canonical control hash byte encoding.
pub fn verify_m4_exact_vectors() {
    let noise = white_noise(123, FrameCount::new(6)).expect("valid noise request");
    let raw: Vec<_> = noise
        .channel(0)
        .expect("mono output")
        .iter()
        .map(|sample| sample.raw())
        .collect();
    assert_eq!(
        raw,
        [
            -1_260_610_604,
            -100_516_631,
            -602_746_095,
            -1_345_190_900,
            -1_348_253_996,
            -1_429_835_134,
        ]
    );
    assert_eq!(
        ControlSignal::constant(1.5)
            .expect("finite constant")
            .canonical_hash(),
        [
            0xe8, 0x72, 0x88, 0x20, 0xaf, 0x23, 0x0f, 0xd2, 0x05, 0x11, 0xb0, 0x70, 0x15, 0x91,
            0xb6, 0x49, 0x36, 0xfb, 0x88, 0xc2, 0xc6, 0xa8, 0x04, 0x28, 0x32, 0x4f, 0x3a, 0x82,
            0x33, 0xea, 0x3e, 0x58,
        ]
    );
}

#[test]
fn m4_exact_vectors_match_the_documented_contract() {
    verify_m4_exact_vectors();
}
