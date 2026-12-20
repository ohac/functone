use std::time::{Duration, Instant};

use functone_core::{AudioBuffer, Sample, SampleRate};
use functone_dsp::{
    StereoFdnReverbEarlyReflectionsSpec, StereoFdnReverbSpec, stereo_fdn_reverb,
    stereo_fdn_reverb_early_reflections_plan, stereo_fdn_reverb_with_early_reflections,
};
use sha2::{Digest, Sha256};

const FRAMES: usize = 480_000;
const MIXES: [f64; 3] = [0.0, 0.3, 1.0];

fn input() -> AudioBuffer {
    let mut left = Vec::with_capacity(FRAMES);
    let mut right = Vec::with_capacity(FRAMES);
    for frame in 0..FRAMES {
        let t = frame as f64 / 48_000.0;
        let envelope = if frame < 32 { 1.0 } else { 0.12 };
        left.push(
            Sample::from_f64(
                envelope
                    * (0.31 * (t * 2.0 * core::f64::consts::PI * 220.0).sin()
                        + 0.07 * (t * 2.0 * core::f64::consts::PI * 997.0).sin()),
            )
            .unwrap(),
        );
        right.push(
            Sample::from_f64(
                envelope
                    * (0.27 * (t * 2.0 * core::f64::consts::PI * 277.0).sin()
                        - 0.05 * (t * 2.0 * core::f64::consts::PI * 613.0).sin()),
            )
            .unwrap(),
        );
    }
    AudioBuffer::from_channels(vec![left, right]).unwrap()
}

fn impulse(stereo: bool) -> AudioBuffer {
    let frames = 48_000;
    let mut left = vec![Sample::SILENCE; frames];
    let mut right = vec![Sample::SILENCE; frames];
    left[0] = Sample::ONE;
    right[0] = if stereo {
        Sample::from_f64(-0.5).unwrap()
    } else {
        Sample::ONE
    };
    if stereo {
        AudioBuffer::from_channels(vec![left, right]).unwrap()
    } else {
        AudioBuffer::from_channels(vec![left]).unwrap()
    }
}

fn render(input: &AudioBuffer, early_mix: f64) -> AudioBuffer {
    let reverb = StereoFdnReverbSpec {
        decay_seconds: 2.4,
        damping: 0.42,
        size: 0.67,
        mix: 0.35,
        width: 0.75,
        predelay_seconds: 0.0,
        sample_rate: SampleRate::new(48_000).unwrap(),
    };
    if early_mix == 0.0 {
        stereo_fdn_reverb(input, reverb).unwrap()
    } else {
        stereo_fdn_reverb_with_early_reflections(
            input,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb,
                early_reflections_mix: early_mix,
            },
        )
        .unwrap()
    }
}

fn hash(audio: &AudioBuffer) -> String {
    let mut hash = Sha256::new();
    for frame in 0..audio.frame_count() {
        for channel in 0..audio.channel_count() {
            let sample = audio.channel(channel).unwrap()[frame];
            hash.update(sample.raw().to_le_bytes());
        }
    }
    format!("{:x}", hash.finalize())
}

fn metrics(audio: &AudioBuffer) -> (f64, f64, f64, f64, f64, f64, usize) {
    let left = audio.channel(0).unwrap();
    let right = audio.channel(1).unwrap();
    let mut peak = 0.0_f64;
    let mut energy = 0.0_f64;
    let mut dot = 0.0_f64;
    let mut left_energy = 0.0_f64;
    let mut right_energy = 0.0_f64;
    let mut side_energy = 0.0_f64;
    let mut mid_energy = 0.0_f64;
    let mut fold_energy = 0.0_f64;
    let mut clipped = 0_usize;
    for (&l, &r) in left.iter().zip(right) {
        let l = l.to_f64();
        let r = r.to_f64();
        peak = peak.max(l.abs()).max(r.abs());
        energy += l * l + r * r;
        dot += l * r;
        left_energy += l * l;
        right_energy += r * r;
        let mid = (l + r) * 0.5;
        let side = (l - r) * 0.5;
        mid_energy += mid * mid;
        side_energy += side * side;
        fold_energy += mid * mid;
        clipped += usize::from(l >= 7.999_999_996 || l <= -8.0 || r >= 7.999_999_996 || r <= -8.0);
    }
    let frames = left.len() as f64;
    let correlation = dot / (left_energy * right_energy).sqrt();
    let side_mid_db = 20.0 * (side_energy / mid_energy).sqrt().log10();
    (
        peak,
        (energy / (2.0 * frames)).sqrt(),
        correlation,
        side_mid_db,
        (fold_energy / frames).sqrt(),
        frames,
        clipped,
    )
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn main() {
    let input = input();
    for early_mix in MIXES {
        let first = render(&input, early_mix);
        let second = render(&input, early_mix);
        assert_eq!(first, second);
        let mut elapsed = Vec::new();
        for _ in 0..6 {
            let start = Instant::now();
            let output = render(&input, early_mix);
            let duration = start.elapsed();
            assert_eq!(hash(&first), hash(&output));
            elapsed.push(duration);
        }
        let (peak, rms, correlation, side_mid_db, fold_rms, frames, clipped) = metrics(&first);
        println!(
            "early_mix={early_mix:.1} frames={frames:.0} peak={peak:.9} rms={rms:.9} correlation={correlation:.9} side_mid_db={side_mid_db:.6} fold_rms={fold_rms:.9} clipped={clipped} sha256={} median_ns={} samples_ns={:?}",
            hash(&first),
            median(elapsed.clone()).as_nanos(),
            elapsed.iter().map(Duration::as_nanos).collect::<Vec<_>>()
        );
    }
    let reverb = StereoFdnReverbSpec {
        decay_seconds: 1.8,
        damping: 0.45,
        size: 0.7,
        mix: 1.0,
        width: 0.8,
        predelay_seconds: 0.018,
        sample_rate: SampleRate::new(48_000).unwrap(),
    };
    let plan = stereo_fdn_reverb_early_reflections_plan(
        StereoFdnReverbEarlyReflectionsSpec {
            reverb,
            early_reflections_mix: 1.0,
        },
        48_000,
    )
    .unwrap();
    println!(
        "tap_frames_at_48k_size_0.7_with_18ms_predelay={:?}",
        plan.tap_delay_frames
    );
    for (label, impulse) in [
        ("mono_impulse", impulse(false)),
        ("stereo_impulse", impulse(true)),
    ] {
        for early_mix in MIXES {
            let output = render_impulse(&impulse, reverb, early_mix);
            let (peak, rms, correlation, side_mid_db, fold_rms, frames, clipped) = metrics(&output);
            println!(
                "fixture={label} early_mix={early_mix:.1} frames={frames:.0} peak={peak:.9} rms={rms:.9} correlation={correlation:.9} side_mid_db={side_mid_db:.6} fold_rms={fold_rms:.9} clipped={clipped} sha256={}",
                hash(&output)
            );
        }
    }
}

fn render_impulse(input: &AudioBuffer, reverb: StereoFdnReverbSpec, early_mix: f64) -> AudioBuffer {
    if early_mix == 0.0 {
        stereo_fdn_reverb(input, reverb).unwrap()
    } else {
        stereo_fdn_reverb_with_early_reflections(
            input,
            StereoFdnReverbEarlyReflectionsSpec {
                reverb,
                early_reflections_mix: early_mix,
            },
        )
        .unwrap()
    }
}
