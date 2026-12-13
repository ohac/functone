#[path = "../../../functone-core/tests/exact_vectors.rs"]
mod exact_vectors;
#[path = "../../../functone-seq/tests/m4_2_vectors.rs"]
mod m4_2_vectors;
#[path = "../../../functone-dsp/tests/m4_3_vectors.rs"]
mod m4_3_vectors;
#[path = "../../../functone-dsp/tests/m4_5_vectors.rs"]
mod m4_5_vectors;
#[path = "../../../functone-dsp/tests/m4_vectors.rs"]
mod m4_vectors;
#[path = "../../../functone-dsp/tests/mp2c_vectors.rs"]
mod mp2c_vectors;
use functone_analysis::loudness::analyze as analyze_loudness_true_peak;
use functone_analysis::spectral::{
    SpectralExtras, SpectralOptions, TemporalDetail, analyze_spectral_extended,
};
use functone_core::{
    AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate, content_hash,
};
use functone_dsp::{
    AudioGraph, AudioOp, MemoryRenderCache, Reproducibility, SineSpec, gain, mix, reverse, sine,
};
use std::sync::Arc;

fn main() {
    exact_vectors::verify_exact_vectors();
    m4_vectors::verify_m4_exact_vectors();
    m4_3_vectors::verify_m4_3_exact_vectors();
    m4_5_vectors::verify_m4_5_exact_vectors();
    mp2c_vectors::verify_mp2c_oscillator_vectors();
    m4_2_vectors::verify_m4_2_exact_vectors();
    verify_portable_spectral_analysis();
    verify_portable_loudness_true_peak();
    let hash_audio = AudioBuffer::silence(1, 1).unwrap();
    assert_eq!(
        content_hash(&hash_audio, SampleRate::new(48_000).unwrap()),
        [
            0xaa, 0x72, 0x11, 0x2e, 0xc4, 0x76, 0xee, 0xf7, 0x06, 0xe2, 0x0e, 0x0c, 0x89, 0x83,
            0xcb, 0x97, 0xdb, 0xb0, 0xfc, 0xe0, 0x92, 0x3c, 0x11, 0xf3, 0xaa, 0x68, 0x87, 0x9d,
            0x2c, 0x9f, 0xd3, 0xbe
        ]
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
    let input = AudioBuffer::from_channels(vec![vec![Sample::ONE, Sample::NEG_ONE]]).unwrap();
    let expected_input = input.clone();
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
    let mut graph = AudioGraph::default();
    graph
        .add_node(1, AudioOp::Source(Arc::new(mixed)), 0, 1)
        .unwrap();
    graph.add_node(2, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
    graph.connect(1, 0, 2, 0).unwrap();
    graph.add_node(3, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
    graph.connect(1, 0, 3, 0).unwrap();
    assert_eq!(
        graph.effective_reproducibility((2, 0)),
        Ok(Reproducibility::Exact)
    );
    let mut cache = MemoryRenderCache::default();
    let node_output = graph
        .render_cached(
            (2, 0),
            SampleRate::new(48_000).unwrap(),
            "wasm-smoke",
            &mut cache,
        )
        .unwrap();
    let second_root = graph
        .render_cached(
            (3, 0),
            SampleRate::new(48_000).unwrap(),
            "wasm-smoke",
            &mut cache,
        )
        .unwrap();
    assert_eq!(node_output.start().get(), -2);
    assert_eq!(node_output.buffer(), &expected_input);
    assert_eq!(second_root.buffer(), &expected_input);
    assert!(
        cache.stats().hits > 0,
        "shared multi-root evaluation should reuse the Source node"
    );
}

fn verify_portable_loudness_true_peak() {
    let rate = 48_000;
    let audio = AudioBuffer::from_channels(vec![
        (0..rate)
            .map(|frame| {
                Sample::from_f64(
                    0.25 * (2.0 * core::f64::consts::PI * 997.0 * f64::from(frame)
                        / f64::from(rate))
                    .sin(),
                )
                .unwrap()
            })
            .collect(),
    ])
    .unwrap();
    let measured =
        analyze_loudness_true_peak(&audio, 0..u64::from(rate), rate, true, true, None).unwrap();
    assert!(measured.loudness.unwrap().integrated_lufs.is_some());
    assert!(measured.true_peak.unwrap().maximum_true_peak > 0.0);
}

fn verify_portable_spectral_analysis() {
    let audio = AudioBuffer::from_channels(vec![
        (0..256)
            .map(|frame| {
                Sample::from_f64(
                    0.25 * (2.0 * core::f64::consts::PI * 8.0 * f64::from(frame) / 256.0).sin(),
                )
                .unwrap()
            })
            .collect(),
    ])
    .unwrap();
    let result = analyze_spectral_extended(
        &audio,
        0..256,
        48_000,
        SpectralOptions {
            fft_size: 256,
            hop_frames: 128,
            ..SpectralOptions::default()
        },
        SpectralExtras {
            include_features: true,
            temporal_interval_frames: Some(128),
            temporal_detail: TemporalDetail::Compact,
        },
    )
    .unwrap();
    assert_eq!(result.fft_window_count, 1);
    assert!(result.total_power.unwrap() > 0.0);
    assert!(result.features.unwrap().summary.centroid_hz.is_some());
    assert_eq!(result.temporal.unwrap().rows.len(), 2);
}
