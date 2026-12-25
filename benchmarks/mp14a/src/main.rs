use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use functone_core::{FrameCount, SampleRate};
use functone_dsp::presets::gm::gm_percussion_note;
use sha2::{Digest, Sha256};

const SAMPLE_RATES: [u32; 3] = [44_100, 48_000, 96_000];
const VELOCITIES: [f64; 3] = [0.2, 0.55, 0.9];
const NOTES: [(u8, &str); 5] = [
    (42, "closed_hihat"),
    (46, "open_hihat"),
    (51, "ride_bow"),
    (53, "ride_bell"),
    (49, "crash_1"),
];
const WINDOW_SECONDS: f64 = 0.02;
const FFT_SIZE: usize = 4096;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let run_start = Instant::now();
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/mp14a-cymbal-baseline"));
    fs::create_dir_all(&output)?;

    let mut metrics = String::from(
        "note_number,name,sample_rate,velocity,frames,duration_seconds,peak,rms,dc_offset,crest_factor,pcm_full_scale_samples,q4_28_endpoint_samples,attack_peak_frame,attack_peak_ms,time_to_minus20db_ms,sha256\n",
    );
    let mut decay = String::from(
        "note_number,name,sample_rate,velocity,window_start_frame,window_seconds,rms,relative_db\n",
    );
    let mut spectra = String::from(
        "note_number,name,sample_rate,velocity,window_start_seconds,window_frames,centroid_hz,energy_0_1khz,energy_1_4khz,energy_4_8khz,energy_8khz_nyquist\n",
    );
    let mut hashes =
        String::from("note_number,name,sample_rate,velocity,frames,sha256,repeat_match\n");
    let mut timings = String::from("note_number,name,sample_rate,velocity,frames,render_wall_ms\n");

    // Equal-duration core grid: short cymbal transients and a first tail view.
    for &(note, name) in &NOTES {
        for sample_rate in SAMPLE_RATES {
            for velocity in VELOCITIES {
                render_case(
                    &mut metrics,
                    &mut decay,
                    &mut spectra,
                    &mut hashes,
                    &mut timings,
                    note,
                    name,
                    sample_rate,
                    velocity,
                    (sample_rate as f64 * 1.25).round() as u64,
                    &[0.0, 0.05, 0.25, 0.75, 1.0],
                )?;
            }
        }
    }

    // Longer 48 kHz medium-velocity clips isolate the slower ride/crash tails.
    for &(note, name) in &NOTES {
        render_case(
            &mut metrics,
            &mut decay,
            &mut spectra,
            &mut hashes,
            &mut timings,
            note,
            name,
            48_000,
            0.55,
            4 * 48_000,
            &[0.0, 0.05, 0.25, 0.75, 1.5, 2.5, 3.5],
        )?;
    }

    fs::write(output.join("measurements.csv"), metrics)?;
    fs::write(output.join("decay_windows.csv"), decay)?;
    fs::write(output.join("spectral_windows.csv"), spectra)?;
    fs::write(output.join("render_hashes.csv"), hashes)?;
    fs::write(output.join("render_times.csv"), timings)?;
    let peak_rss_kib = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("VmHWM:")
                    .and_then(|value| value.split_whitespace().next())
                    .and_then(|value| value.parse::<u64>().ok())
            })
        })
        .map_or_else(|| "unavailable".to_owned(), |value| value.to_string());
    fs::write(
        output.join("process_summary.txt"),
        format!(
            "cases=50\nrender_calls=100\nwall_seconds={:.6}\npeak_rss_kib={}\n",
            run_start.elapsed().as_secs_f64(),
            peak_rss_kib
        ),
    )?;
    println!("wrote deterministic cymbal metrics to {}", output.display());
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn render_case(
    metrics: &mut String,
    decay: &mut String,
    spectra: &mut String,
    hashes: &mut String,
    timings: &mut String,
    note: u8,
    name: &str,
    sample_rate: u32,
    velocity: f64,
    frames: u64,
    spectrum_starts: &[f64],
) -> Result<(), Box<dyn std::error::Error>> {
    let rate = SampleRate::new(sample_rate).ok_or("invalid sample rate")?;
    let frame_count = FrameCount::new(frames);
    let start = Instant::now();
    let audio = gm_percussion_note(note, velocity, frame_count, rate)?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let samples = audio.channel(0).ok_or("missing mono output channel")?;
    assert_eq!(samples.len() as u64, frames);
    let digest = hash_samples(samples);
    let repeated = gm_percussion_note(note, velocity, frame_count, rate)?;
    let repeated_samples = repeated.channel(0).ok_or("missing repeat channel")?;
    let repeat_match = samples == repeated_samples;
    assert!(repeat_match, "non-deterministic output for note {note}");

    let peak = samples.iter().map(|s| s.to_f64().abs()).fold(0.0, f64::max);
    let sum = samples.iter().map(|s| s.to_f64()).sum::<f64>();
    let square_sum = samples.iter().map(|s| s.to_f64() * s.to_f64()).sum::<f64>();
    let rms = (square_sum / samples.len().max(1) as f64).sqrt();
    let dc = sum / samples.len().max(1) as f64;
    let crest = if rms > 0.0 { peak / rms } else { 0.0 };
    let full_scale = samples.iter().filter(|s| s.to_f64().abs() >= 1.0).count();
    let endpoints = samples
        .iter()
        .filter(|s| s.raw() == i32::MIN || s.raw() == i32::MAX)
        .count();
    let attack_frames = ((0.1 * sample_rate as f64).round() as usize).min(samples.len());
    let attack_peak_index = samples[..attack_frames]
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.to_f64().abs().total_cmp(&b.to_f64().abs()))
        .map_or(0, |(i, _)| i);
    let attack_peak = samples
        .iter()
        .take(attack_frames)
        .map(|s| s.to_f64().abs())
        .fold(0.0, f64::max);
    let attack_threshold = attack_peak * 0.9;
    let attack_time = samples
        .iter()
        .take(attack_frames)
        .position(|s| s.to_f64().abs() >= attack_threshold)
        .unwrap_or(0);

    let window_frames = ((WINDOW_SECONDS * sample_rate as f64).round() as usize).max(1);
    let first_window_rms = window_rms(samples, 0, window_frames);
    let target_rms = first_window_rms * 0.1;
    let mut first_minus20_ms = None;
    for start_frame in (0..samples.len()).step_by(window_frames) {
        let value = window_rms(samples, start_frame, window_frames);
        let db = if value > 0.0 && first_window_rms > 0.0 {
            20.0 * (value / first_window_rms).log10()
        } else {
            f64::NEG_INFINITY
        };
        if first_minus20_ms.is_none() && value <= target_rms && start_frame > 0 {
            first_minus20_ms = Some(start_frame as f64 * 1000.0 / sample_rate as f64);
        }
        decay.push_str(&format!(
            "{note},{name},{sample_rate},{velocity:.2},{start_frame},{WINDOW_SECONDS:.3},{value:.12},{db:.6}\n"
        ));
    }

    for &start_seconds in spectrum_starts {
        let start_frame = (start_seconds * sample_rate as f64).round() as usize;
        if start_frame
            .checked_add(FFT_SIZE)
            .is_some_and(|end| end <= samples.len())
        {
            let result = spectrum_window(samples, start_frame, sample_rate);
            spectra.push_str(&format!(
                "{note},{name},{sample_rate},{velocity:.2},{start_seconds:.3},{FFT_SIZE},{:.6},{:.9},{:.9},{:.9},{:.9}\n",
                result.0, result.1, result.2, result.3, result.4
            ));
        }
    }

    metrics.push_str(&format!(
        "{note},{name},{sample_rate},{velocity:.2},{frames},{:.6},{peak:.12},{rms:.12},{dc:.12},{crest:.6},{full_scale},{endpoints},{attack_peak_index},{:.6},{:.6},{digest}\n",
        frames as f64 / sample_rate as f64,
        attack_time as f64 * 1000.0 / sample_rate as f64,
        first_minus20_ms.unwrap_or(f64::NAN),
    ));
    hashes.push_str(&format!(
        "{note},{name},{sample_rate},{velocity:.2},{frames},{digest},{repeat_match}\n"
    ));
    timings.push_str(&format!(
        "{note},{name},{sample_rate},{velocity:.2},{frames},{elapsed_ms:.6}\n"
    ));
    Ok(())
}

