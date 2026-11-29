use functone_core::{
    AudioBuffer, FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate,
    decode_wav, encode_wav,
};
use functone_dsp::{
    AdditiveSpec, BiquadKind, BiquadSpec, CompressorSpec, ControlSignal, Knee, LimiterSpec,
    SinePartial, additive, biquad, compressor, limiter, white_noise,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn positioned(buffer: AudioBuffer, start: i64) -> PositionedAudio {
    PositionedAudio::new(FramePosition::new(start), buffer).expect("valid source extent")
}

fn write_pair(
    directory: &Path,
    name: &str,
    before: &PositionedAudio,
    after: &PositionedAudio,
    rate: SampleRate,
) {
    for (suffix, audio) in [("before", before), ("after", after)] {
        let bytes = encode_wav(audio.buffer(), rate, PcmFormat::Pcm24).expect("encode PCM24");
        fs::write(directory.join(format!("{name}-{suffix}.wav")), bytes).expect("write WAV");
    }
}

fn sample_control(values: Vec<f64>) -> ControlSignal {
    ControlSignal::samples(FramePosition::new(0), values).expect("finite control samples")
}

fn main() {
    let mut args = env::args_os().skip(1);
    let output = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("m4_4_output"));
    let optional_wav = args.next().map(PathBuf::from);
    assert!(
        args.next().is_none(),
        "usage: m4_4_dynamics OUTPUT_DIR [INPUT_PCM16_24.wav]"
    );
    fs::create_dir_all(&output).expect("create output directory");
    let rate = SampleRate::new(48_000).expect("sample rate");
    let frames = 48_000;
    let control_frames = FrameCount::new(frames as u64);

    let noise = white_noise(0x4d34_2d45_5144_594e, control_frames).expect("white noise");
    let noise = positioned(noise, 0);
    let lowpass = biquad(
        &noise,
        &ControlSignal::constant(3_000.0).unwrap(),
        &ControlSignal::constant(0.707).unwrap(),
        &ControlSignal::constant(0.0).unwrap(),
        &ControlSignal::constant(1.0).unwrap(),
        BiquadSpec {
            kind: BiquadKind::LowPass,
            sample_rate: rate,
        },
    )
    .expect("low pass");
    let highpass = biquad(
        &noise,
        &ControlSignal::constant(1_000.0).unwrap(),
        &ControlSignal::constant(0.707).unwrap(),
        &ControlSignal::constant(0.0).unwrap(),
        &ControlSignal::constant(1.0).unwrap(),
        BiquadSpec {
            kind: BiquadKind::HighPass,
            sample_rate: rate,
        },
    )
    .expect("high pass");
    write_pair(&output, "noise-lowpass", &noise, &lowpass, rate);
    write_pair(&output, "noise-highpass", &noise, &highpass, rate);

    let tone = additive(&AdditiveSpec {
        partials: vec![
            SinePartial {
                frequency_hz: 220.0,
                amplitude: Sample::from_f64(0.2).unwrap(),
                phase_cycles: 0.0,
            },
            SinePartial {
                frequency_hz: 440.0,
                amplitude: Sample::from_f64(0.2).unwrap(),
                phase_cycles: 0.0,
            },
            SinePartial {
                frequency_hz: 880.0,
                amplitude: Sample::from_f64(0.2).unwrap(),
                phase_cycles: 0.0,
            },
        ],
        frames: control_frames,
        sample_rate: rate,
    })
    .expect("multitone");
    let tone = positioned(tone, 0);
    let eq = biquad(
        &tone,
        &ControlSignal::constant(440.0).unwrap(),
        &ControlSignal::constant(1.0).unwrap(),
        &ControlSignal::constant(9.0).unwrap(),
        &ControlSignal::constant(1.0).unwrap(),
        BiquadSpec {
            kind: BiquadKind::Peaking,
            sample_rate: rate,
        },
    )
    .expect("peaking EQ");
    write_pair(&output, "peaking-eq", &tone, &eq, rate);

    let sweep = (0..frames)
        .map(|frame| 100.0 * (8_000.0_f64 / 100.0).powf(frame as f64 / (frames - 1) as f64))
        .collect();
    let sweep_output = biquad(
        &tone,
        &sample_control(sweep),
        &ControlSignal::constant(0.707).unwrap(),
        &ControlSignal::constant(0.0).unwrap(),
        &ControlSignal::constant(1.0).unwrap(),
        BiquadSpec {
            kind: BiquadKind::LowPass,
            sample_rate: rate,
        },
    )
    .expect("filter sweep");
    write_pair(&output, "filter-sweep", &tone, &sweep_output, rate);

    let dynamic_source = if let Some(path) = optional_wav {
        let bytes = fs::read(path).expect("read optional input WAV");
        let (decoded, decoded_rate, _) = decode_wav(&bytes).expect("decode PCM16/24 WAV");
        assert_eq!(
            decoded_rate, rate,
            "example input must be 48 kHz; no resampling is implicit"
        );
        positioned(decoded, 0)
    } else {
        let channels = (0..2)
            .map(|channel| {
                (0..frames)
                    .map(|frame| {
                        let carrier = (std::f64::consts::TAU
                            * (110.0 + 55.0 * channel as f64)
                            * frame as f64
                            / 48_000.0)
                            .sin();
                        let envelope = if frame % 24_000 < 12_000 { 0.75 } else { 0.08 };
                        Sample::from_f64(carrier * envelope).unwrap()
                    })
                    .collect()
            })
            .collect();
        positioned(AudioBuffer::from_channels(channels).unwrap(), 0)
    };
    let compressed = compressor(
        &dynamic_source,
        None,
        &ControlSignal::constant(-18.0).unwrap(),
        &ControlSignal::constant(3.0).unwrap(),
        CompressorSpec {
            ratio: 4.0,
            attack: FrameCount::new(120),
            release: FrameCount::new(2_400),
            knee: Knee::Soft { width_db: 6.0 },
            lookahead: FrameCount::new(240),
            external_sidechain: false,
        },
    )
    .expect("compressor");
    write_pair(&output, "compressor", &dynamic_source, &compressed, rate);

    let sidechain_samples = (0..frames / 2)
        .map(|frame| if (frame / 6_000) % 2 == 0 { 0.9 } else { 0.0 })
        .collect::<Vec<_>>();
    let sidechain = positioned(
        AudioBuffer::from_channels(vec![
            sidechain_samples
                .iter()
                .map(|v| Sample::from_f64(*v).unwrap())
                .collect(),
        ])
        .unwrap(),
        6_000,
    );
    let ducked = compressor(
        &dynamic_source,
        Some(&sidechain),
        &ControlSignal::constant(-24.0).unwrap(),
        &ControlSignal::constant(0.0).unwrap(),
        CompressorSpec {
            ratio: 8.0,
            attack: FrameCount::new(0),
            release: FrameCount::new(4_800),
            knee: Knee::Hard,
            lookahead: FrameCount::new(480),
            external_sidechain: true,
        },
    )
    .expect("sidechain compressor");
    write_pair(&output, "sidechain-ducking", &dynamic_source, &ducked, rate);

    let limited = limiter(
        &dynamic_source,
        LimiterSpec {
            ceiling_dbfs: -1.0,
            lookahead: FrameCount::new(240),
            release: FrameCount::new(4_800),
        },
    )
    .expect("sample peak limiter");
    write_pair(&output, "limiter", &dynamic_source, &limited, rate);
    eprintln!(
        "Wrote unnormalized before/after PCM24 WAV examples to {}",
        output.display()
    );
}
