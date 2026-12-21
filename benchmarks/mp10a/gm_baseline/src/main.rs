use functone_core::{AudioBuffer, FrameCount, PcmFormat, Sample, SampleRate, encode_wav};
use functone_dsp::presets::gm::{ALL_GM_PRESETS, GmPresetId};
use std::path::{Path, PathBuf};

const RATE: u32 = 48_000;
const FRAMES: usize = 24_000;
const VELOCITY: f64 = 0.3;
const NOTE_NUMBERS: [u8; 3] = [40, 64, 81]; // E2, E4, A5
const TARGET_RMS: f64 = 0.045;
const PEAK_CEILING: f64 = 0.90;

fn db(value: f64) -> String {
    if value > 0.0 {
        format!("{:.6}", 20.0 * value.log10())
    } else {
        "-inf".to_owned()
    }
}

fn hz(midi: u8) -> f64 {
    440.0 * 2.0_f64.powf((f64::from(midi) - 69.0) / 12.0)
}

fn family(program: u8) -> &'static str {
    match program {
        1..=8 => "piano",
        9..=16 => "chromatic_percussion",
        17..=24 => "organ",
        25..=32 => "guitar",
        33..=40 => "bass",
        41..=48 => "strings",
        49..=56 => "ensemble",
        57..=64 => "brass",
        65..=72 => "reed",
        73..=80 => "pipe",
        81..=88 => "synth_lead",
        89..=96 => "synth_pad",
        97..=104 => "synth_effects",
        105..=112 => "ethnic",
        113..=120 => "percussive",
        _ => "sound_effects",
    }
}

#[derive(Clone, Copy)]
struct Stats {
    peak: f64,
    rms: f64,
    dc: f64,
    crest: f64,
    endpoint_samples: usize,
    pcm_full_scale_or_more: usize,
}

fn stats(samples: &[Sample]) -> Stats {
    if samples.is_empty() {
        return Stats {
            peak: 0.0,
            rms: 0.0,
            dc: 0.0,
            crest: 0.0,
            endpoint_samples: 0,
            pcm_full_scale_or_more: 0,
        };
    }
    let mut peak = 0.0_f64;
    let mut sum = 0.0_f64;
    let mut squares = 0.0_f64;
    let mut endpoints = 0;
    let mut pcm_full_scale = 0;
    for sample in samples {
        let raw = sample.raw();
        let value = f64::from(raw) / 268_435_456.0;
        peak = peak.max(value.abs());
        sum += value;
        squares += value * value;
        endpoints += usize::from(raw == i32::MIN || raw == i32::MAX);
        pcm_full_scale += usize::from(raw <= -(1 << 28) || raw >= (1 << 28));
    }
    let rms = (squares / samples.len() as f64).sqrt();
    Stats {
        peak,
        rms,
        dc: sum / samples.len() as f64,
        crest: if rms > 0.0 { peak / rms } else { 0.0 },
        endpoint_samples: endpoints,
        pcm_full_scale_or_more: pcm_full_scale,
    }
}

