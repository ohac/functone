use functone_core::{AudioBuffer, FrameCount, PcmFormat, Sample, SampleRate, encode_wav};
use functone_dsp::presets::{
    gm::GmPresetId,
    sources::{karplus_nylon, karplus_steel},
};
use functone_dsp::{KarplusStrongSpec, PluckedStringSpec, karplus_strong, plucked_string};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const PROGRAMS: [(u8, GmPresetId, &str); 8] = [
    (25, GmPresetId::AcousticGuitarNylon, "nylon"),
    (26, GmPresetId::AcousticGuitarSteel, "steel"),
    (27, GmPresetId::ElectricGuitarJazz, "jazz"),
    (28, GmPresetId::ElectricGuitarClean, "clean"),
    (29, GmPresetId::ElectricGuitarMuted, "muted"),
    (33, GmPresetId::AcousticBass, "acoustic_bass"),
    (34, GmPresetId::ElectricBassFinger, "finger_bass"),
    (35, GmPresetId::ElectricBassPick, "pick_bass"),
];
const RATES: [u32; 3] = [44_100, 48_000, 96_000];
const GUITAR_NOTES: [u8; 4] = [40, 52, 64, 76];
const BASS_NOTES: [u8; 4] = [28, 33, 40, 52];
const VELOCITIES: [f64; 4] = [0.25, 0.55, 0.85, 1.0];

fn notes(program: u8) -> &'static [u8] {
    if program >= 33 {
        &BASS_NOTES
    } else {
        &GUITAR_NOTES
    }
}

fn hz(note: u8) -> f64 {
    440.0 * 2.0_f64.powf((f64::from(note) - 69.0) / 12.0)
}

fn rms(samples: &[Sample]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples
        .iter()
        .map(|sample| {
            let value = sample.to_f64();
            value * value
        })
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt()
}

fn pitch(samples: &[Sample], expected: f64, rate: u32) -> (f64, f64, f64) {
    let start = (rate as usize / 10).min(samples.len());
    let end = (rate as usize / 5).min(samples.len());
    let window = samples.get(start..end).unwrap_or(&[]);
    let expected_lag = f64::from(rate) / expected;
    if window.len() < 16 || expected_lag < 2.0 {
        return (0.0, 0.0, 0.0);
    }
    let mean = window.iter().map(|sample| sample.to_f64()).sum::<f64>() / window.len() as f64;
    let min_lag = (expected_lag * 0.92).floor().max(1.0) as usize;
    let max_lag = (expected_lag * 1.08).ceil() as usize;
    let mut best = (0_usize, 0.0_f64);
    for lag in min_lag..=max_lag.min(window.len() / 2) {
        let pairs = window.len() - lag;
        let mut cross = 0.0;
        let mut left = 0.0;
        let mut right = 0.0;
        for index in 0..pairs {
            let a = window[index].to_f64() - mean;
            let b = window[index + lag].to_f64() - mean;
            cross += a * b;
            left += a * a;
            right += b * b;
        }
        let corr = if left > 0.0 && right > 0.0 {
            cross / (left * right).sqrt()
        } else {
            0.0
        };
        if corr > best.1 {
            best = (lag, corr);
        }
    }
    if best.0 == 0 {
        return (0.0, 0.0, best.1);
    }
    let measured = f64::from(rate) / best.0 as f64;
    (measured, 1200.0 * (measured / expected).log2(), best.1)
}

fn harmonic_ratios(samples: &[Sample], expected: f64, rate: u32) -> [f64; 7] {
    let start = (rate as usize / 10).min(samples.len());
    let end = (rate as usize / 5).min(samples.len());
    let window = samples.get(start..end).unwrap_or(&[]);
    if window.is_empty() {
        return [f64::NEG_INFINITY; 7];
    }
    let mean = window.iter().map(|sample| sample.to_f64()).sum::<f64>() / window.len() as f64;
    let mut powers = [0.0_f64; 8];
    for harmonic in 1..=8 {
        let frequency = expected * harmonic as f64;
        if frequency >= f64::from(rate) * 0.5 {
            continue;
        }
        let mut real = 0.0;
        let mut imaginary = 0.0;
        for (index, sample) in window.iter().enumerate() {
            let phase = core::f64::consts::TAU * frequency * index as f64 / f64::from(rate);
            let value = sample.to_f64() - mean;
            real += value * phase.cos();
            imaginary -= value * phase.sin();
        }
        powers[harmonic - 1] = real * real + imaginary * imaginary;
    }
    let reference = powers[0].max(f64::MIN_POSITIVE);
    std::array::from_fn(|index| {
        let ratio = powers[index + 1] / reference;
        if ratio > 0.0 {
            10.0 * ratio.log10()
        } else {
            f64::NEG_INFINITY
        }
    })
}

