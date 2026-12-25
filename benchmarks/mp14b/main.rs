use functone_core::{FrameCount, SampleRate};
use functone_dsp::presets::gm::gm_percussion_note;
use functone_plugin_host::{
    validate_bundle, PluginInstance, PluginParameterSet, PluginParameterValue, VoiceContextV1,
    DEFAULT_FUEL_PER_CALL,
};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Instant};

const RATES: [u32; 3] = [44_100, 48_000, 96_000];
const VELOCITIES: [f64; 3] = [0.20, 0.55, 0.90];
const MODES: [u32; 5] = [1, 64, 512, 2048, 4096];
const MODE_CAP: i64 = 48;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bundle_path = root.join("plugins/ride-cymbal/bundle");
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/mp14b-results"));
    fs::create_dir_all(&output)?;
    let bundle = validate_bundle(&bundle_path)?;
    let mut metrics = String::from("source,sample_rate,velocity,frames,duration_seconds,peak,rms,crest_factor,attack_90_ms,first_minus20db_ms,centroid_onset_hz,centroid_tail_hz,band_0_1khz,band_1_4khz,band_4_8khz,band_8khz_nyquist,pcm_full_scale_samples,q4_28_endpoint_samples,render_ms,sha256,repeat_match\n");
    let mut decay =
        String::from("source,sample_rate,velocity,window_start_frame,window_ms,rms,relative_db\n");
    let mut partitions =
        String::from("sample_rate,velocity,frames,block_frames,sha256,matches_4096\n");
    let mut max_mode = String::from(
        "sample_rate,velocity,frames,mode_count,fuel_per_call,render_ms,sha256,status\n",
    );
    let mut parameter_effects =
        String::from("parameter,baseline_sha256,variant_sha256,output_changed\n");

    for sample_rate in RATES {
        for velocity in VELOCITIES {
            let frames = (sample_rate as f64 * 1.25).round() as u64;
            let start = Instant::now();
            let ride = render_plugin(&bundle, sample_rate, velocity, frames, 4096, None)?;
            let ride_ms = start.elapsed().as_secs_f64() * 1000.0;
            let repeat = render_plugin(&bundle, sample_rate, velocity, frames, 4096, None)?;
            let matched = ride == repeat;
            assert!(
                matched,
                "repeat PCM mismatch for {sample_rate} Hz / {velocity}"
            );
            append_measurements(
                &mut metrics,
                &mut decay,
                "ride_plugin",
                sample_rate,
                velocity,
                &ride,
                ride_ms,
                matched,
            );

            let rate = SampleRate::new(sample_rate).ok_or("invalid SampleRate")?;
            let start = Instant::now();
            let gm = gm_percussion_note(51, velocity, FrameCount::new(frames), rate)?;
            let gm_ms = start.elapsed().as_secs_f64() * 1000.0;
            let samples: Vec<i32> = gm
                .channel(0)
                .ok_or("missing GM Ride channel")?
                .iter()
                .map(|s| s.raw())
                .collect();
            append_measurements(
                &mut metrics,
                &mut decay,
                "gm_ride_bow_51",
                sample_rate,
                velocity,
                &samples,
                gm_ms,
                true,
            );
        }
    }

    let long_frames = 4 * 48_000;
    for (velocity, frames) in [(0.55, long_frames), (0.90, 48_000)] {
        let params = Some(parameters(Some(MODE_CAP)));
        let start = Instant::now();
        let samples = render_plugin(&bundle, 48_000, velocity, frames, 4096, params)?;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        max_mode.push_str(&format!(
            "48000,{velocity:.2},{frames},48,{DEFAULT_FUEL_PER_CALL},{elapsed:.3},{},success\n",
            hash(&samples)
        ));
    }

    let partition_frames = 16_384_u64;
    let baseline = render_plugin(&bundle, 48_000, 0.55, partition_frames, 4096, None)?;
    for block in MODES {
        let samples = render_plugin(&bundle, 48_000, 0.55, partition_frames, block, None)?;
        let matched = samples == baseline;
        assert!(matched, "block partition mismatch at {block} frames");
        partitions.push_str(&format!(
            "48000,0.55,{partition_frames},{block},{},{matched}\n",
            hash(&samples)
        ));
    }

    let variation_frames = 48_000_u64;
    let baseline = render_plugin(&bundle, 48_000, 0.55, variation_frames, 4096, None)?;
    let baseline_hash = hash(&baseline);
    let variations = [
        ("brightness", PluginParameterValue::F64(0.10)),
        ("decay_seconds", PluginParameterValue::F64(2.0)),
        ("strike_position", PluginParameterValue::F64(0.76)),
        ("bell_mix", PluginParameterValue::F64(0.90)),
        ("mode_count", PluginParameterValue::I64(48)),
    ];
    for (id, value) in variations {
        let mut params = PluginParameterSet::new();
        params.insert(id.to_owned(), value);
        let samples = render_plugin(&bundle, 48_000, 0.55, variation_frames, 4096, Some(params))?;
        let digest = hash(&samples);
        let changed = samples != baseline;
        assert!(changed, "Parameter {id} did not change PCM");
        parameter_effects.push_str(&format!("{id},{baseline_hash},{digest},{changed}\n"));
    }
    let seeded = render_plugin_with_seed(&bundle, 48_000, 0.55, variation_frames, 4096, None, 42)?;
    let seeded_hash = hash(&seeded);
    let seed_changed = seeded != baseline;
    assert!(seed_changed, "Seed did not change PCM");
    parameter_effects.push_str(&format!(
        "seed,{baseline_hash},{seeded_hash},{seed_changed}\n"
    ));
    let velocity_variant = render_plugin(&bundle, 48_000, 0.90, variation_frames, 4096, None)?;
    let velocity_hash = hash(&velocity_variant);
    let velocity_changed = velocity_variant != baseline;
    assert!(velocity_changed, "Velocity did not change PCM");
    parameter_effects.push_str(&format!(
        "velocity,{baseline_hash},{velocity_hash},{velocity_changed}\n"
    ));

    fs::write(output.join("measurements.csv"), metrics)?;
    fs::write(output.join("decay_windows.csv"), decay)?;
    fs::write(output.join("block_partitions.csv"), partitions)?;
    fs::write(output.join("max_mode_fuel.csv"), max_mode)?;
    fs::write(output.join("parameter_effects.csv"), parameter_effects)?;
    let rss = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("VmHWM:")
                    .and_then(|v| v.split_whitespace().next())?
                    .parse::<u64>()
                    .ok()
            })
        })
        .map_or_else(|| "unavailable".to_owned(), |value| value.to_string());
    fs::write(output.join("process_summary.txt"), format!("sample_rates=44100,48000,96000\nvelocities=0.20,0.55,0.90\ncore_cases=9 plugin+9 existing_gm\nlong_cases=2 plugin max_mode_count\nplugin_default_fuel_per_call={DEFAULT_FUEL_PER_CALL}\npartition_frames={partition_frames}\npeak_rss_kib={rss}\n"))?;
    println!("wrote MP14b metrics to {}", output.display());
    Ok(())
}