fn pitch_estimate(samples: &[Sample], expected_hz: f64, sample_rate: u32) -> (f64, f64, f64) {
    let rate = sample_rate as f64;
    let expected_lag = rate / expected_hz;
    let start = (sample_rate as usize / 10).min(samples.len());
    let end = (sample_rate as usize / 5).min(samples.len());
    let window = samples.get(start..end).unwrap_or(&[]);
    if window.len() < 2 || expected_lag < 2.0 {
        return (0.0, 0.0, 0.0);
    }
    let mean = window
        .iter()
        .map(|sample| f64::from(sample.raw()) / 268_435_456.0)
        .sum::<f64>()
        / window.len() as f64;
    let min_lag = ((expected_lag * 0.94).floor() as usize).max(1);
    let max_lag = (expected_lag * 1.06).ceil() as usize;
    let mut candidates = Vec::new();
    for lag in min_lag..=max_lag.min(window.len() / 2) {
        let left = &window[lag..];
        let right = &window[..window.len() - lag];
        let mut cross = 0.0;
        let mut left_energy = 0.0;
        let mut right_energy = 0.0;
        for (a, b) in left.iter().zip(right) {
            let a = f64::from(a.raw()) / 268_435_456.0 - mean;
            let b = f64::from(b.raw()) / 268_435_456.0 - mean;
            cross += a * b;
            left_energy += a * a;
            right_energy += b * b;
        }
        let norm = if left_energy > 0.0 && right_energy > 0.0 {
            cross / (left_energy * right_energy).sqrt()
        } else {
            0.0
        };
        candidates.push((lag, norm));
    }
    let Some((index, &(best_lag, best_corr))) = candidates
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.1.total_cmp(&b.1))
    else {
        return (0.0, 0.0, 0.0);
    };
    let offset = if index > 0 && index + 1 < candidates.len() {
        let left = candidates[index - 1].1;
        let center = best_corr;
        let right = candidates[index + 1].1;
        let denominator = left - 2.0 * center + right;
        if denominator.abs() > f64::EPSILON {
            (0.5 * (left - right) / denominator).clamp(-0.5, 0.5)
        } else {
            0.0
        }
    } else {
        0.0
    };
    let estimate = rate / (best_lag as f64 + offset);
    let cents = 1200.0 * (estimate / expected_hz).log2();
    (estimate, cents, best_corr)
}

fn window_rms(samples: &[Sample]) -> f64 {
    stats(samples).rms
}

fn render(preset: GmPresetId, note: u8, frames: usize) -> Vec<Sample> {
    render_at(preset, note, VELOCITY, frames, RATE)
}

fn render_at(preset: GmPresetId, note: u8, velocity: f64, frames: usize, rate: u32) -> Vec<Sample> {
    let audio = preset
        .render(
            hz(note),
            velocity,
            FrameCount::new(frames as u64),
            SampleRate::new(rate).expect("test sample rate is valid"),
        )
        .unwrap_or_else(|error| panic!("{} MIDI {note} render failed: {error}", preset.name()));
    audio.channel(0).expect("GM output is mono").to_vec()
}

fn emit_baseline() {
    println!(
        "gm_program_1_based,preset_id,implementation_module,midi_note,frequency_hz,velocity,frames,sample_peak_linear,sample_peak_dbfs,rms_linear,rms_dbfs,dc_offset_linear,crest_factor,i32_endpoint_samples,pcm_full_scale_or_more_samples,first_50ms_rms,last_100ms_rms,tail_minus_first_db,pitch_estimate_hz,pitch_error_cents,pitch_autocorrelation,pitch_assessment"
    );
    for preset in ALL_GM_PRESETS {
        for note in NOTE_NUMBERS {
            let samples = render(preset, note, FRAMES);
            let whole = stats(&samples);
            let first = window_rms(&samples[..2_400]);
            let last = window_rms(&samples[samples.len() - 4_800..]);
            let (estimated_hz, cents, autocorrelation) = if preset.program_number() >= 121 {
                (0.0, 0.0, 0.0)
            } else {
                pitch_estimate(&samples, hz(note), RATE)
            };
            let pitch_assessment = if preset.program_number() >= 121 {
                "not_applicable_nonpitched"
            } else if whole.rms < 1.0e-8 {
                "silent"
            } else if autocorrelation >= 0.20 {
                "periodic_candidate_not_quality_claim"
            } else {
                "uncertain_or_transient"
            };
            let tail_delta_db = if last > 0.0 && first > 0.0 {
                db(last / first)
            } else {
                "-inf".to_owned()
            };
            println!(
                "{},{},{},{},{:.12},{:.6},{},{:.9},{},{:.9},{},{:.12},{:.9},{},{},{:.9},{:.9},{},{:.6},{:.3},{:.6},{}",
                preset.program_number(),
                preset.name(),
                family(preset.program_number()),
                note,
                hz(note),
                VELOCITY,
                samples.len(),
                whole.peak,
                db(whole.peak),
                whole.rms,
                db(whole.rms),
                whole.dc,
                whole.crest,
                whole.endpoint_samples,
                whole.pcm_full_scale_or_more,
                first,
                last,
                tail_delta_db,
                estimated_hz,
                cents,
                autocorrelation,
                pitch_assessment,
            );
        }
    }
}