fn hash_samples(samples: &[functone_core::Sample]) -> String {
    let mut hasher = Sha256::new();
    for sample in samples {
        hasher.update(sample.raw().to_le_bytes());
    }
    format!("{:x}", hasher.finalize())
}

fn window_rms(samples: &[functone_core::Sample], start: usize, size: usize) -> f64 {
    let end = start.saturating_add(size).min(samples.len());
    if start >= end {
        return 0.0;
    }
    let sum = samples[start..end]
        .iter()
        .map(|s| s.to_f64() * s.to_f64())
        .sum::<f64>();
    (sum / (end - start) as f64).sqrt()
}

// Small in-place radix-2 FFT to avoid an additional benchmark-only dependency.
// Returns spectral centroid and normalized power in four fixed frequency bands.
fn spectrum_window(
    samples: &[functone_core::Sample],
    start: usize,
    sample_rate: u32,
) -> (f64, f64, f64, f64, f64) {
    let mut re = Vec::with_capacity(FFT_SIZE);
    let mut im = vec![0.0; FFT_SIZE];
    for i in 0..FFT_SIZE {
        let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (FFT_SIZE - 1) as f64).cos();
        re.push(samples[start + i].to_f64() * hann);
    }
    let mut j = 0;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut length = 2;
    while length <= FFT_SIZE {
        let angle = -std::f64::consts::TAU / length as f64;
        let wr_step = angle.cos();
        let wi_step = angle.sin();
        for block in (0..FFT_SIZE).step_by(length) {
            let mut wr = 1.0;
            let mut wi = 0.0;
            for offset in 0..length / 2 {
                let even = block + offset;
                let odd = even + length / 2;
                let tr = wr * re[odd] - wi * im[odd];
                let ti = wr * im[odd] + wi * re[odd];
                re[odd] = re[even] - tr;
                im[odd] = im[even] - ti;
                re[even] += tr;
                im[even] += ti;
                let next_wr = wr * wr_step - wi * wi_step;
                wi = wr * wi_step + wi * wr_step;
                wr = next_wr;
            }
        }
        length *= 2;
    }
    let mut power_sum = 0.0;
    let mut weighted_frequency = 0.0;
    let mut bands = [0.0; 4];
    for k in 1..=FFT_SIZE / 2 {
        let frequency = k as f64 * sample_rate as f64 / FFT_SIZE as f64;
        let power = re[k] * re[k] + im[k] * im[k];
        power_sum += power;
        weighted_frequency += frequency * power;
        let band = if frequency < 1_000.0 {
            0
        } else if frequency < 4_000.0 {
            1
        } else if frequency < 8_000.0 {
            2
        } else {
            3
        };
        bands[band] += power;
    }
    if power_sum == 0.0 {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    (
        weighted_frequency / power_sum,
        bands[0] / power_sum,
        bands[1] / power_sum,
        bands[2] / power_sum,
        bands[3] / power_sum,
    )
}