fn render_plugin(
    bundle: &functone_plugin_host::ValidatedBundle,
    sample_rate: u32,
    velocity: f64,
    frames: u64,
    block: u32,
    override_parameters: Option<PluginParameterSet>,
) -> Result<Vec<i32>, Box<dyn std::error::Error>> {
    render_plugin_with_seed(
        bundle,
        sample_rate,
        velocity,
        frames,
        block,
        override_parameters,
        0x0014_ba5e_2026,
    )
}

fn render_plugin_with_seed(
    bundle: &functone_plugin_host::ValidatedBundle,
    sample_rate: u32,
    velocity: f64,
    frames: u64,
    block: u32,
    override_parameters: Option<PluginParameterSet>,
    seed: u64,
) -> Result<Vec<i32>, Box<dyn std::error::Error>> {
    let context = VoiceContextV1 {
        sample_rate,
        channel_count: 1,
        voice_start_frame: 0,
        seed,
        frequency_hz: 440.0,
        velocity,
        gate_frames: frames,
    };
    let mut instance = if let Some(parameters) = override_parameters {
        let values = parameters.into_iter().collect::<Vec<_>>();
        PluginInstance::new_with_parameters(bundle, context, DEFAULT_FUEL_PER_CALL, &values)?
    } else {
        PluginInstance::new(bundle, context, DEFAULT_FUEL_PER_CALL)?
    };
    let mut output = Vec::with_capacity(frames as usize);
    let mut start = 0_u64;
    while start < frames {
        let count = (frames - start).min(block as u64) as u32;
        let block_samples = instance
            .process_source_block(start, count)
            .map_err(|error| {
                format!(
                    "Plugin process failed at relative frame {start} with block {count}: {error}"
                )
            })?;
        output.extend(block_samples);
        start += count as u64;
    }
    instance.destroy()?;
    Ok(output)
}

fn parameters(mode_count: Option<i64>) -> PluginParameterSet {
    let mut values = PluginParameterSet::new();
    if let Some(count) = mode_count {
        values.insert("mode_count".into(), PluginParameterValue::I64(count));
    }
    values
}