fn emit_guitar_details() {
    println!(
        "gm_program_1_based,preset_id,variation,sample_rate,midi_note,frequency_hz,velocity,frames,sample_peak_linear,rms_linear,dc_offset_linear,crest_factor,first_50ms_rms,last_100ms_rms,pitch_estimate_hz,pitch_error_cents,pitch_autocorrelation"
    );
    for preset in ALL_GM_PRESETS
        .iter()
        .copied()
        .filter(|preset| (25..=29).contains(&preset.program_number()))
    {
        for rate in [44_100_u32, 48_000, 96_000] {
            for note in [40_u8, 52, 64, 76] {
                let frames = rate as usize / 2;
                emit_guitar_row(preset, "sample_rate_pitch", rate, note, VELOCITY, frames);
            }
        }
        for velocity in [0.15_f64, 0.30, 0.60] {
            emit_guitar_row(preset, "velocity", RATE, 64, velocity, FRAMES);
        }
        for frames in [12_000_usize, 24_000, 48_000] {
            emit_guitar_row(preset, "generated_duration", RATE, 64, VELOCITY, frames);
        }
    }
}

fn emit_guitar_row(
    preset: GmPresetId,
    variation: &str,
    rate: u32,
    note: u8,
    velocity: f64,
    frames: usize,
) {
    let samples = render_at(preset, note, velocity, frames, rate);
    let measured = stats(&samples);
    let first = window_rms(&samples[..samples.len().min(rate as usize / 20)]);
    let last = window_rms(&samples[samples.len().saturating_sub(rate as usize / 10)..]);
    let (estimated_hz, cents, corr) = pitch_estimate(&samples, hz(note), rate);
    println!(
        "{},{},{},{},{},{:.12},{:.6},{},{:.9},{:.9},{:.12},{:.9},{:.9},{:.9},{:.6},{:.3},{:.6}",
        preset.program_number(),
        preset.name(),
        variation,
        rate,
        note,
        hz(note),
        velocity,
        frames,
        measured.peak,
        measured.rms,
        measured.dc,
        measured.crest,
        first,
        last,
        estimated_hz,
        cents,
        corr
    );
}

fn matched(samples: &[Sample]) -> (Vec<Sample>, f64, f64, f64) {
    let before = stats(samples);
    let target_gain = if before.rms > 0.0 {
        TARGET_RMS / before.rms
    } else {
        1.0
    };
    let peak_gain = if before.peak > 0.0 {
        PEAK_CEILING / before.peak
    } else {
        1.0
    };
    let gain = target_gain.min(peak_gain);
    let output = samples
        .iter()
        .map(|sample| Sample::from_f64(f64::from(sample.raw()) / 268_435_456.0 * gain))
        .collect::<Option<Vec<_>>>()
        .expect("bounded comparison scaling stays in Q4.28 range");
    let after = stats(&output);
    (output, gain, after.rms, after.peak)
}

fn append_with_gap(target: &mut Vec<Sample>, samples: &[Sample], gap: usize) {
    target.extend_from_slice(samples);
    target.resize(
        target.len() + gap,
        Sample::from_f64(0.0).expect("zero sample"),
    );
}

