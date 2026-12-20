//! Deterministic MP8a comparison fixture. Run as separate child processes for
//! peak-RSS measurements, e.g. `/usr/bin/time -f %M target/release/examples/mp8a_compare stereo`.

use functone_core::{AudioBuffer, Sample, SampleRate};
use functone_dsp::{FdnReverbSpec, StereoFdnReverbSpec, fdn_reverb, stereo_fdn_reverb};
use sha2::{Digest, Sha256};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let mode = std::env::args().nth(1).expect("mode: legacy|stereo");
    assert!(mode == "legacy" || mode == "stereo");
    let frames = std::env::args()
        .nth(2)
        .map(|value| value.parse::<usize>().expect("frames must be usize"))
        .unwrap_or(480_000);
    let rate = SampleRate::new(48_000).unwrap();
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);
    for frame in 0..frames {
        let time = frame as f64 / f64::from(rate.get());
        let envelope = if frame < 32 { 1.0 } else { 0.12 };
        left.push(
            Sample::from_f64(
                envelope
                    * (0.31 * (time * 2.0 * core::f64::consts::PI * 220.0).sin()
                        + 0.07 * (time * 2.0 * core::f64::consts::PI * 997.0).sin()),
            )
            .unwrap(),
        );
        right.push(
            Sample::from_f64(
                envelope
                    * (0.27 * (time * 2.0 * core::f64::consts::PI * 277.0).sin()
                        - 0.05 * (time * 2.0 * core::f64::consts::PI * 613.0).sin()),
            )
            .unwrap(),
        );
    }
    let input = AudioBuffer::from_channels(vec![left, right]).unwrap();
    let render = || {
        if mode == "legacy" {
            fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 2.4,
                    damping: 0.42,
                    size: 0.67,
                    mix: 0.35,
                    sample_rate: rate,
                },
            )
            .unwrap()
        } else {
            stereo_fdn_reverb(
                &input,
                StereoFdnReverbSpec {
                    decay_seconds: 2.4,
                    damping: 0.42,
                    size: 0.67,
                    mix: 0.35,
                    width: 0.75,
                    predelay_seconds: 0.0,
                    sample_rate: rate,
                },
            )
            .unwrap()
        }
    };
    black_box(render()); // warm-up, dropped before timed runs
    let mut elapsed = Vec::new();
    let mut final_output = None;
    for _ in 0..5 {
        let start = Instant::now();
        let output = black_box(render());
        elapsed.push(start.elapsed().as_secs_f64() * 1_000.0);
        final_output = Some(output);
    }
    let output = final_output.unwrap();
    let mut hasher = Sha256::new();
    let mut peak = 0.0_f64;
    let mut saturated = 0_u64;
    let mut squares = [0.0_f64; 2];
    let mut cross = 0.0_f64;
    let left = output.channel(0).unwrap();
    let right = output.channel(1).unwrap();
    for (&sample_l, &sample_r) in left.iter().zip(right) {
        let l = sample_l.to_f64();
        let r = sample_r.to_f64();
        peak = peak.max(l.abs()).max(r.abs());
        saturated += u64::from(
            sample_l == Sample::MAX
                || sample_l == Sample::MIN
                || sample_r == Sample::MAX
                || sample_r == Sample::MIN,
        );
        squares[0] += l * l;
        squares[1] += r * r;
        cross += l * r;
        hasher.update(sample_l.raw().to_le_bytes());
        hasher.update(sample_r.raw().to_le_bytes());
    }
    let denom = (squares[0] * squares[1]).sqrt();
    let correlation = if denom == 0.0 { 0.0 } else { cross / denom };
    let mid_rms = (left
        .iter()
        .zip(right)
        .map(|(&l, &r)| ((l.to_f64() + r.to_f64()) * 0.5).powi(2))
        .sum::<f64>()
        / frames.max(1) as f64)
        .sqrt();
    let side_rms = (left
        .iter()
        .zip(right)
        .map(|(&l, &r)| ((l.to_f64() - r.to_f64()) * 0.5).powi(2))
        .sum::<f64>()
        / frames.max(1) as f64)
        .sqrt();
    let side_mid_db = if mid_rms == 0.0 || side_rms == 0.0 {
        f64::NEG_INFINITY
    } else {
        20.0 * (side_rms / mid_rms).log10()
    };
    elapsed.sort_by(f64::total_cmp);
    println!(
        "mode={mode} frames={frames} channels=2 runs_ms={elapsed:?} median_ms={:.3} peak={peak:.9} saturated_samples={saturated} rms_l={:.9} rms_r={:.9} correlation={correlation:.9} side_mid_db={side_mid_db:.3} raw_q4_28_sha256={:x}",
        elapsed[2],
        (squares[0] / frames.max(1) as f64).sqrt(),
        (squares[1] / frames.max(1) as f64).sqrt(),
        hasher.finalize(),
    );
}