#[allow(clippy::too_many_arguments)]
fn append_measurements(
    metrics: &mut String,
    decay: &mut String,
    source: &str,
    sample_rate: u32,
    velocity: f64,
    samples: &[i32],
    render_ms: f64,
    repeat_match: bool,
) {
    let values: Vec<f64> = samples
        .iter()
        .map(|sample| *sample as f64 / 268_435_456.0)
        .collect();
    let peak = values.iter().map(|value| value.abs()).fold(0.0, f64::max);
    let total_rms = rms(&values);
    let crest = if total_rms > 0.0 {
        peak / total_rms
    } else {
        0.0
    };
    let attack_count = (sample_rate as usize / 10).min(values.len());
    let attack_peak = values[..attack_count]
        .iter()
        .map(|value| value.abs())
        .fold(0.0, f64::max);
    let attack_ms = values[..attack_count]
        .iter()
        .position(|value| value.abs() >= attack_peak * 0.9)
        .unwrap_or(0) as f64
        * 1000.0
        / sample_rate as f64;
    let window = (sample_rate as usize / 50).max(1);
    let first_rms = rms(&values[..values.len().min(window)]);
    let mut minus20 = f64::NAN;
    for (index, chunk) in values.chunks(window).enumerate() {
        let window_rms = rms(chunk);
        let db = if first_rms > 0.0 && window_rms > 0.0 {
            20.0 * (window_rms / first_rms).log10()
        } else {
            f64::NEG_INFINITY
        };
        if index > 0 && minus20.is_nan() && window_rms <= first_rms * 0.1 {
            minus20 = index as f64 * 20.0;
        }
        decay.push_str(&format!(
            "{source},{sample_rate},{velocity:.2},{},{:.1},{window_rms:.12},{db:.6}\n",
            index * window,
            20.0
        ));
    }
    let onset_spec = spectrum(&values[..values.len().min(4096)], sample_rate);
    let tail_start = values.len().saturating_sub(4096);
    let tail_spec = spectrum(&values[tail_start..], sample_rate);
    let full_scale = values.iter().filter(|value| value.abs() >= 1.0).count();
    let endpoints = samples
        .iter()
        .filter(|value| **value == i32::MIN || **value == i32::MAX)
        .count();
    metrics.push_str(&format!("{source},{sample_rate},{velocity:.2},{},{:.6},{peak:.12},{total_rms:.12},{crest:.6},{attack_ms:.4},{minus20:.4},{:.3},{:.3},{:.9},{:.9},{:.9},{:.9},{full_scale},{endpoints},{render_ms:.3},{},{repeat_match}\n", samples.len(), samples.len() as f64 / sample_rate as f64, onset_spec.0, tail_spec.0, onset_spec.1, onset_spec.2, onset_spec.3, onset_spec.4, hash(samples)));
}

fn rms(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    (values.iter().map(|value| value * value).sum::<f64>() / values.len() as f64).sqrt()
}

fn spectrum(values: &[f64], sample_rate: u32) -> (f64, f64, f64, f64, f64) {
    if values.len() < 2 {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    let limited = values.len().min(4096);
    let n = 1_usize << (usize::BITS - 1 - limited.leading_zeros());
    let bins = n / 2 + 1;
    let mut energies = vec![0.0; bins];
    for (k, energy) in energies.iter_mut().enumerate() {
        let mut real = 0.0;
        let mut imag = 0.0;
        for (i, value) in values[..n].iter().enumerate() {
            let window = if n > 1 {
                0.5 - 0.5 * (core::f64::consts::TAU * i as f64 / (n - 1) as f64).cos()
            } else {
                1.0
            };
            let angle = core::f64::consts::TAU * k as f64 * i as f64 / n as f64;
            real += value * window * angle.cos();
            imag -= value * window * angle.sin();
        }
        *energy = real * real + imag * imag;
    }
    let total = energies.iter().sum::<f64>();
    if total == 0.0 {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    let centroid = energies
        .iter()
        .enumerate()
        .map(|(k, energy)| *energy * k as f64 * sample_rate as f64 / n as f64)
        .sum::<f64>()
        / total;
    let mut bands = [0.0; 4];
    for (k, energy) in energies.iter().enumerate() {
        let hz = k as f64 * sample_rate as f64 / n as f64;
        let band = if hz < 1000.0 {
            0
        } else if hz < 4000.0 {
            1
        } else if hz < 8000.0 {
            2
        } else {
            3
        };
        bands[band] += *energy;
    }
    (
        centroid,
        bands[0] / total,
        bands[1] / total,
        bands[2] / total,
        bands[3] / total,
    )
}

fn hash(samples: &[i32]) -> String {
    let mut digest = Sha256::new();
    for sample in samples {
        digest.update(sample.to_le_bytes());
    }
    format!("{:x}", digest.finalize())
}