fn metrics(samples: &[Sample], rate: u32, expected: f64) -> String {
    let peak = samples
        .iter()
        .map(|sample| sample.to_f64().abs())
        .fold(0.0_f64, f64::max);
    let dc = if samples.is_empty() {
        0.0
    } else {
        samples.iter().map(|sample| sample.to_f64()).sum::<f64>() / samples.len() as f64
    };
    let window = (rate as usize / 10).max(1);
    let first = rms(samples.get(..window.min(samples.len())).unwrap_or(&[]));
    let tail_start = samples.len().saturating_sub(window);
    let last = rms(samples.get(tail_start..).unwrap_or(&[]));
    let total_rms = rms(samples);
    let crest = if total_rms > 0.0 {
        peak / total_rms
    } else {
        0.0
    };
    let (estimated, cents, confidence) = pitch(samples, expected, rate);
    let harmonics = harmonic_ratios(samples, expected, rate)
        .iter()
        .map(|value| format!("{value:.3}"))
        .collect::<Vec<_>>()
        .join(",");
    let full_scale = samples
        .iter()
        .filter(|sample| sample.raw() <= -(1 << 28) || sample.raw() >= (1 << 28))
        .count();
    let q28_endpoints = samples
        .iter()
        .filter(|sample| sample.raw() == i32::MIN || sample.raw() == i32::MAX)
        .count();
    format!(
        "{peak:.9},{total_rms:.9},{dc:.9},{first:.9},{last:.9},{crest:.6},{estimated:.6},{cents:.4},{confidence:.6},{q28_endpoints},{full_scale},{harmonics}"
    )
}

fn render_string_layer(
    program: u8,
    version: u32,
    frequency_hz: f64,
    velocity: f64,
    frames: u64,
    rate: SampleRate,
) -> Result<AudioBuffer, String> {
    if version == 1 {
        let frame_count = FrameCount::new(frames);
        let mut spec = match program {
            25 => karplus_nylon(frequency_hz, frame_count, rate),
            26 => karplus_steel(frequency_hz, frame_count, rate),
            _ => {
                let (damping, blend, seed) = match program {
                    27 => (0.0055, 0.12, 1_027),
                    28 => (0.0035, 0.80, 1_028),
                    29 => (0.095, 0.08, 1_029),
                    33 => (0.022, 0.08, 1_033),
                    34 => (0.020, 0.10, 1_034),
                    35 => (0.014, 0.78, 1_035),
                    _ => return Err(format!("unsupported program {program}")),
                };
                KarplusStrongSpec {
                    frequency_hz,
                    damping,
                    blend,
                    seed,
                    amplitude: Sample::ONE,
                    frames: frame_count,
                    sample_rate: rate,
                }
            }
        };
        let multiplier = match program {
            25 | 26 => 0.8,
            27 => 0.78,
            28 => 0.78,
            29 => 0.85,
            33 => 0.78,
            34 => 0.80,
            35 => 0.72,
            _ => return Err(format!("unsupported program {program}")),
        };
        spec.amplitude =
            Sample::from_f64(multiplier * velocity).ok_or("invalid legacy amplitude")?;
        return karplus_strong(spec).map_err(|error| format!("legacy string source: {error}"));
    }
    let (decay_seconds, pick_position, brightness, multiplier, seed) = match program {
        25 => (2.2, 0.24, 0.28, 0.60, 1_025),
        26 => (3.8, 0.16, 0.78, 0.60, 1_026),
        27 => (2.0, 0.18, 0.30, 0.78, 1_027),
        28 => (2.8, 0.20, 0.78, 0.65, 1_028),
        29 => (0.30, 0.20, 0.24, 0.78, 1_029),
        33 => (2.6, 0.34, 0.24, 0.76, 1_033),
        34 => (2.8, 0.32, 0.30, 0.74, 1_034),
        35 => (2.6, 0.18, 0.76, 0.66, 1_035),
        _ => return Err(format!("unsupported program {program}")),
    };
    let amplitude = Sample::from_f64(multiplier * velocity).ok_or("invalid plucked amplitude")?;
    plucked_string(PluckedStringSpec {
        frequency_hz,
        decay_seconds,
        pick_position,
        brightness,
        amplitude,
        seed,
        frames: FrameCount::new(frames),
        sample_rate: rate,
    })
    .map_err(|error| format!("plucked string source: {error}"))
}

fn make_audition(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let rate = SampleRate::new(48_000).ok_or("invalid sample rate")?;
    for (program, preset, label) in PROGRAMS {
        let phrase = if program >= 33 {
            [28_u8, 33, 40, 35, 33, 40, 33, 28]
        } else {
            [40_u8, 47, 52, 55, 59, 64, 59, 55]
        };
        for version in [1_u32, 2] {
            let mut samples = Vec::new();
            for note in phrase {
                let rendered = preset
                    .render_with_model_version(
                        version,
                        hz(note),
                        0.62,
                        FrameCount::new(19_200),
                        rate,
                    )
                    .map_err(|error| error.to_string())?;
                samples.extend_from_slice(rendered.channel(0).ok_or("missing mono channel")?);
                samples.extend(std::iter::repeat_n(Sample::from_raw(0), 2_400));
            }
            write_clip(
                dir,
                &format!("program_{program}_{label}_v{version}_unadjusted"),
                &samples,
                rate,
            )?;
            let source_rms = rms(&samples);
            let peak = samples
                .iter()
                .map(|sample| sample.to_f64().abs())
                .fold(0.0_f64, f64::max);
            let target_gain = if source_rms > 0.0 {
                0.045 / source_rms
            } else {
                1.0
            };
            let gain = target_gain.min(if peak > 0.0 { 0.90 / peak } else { 1.0 });
            let adjusted = samples
                .iter()
                .map(|sample| {
                    Sample::from_f64(sample.to_f64() * gain).ok_or("adjusted sample overflow")
                })
                .collect::<Result<Vec<_>, _>>()?;
            write_clip(
                dir,
                &format!("program_{program}_{label}_v{version}_level_adjusted"),
                &adjusted,
                rate,
            )?;
        }
    }
    Ok(())
}

