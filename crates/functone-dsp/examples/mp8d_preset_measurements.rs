//! Deterministic measurements for the four MP8d Stereo FDN presets.

use functone_core::{AudioBuffer, Sample, SampleRate};
use functone_dsp::presets::{
    EffectPresetId,
    effects::{
        stereo_fdn_reverb_chamber, stereo_fdn_reverb_hall, stereo_fdn_reverb_plate_style,
        stereo_fdn_reverb_small_room,
    },
};
use functone_dsp::stereo_fdn_reverb_with_early_reflections;

const RATE: usize = 48_000;
const FRAMES: usize = RATE * 3;

fn presets() -> [(
    EffectPresetId,
    functone_dsp::StereoFdnReverbEarlyReflectionsSpec,
); 4] {
    let rate = SampleRate::new(48_000).unwrap();
    [
        (
            EffectPresetId::StereoFdnReverbSmallRoom,
            stereo_fdn_reverb_small_room(rate),
        ),
        (
            EffectPresetId::StereoFdnReverbChamber,
            stereo_fdn_reverb_chamber(rate),
        ),
        (
            EffectPresetId::StereoFdnReverbHall,
            stereo_fdn_reverb_hall(rate),
        ),
        (
            EffectPresetId::StereoFdnReverbPlateStyle,
            stereo_fdn_reverb_plate_style(rate),
        ),
    ]
}

fn fixture(impulse: bool) -> AudioBuffer {
    let mut left = vec![Sample::SILENCE; FRAMES];
    let mut right = vec![Sample::SILENCE; FRAMES];
    if impulse {
        left[0] = Sample::ONE;
        right[0] = Sample::ONE;
    } else {
        // Two seconds of a deterministic chord-like signal followed by one
        // second of silence to expose each preset's decay behavior.
        for frame in 0..RATE * 2 {
            let t = frame as f64 / RATE as f64;
            let fade = (1.0 - frame as f64 / (RATE * 2) as f64).powi(2);
            let l = fade
                * (0.16 * (t * 2.0 * core::f64::consts::PI * 110.0).sin()
                    + 0.11 * (t * 2.0 * core::f64::consts::PI * 164.81).sin()
                    + 0.08 * (t * 2.0 * core::f64::consts::PI * 220.0).sin());
            let r = fade
                * (0.15 * (t * 2.0 * core::f64::consts::PI * 110.0).sin()
                    + 0.10 * (t * 2.0 * core::f64::consts::PI * 164.81).sin()
                    + 0.09 * (t * 2.0 * core::f64::consts::PI * 220.0).sin());
            left[frame] = Sample::from_f64(l).unwrap();
            right[frame] = Sample::from_f64(r).unwrap();
        }
    }
    AudioBuffer::from_channels(vec![left, right]).unwrap()
}

#[derive(Clone, Copy)]
struct Metrics {
    peak: f64,
    rms: f64,
    corr: f64,
    side_mid_db: f64,
    fold_rms: f64,
    saturated: usize,
}

fn metrics(audio: &AudioBuffer, range: std::ops::Range<usize>) -> Metrics {
    let left = &audio.channel(0).unwrap()[range.clone()];
    let right = &audio.channel(1).unwrap()[range];
    let mut peak = 0.0_f64;
    let mut energy = 0.0;
    let mut dot = 0.0;
    let mut left_energy = 0.0;
    let mut right_energy = 0.0;
    let mut mid_energy = 0.0;
    let mut side_energy = 0.0;
    let mut fold_energy = 0.0;
    let mut saturated = 0;
    for (&ls, &rs) in left.iter().zip(right) {
        let l = ls.to_f64();
        let r = rs.to_f64();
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
        saturated += usize::from(ls.raw() == i32::MAX || ls.raw() == i32::MIN);
        saturated += usize::from(rs.raw() == i32::MAX || rs.raw() == i32::MIN);
    }
    let frames = left.len() as f64;
    Metrics {
        peak,
        rms: (energy / (2.0 * frames)).sqrt(),
        corr: dot / (left_energy * right_energy).sqrt(),
        side_mid_db: 20.0 * (side_energy / mid_energy).sqrt().log10(),
        fold_rms: (fold_energy / frames).sqrt(),
        saturated,
    }
}

fn main() {
    let impulse = fixture(true);
    let music = fixture(false);
    for (id, spec) in presets() {
        let impulse_out = stereo_fdn_reverb_with_early_reflections(&impulse, spec).unwrap();
        let impulse_repeat = stereo_fdn_reverb_with_early_reflections(&impulse, spec).unwrap();
        assert_eq!(impulse_out, impulse_repeat);
        let music_out = stereo_fdn_reverb_with_early_reflections(&music, spec).unwrap();
        let active = metrics(&music_out, 0..RATE * 2);
        let tail_early = metrics(&music_out, RATE * 2..RATE * 5 / 2);
        let tail_late = metrics(&music_out, RATE * 5 / 2..FRAMES);
        let impulse_metrics = metrics(&impulse_out, 0..FRAMES);
        println!(
            "id={} input=impulse frames={} peak={:.9} rms={:.9} corr={:.9} side_mid_db={:.6} fold_rms={:.9} saturated={}",
            id.name(),
            impulse_out.frame_count(),
            impulse_metrics.peak,
            impulse_metrics.rms,
            impulse_metrics.corr,
            impulse_metrics.side_mid_db,
            impulse_metrics.fold_rms,
            impulse_metrics.saturated
        );
        println!(
            "id={} input=music active_peak={:.9} active_rms={:.9} active_corr={:.9} active_side_mid_db={:.6} active_fold_rms={:.9} tail_2.0_2.5s_rms={:.9} tail_2.5_3.0s_rms={:.9} saturated={}",
            id.name(),
            active.peak,
            active.rms,
            active.corr,
            active.side_mid_db,
            active.fold_rms,
            tail_early.rms,
            tail_late.rms,
            active.saturated + tail_early.saturated + tail_late.saturated
        );
    }
}
