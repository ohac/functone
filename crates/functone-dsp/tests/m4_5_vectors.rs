use functone_core::{AudioBuffer, FramePosition, PositionedAudio, Sample};
use functone_dsp::analysis::{AnalysisData, peak_normalize, peak_statistics, waveform_reduce};

/// Integer vectors derived directly from the Q4.28 nearest-even and
/// saturation rules; shared by Native Debug/Release and WASI smoke builds.
pub fn verify_m4_5_exact_vectors() {
    let audio = PositionedAudio::new(
        FramePosition::new(-2),
        AudioBuffer::from_channels(vec![
            vec![i32::MIN, 1 << 28, i32::MAX]
                .into_iter()
                .map(Sample::from_raw)
                .collect(),
        ])
        .expect("valid one-channel vector"),
    )
    .expect("valid positioned vector");
    let peaks = peak_statistics(&audio, None).expect("exact peak scan");
    let channel = &peaks.channels[0];
    assert_eq!(channel.minimum, Some(Sample::MIN));
    assert_eq!(channel.maximum, Some(Sample::MAX));
    assert_eq!(channel.maximum_absolute_raw, Some(1_u64 << 31));
    assert_eq!(channel.first_peak_frame, Some(FramePosition::new(-2)));
    assert_eq!(channel.above_nominal_full_scale_samples, 2);
    assert_eq!(channel.internal_min_endpoint_samples, 1);
    assert_eq!(channel.internal_max_endpoint_samples, 1);
    assert_eq!(
        AnalysisData::Peaks(peaks.clone()).canonical_hash(),
        [
            0xa4, 0x63, 0x5d, 0x25, 0x1d, 0xfd, 0xd0, 0xb9, 0x8e, 0x92, 0xe8, 0xf1, 0xff, 0x1a,
            0x82, 0x27, 0xfe, 0x6b, 0xd6, 0x27, 0xd6, 0x57, 0xae, 0xfa, 0x7f, 0x0a, 0x7e, 0x60,
            0x03, 0xe7, 0xc0, 0x07,
        ]
    );

    let (normalized, info) = peak_normalize(&audio, Sample::from_raw(1 << 27))
        .expect("exact rational peak normalization");
    assert_eq!(info.source_peak_absolute_raw, 1_u64 << 31);
    assert_eq!(info.scale_numerator, 1 << 27);
    assert_eq!(info.scale_denominator, 1_u64 << 31);
    assert_eq!(
        normalized
            .buffer()
            .channel(0)
            .expect("normalized channel")
            .iter()
            .map(|v| v.raw())
            .collect::<Vec<_>>(),
        [-(1 << 27), 1 << 24, 1 << 27],
    );

    let waveform = waveform_reduce(&audio, 0, None, 2).expect("exact waveform bins");
    assert_eq!(waveform.bins.len(), 2);
    assert_eq!(waveform.bins[0].range.start(), FramePosition::new(-2));
    assert_eq!(waveform.bins[0].range.end(), FramePosition::new(0));
    assert_eq!(waveform.bins[0].minimum, Sample::MIN);
    assert_eq!(waveform.bins[0].maximum, Sample::from_raw(1 << 28));
    assert_eq!(waveform.bins[1].minimum, Sample::MAX);
    assert_eq!(waveform.bins[1].maximum, Sample::MAX);
}

#[test]
fn m4_5_exact_vectors_match_documented_integer_contract() {
    verify_m4_5_exact_vectors();
}
