use functone_core::Sample;

pub fn verify_exact_vectors() {
    // Expected values are derived from Q4.28 scale and ties-to-even rules.
    let half = Sample::from_raw(1 << 27);
    assert_eq!(Sample::ONE.raw(), 268_435_456);
    assert_eq!(Sample::NEG_ONE.raw(), -268_435_456);
    assert_eq!(Sample::from_raw(3).saturating_mul(half).raw(), 2); // 1.5 -> even 2
    assert_eq!(Sample::from_raw(-3).saturating_mul(half).raw(), -2); // -1.5 -> even -2
    assert_eq!(Sample::from_raw(5).saturating_mul(half).raw(), 2); // 2.5 -> even 2
    assert_eq!(Sample::from_raw(-5).saturating_mul(half).raw(), -2);
    assert_eq!(Sample::MAX.saturating_add(Sample::ONE).raw(), i32::MAX);
    assert_eq!(Sample::MIN.saturating_sub(Sample::ONE).raw(), i32::MIN);
    assert_eq!(Sample::from_pcm16(i16::MIN).raw(), -268_435_456);
    assert_eq!(Sample::from_pcm16(i16::MAX).to_pcm16(), i16::MAX);
    assert_eq!(Sample::from_pcm24(-8_388_608).unwrap().raw(), -268_435_456);
    assert_eq!(Sample::from_pcm24(8_388_607).unwrap().to_pcm24(), 8_388_607);
    assert_eq!(Sample::from_raw(4_096).to_pcm16(), 0); // 0.5 tie rounds to even zero
    assert_eq!(Sample::from_raw(12_288).to_pcm16(), 2); // 1.5 tie rounds to even two
}

#[test]
fn exact_contract_vectors() {
    verify_exact_vectors();
}