fn write_clip(dir: &Path, name: &str, samples: &[Sample], rate: SampleRate) -> Result<(), String> {
    let buffer =
        AudioBuffer::from_channels(vec![samples.to_vec()]).map_err(|error| error.to_string())?;
    let wav = encode_wav(&buffer, rate, PcmFormat::Pcm24).map_err(|error| error.to_string())?;
    fs::write(dir.join(format!("{name}.wav")), wav).map_err(|error| error.to_string())
}

fn main() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let audition = if args.is_empty() {
        None
    } else if args.len() == 2 && args[0] == "--audition-dir" {
        Some(PathBuf::from(&args[1]))
    } else {
        return Err("usage: gm-selected-compare [--audition-dir DIR]".into());
    };
    println!(
        "stage,program,model_version,sample_rate,midi_note,velocity,frames,frequency_hz,peak,rms,dc,first_100ms_rms,last_100ms_rms,crest_factor,estimated_hz,cents_error,pitch_confidence,q28_endpoint_samples,pcm_full_scale_samples,h2_db,h3_db,h4_db,h5_db,h6_db,h7_db,h8_db,render_ns_min_median_max,deterministic"
    );
    for (program, preset, _) in PROGRAMS {
        for rate_value in RATES {
            let rate = SampleRate::new(rate_value).ok_or("invalid sample rate")?;
            let frames = u64::from(rate_value) / 2;
            for &note in notes(program) {
                for velocity in VELOCITIES {
                    for version in [1_u32, 2] {
                        let first = preset
                            .render_with_model_version(
                                version,
                                hz(note),
                                velocity,
                                FrameCount::new(frames),
                                rate,
                            )
                            .map_err(|error| error.to_string())?;
                        let mut durations = Vec::with_capacity(3);
                        for _ in 0..3 {
                            let start = Instant::now();
                            let repeated = preset
                                .render_with_model_version(
                                    version,
                                    hz(note),
                                    velocity,
                                    FrameCount::new(frames),
                                    rate,
                                )
                                .map_err(|error| error.to_string())?;
                            durations.push(start.elapsed().as_nanos());
                            if first != repeated {
                                return Err(format!(
                                    "nondeterministic output for Program {program} v{version}"
                                ));
                            }
                        }
                        durations.sort_unstable();
                        let samples = first.channel(0).ok_or("missing mono channel")?;
                        println!(
                            "preset,{program},{version},{rate_value},{note},{velocity:.2},{frames},{:.9},{},{min}-{median}-{max},true",
                            hz(note),
                            metrics(samples, rate_value, hz(note)),
                            min = durations[0],
                            median = durations[1],
                            max = durations[2]
                        );
                    }
                }
            }
        }
    }
    for (program, _, _) in PROGRAMS {
        for rate_value in RATES {
            let rate = SampleRate::new(rate_value).ok_or("invalid sample rate")?;
            let frames = u64::from(rate_value) / 2;
            for &note in notes(program) {
                for velocity in VELOCITIES {
                    for version in [1_u32, 2] {
                        let first = render_string_layer(
                            program,
                            version,
                            hz(note),
                            velocity,
                            frames,
                            rate,
                        )?;
                        let mut durations = Vec::with_capacity(3);
                        for _ in 0..3 {
                            let start = Instant::now();
                            let repeated = render_string_layer(
                                program,
                                version,
                                hz(note),
                                velocity,
                                frames,
                                rate,
                            )?;
                            durations.push(start.elapsed().as_nanos());
                            if first != repeated {
                                return Err(format!(
                                    "nondeterministic string layer for Program {program} v{version}"
                                ));
                            }
                        }
                        durations.sort_unstable();
                        let samples = first.channel(0).ok_or("missing mono source channel")?;
                        println!(
                            "string_source,{program},{version},{rate_value},{note},{velocity:.2},{frames},{:.9},{},{}-{}-{},true",
                            hz(note),
                            metrics(samples, rate_value, hz(note)),
                            durations[0],
                            durations[1],
                            durations[2]
                        );
                    }
                }
            }
        }
    }
    if let Some(dir) = audition {
        make_audition(&dir)?;
    }
    Ok(())
}