fn write_wav(path: &Path, samples: &[Sample]) {
    let buffer = AudioBuffer::from_channels(vec![samples.to_vec()]).expect("mono buffer");
    let bytes = encode_wav(
        &buffer,
        SampleRate::new(RATE).expect("fixed rate is valid"),
        PcmFormat::Pcm24,
    )
    .expect("PCM24 encode");
    std::fs::write(path, bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

fn audition(dir: &Path) {
    std::fs::create_dir_all(dir).expect("create audition directory");
    let gap = RATE as usize / 20;
    let mut single_raw = Vec::new();
    let mut single_matched = Vec::new();
    let mut melody_raw = Vec::new();
    let mut melody_matched = Vec::new();
    let mut arpeggio_raw = Vec::new();
    let mut arpeggio_matched = Vec::new();
    let mut levels = String::from(
        "gm_program_1_based,preset_id,clip,source_rms,applied_gain,adjusted_rms,adjusted_peak,peak_ceiling\n",
    );
    for preset in ALL_GM_PRESETS {
        let single = render(preset, 64, RATE as usize / 2);
        append_with_gap(&mut single_raw, &single, gap);
        let (adjusted, gain, rms, peak) = matched(&single);
        append_with_gap(&mut single_matched, &adjusted, gap);
        levels.push_str(&format!(
            "{},{},single_e4,{:.9},{:.9},{:.9},{:.9},{:.2}\n",
            preset.program_number(),
            preset.name(),
            stats(&single).rms,
            gain,
            rms,
            peak,
            PEAK_CEILING
        ));

        let mut raw_phrase = Vec::new();
        let mut adjusted_phrase = Vec::new();
        for note in [60_u8, 62, 64, 67, 64, 62, 60] {
            let samples = render(preset, note, RATE as usize / 5);
            append_with_gap(&mut raw_phrase, &samples, gap / 2);
            let (adjusted, _, _, _) = matched(&samples);
            append_with_gap(&mut adjusted_phrase, &adjusted, gap / 2);
        }
        append_with_gap(&mut melody_raw, &raw_phrase, gap * 2);
        append_with_gap(&mut melody_matched, &adjusted_phrase, gap * 2);

        if matches!(preset.program_number(), 7 | 8 | 13..=16 | 25..=29 | 33..=38 | 46..=47 | 105..=109 | 113..=118)
        {
            let mut raw_arp = Vec::new();
            let mut adjusted_arp = Vec::new();
            for note in [48_u8, 55, 59, 64] {
                let samples = render(preset, note, RATE as usize / 4);
                append_with_gap(&mut raw_arp, &samples, gap / 2);
                let (adjusted, _, _, _) = matched(&samples);
                append_with_gap(&mut adjusted_arp, &adjusted, gap / 2);
            }
            append_with_gap(&mut arpeggio_raw, &raw_arp, gap * 2);
            append_with_gap(&mut arpeggio_matched, &adjusted_arp, gap * 2);
        }
    }
    write_wav(&dir.join("single_note_unadjusted_pcm24.wav"), &single_raw);
    write_wav(
        &dir.join("single_note_level_adjusted_pcm24.wav"),
        &single_matched,
    );
    write_wav(&dir.join("melody_unadjusted_pcm24.wav"), &melody_raw);
    write_wav(
        &dir.join("melody_level_adjusted_pcm24.wav"),
        &melody_matched,
    );
    write_wav(
        &dir.join("plucked_arpeggio_unadjusted_pcm24.wav"),
        &arpeggio_raw,
    );
    write_wav(
        &dir.join("plucked_arpeggio_level_adjusted_pcm24.wav"),
        &arpeggio_matched,
    );
    std::fs::write(dir.join("level_adjustment.csv"), levels).expect("write level metadata");
}

fn main() {
    assert_eq!(ALL_GM_PRESETS.len(), 128, "expected all 128 GM presets");
    for (index, preset) in ALL_GM_PRESETS.iter().enumerate() {
        assert_eq!(
            preset.program_number(),
            index as u8 + 1,
            "GM preset order/program-number mapping changed at index {index}"
        );
        assert!(
            ALL_GM_PRESETS[..index]
                .iter()
                .all(|previous| previous.name() != preset.name()),
            "duplicate GM preset ID: {}",
            preset.name()
        );
    }
    let mut args = std::env::args_os().skip(1);
    let mut audition_dir: Option<PathBuf> = None;
    let mut guitar_details = false;
    while let Some(arg) = args.next() {
        if arg == "--audition-dir" {
            audition_dir = Some(PathBuf::from(
                args.next().expect("--audition-dir needs a path"),
            ));
        } else if arg == "--guitar-details" {
            guitar_details = true;
        } else {
            panic!("unknown argument: {}", arg.to_string_lossy());
        }
    }
    if let Some(dir) = audition_dir {
        audition(&dir);
    } else if guitar_details {
        emit_guitar_details();
    } else {
        emit_baseline();
    }
}
