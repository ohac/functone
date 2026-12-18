use functone_core::{FrameCount, SampleRate};
use functone_dsp::presets::gm::GmPresetId;

const RATE: u32 = 48_000;
const BASE_GATE: u64 = 12_857; // ties-to-even(0.5 * 60 / 112 * 48000)

#[derive(Clone, Copy)]
struct Preset {
    name: &'static str,
    gm_program: u8,
    id: GmPresetId,
}

const PRESETS: &[Preset] = &[
    Preset {
        name: "electric_piano_1",
        gm_program: 5,
        id: GmPresetId::ElectricPiano1,
    },
    Preset {
        name: "electric_guitar_muted",
        gm_program: 29,
        id: GmPresetId::ElectricGuitarMuted,
    },
    Preset {
        name: "electric_bass_finger",
        gm_program: 34,
        id: GmPresetId::ElectricBassFinger,
    },
    Preset {
        name: "alto_sax",
        gm_program: 66,
        id: GmPresetId::AltoSax,
    },
    Preset {
        name: "vibraphone",
        gm_program: 12,
        id: GmPresetId::Vibraphone,
    },
    Preset {
        name: "pad_2_warm",
        gm_program: 90,
        id: GmPresetId::Pad2Warm,
    },
];

fn dbfs(value: f64) -> f64 {
    if value <= 0.0 {
        f64::NEG_INFINITY
    } else {
        20.0 * value.log10()
    }
}

fn stats(samples: &[functone_core::Sample]) -> (f64, f64) {
    let peak = samples
        .iter()
        .map(|s| (f64::from(s.raw()) / 268_435_456.0).abs())
        .fold(0.0, f64::max);
    let rms = (samples
        .iter()
        .map(|s| {
            let x = f64::from(s.raw()) / 268_435_456.0;
            x * x
        })
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt();
    (peak, rms)
}

fn hz_for_midi(midi: u8) -> f64 {
    440.0 * 2.0_f64.powf((f64::from(midi) - 69.0) / 12.0)
}

fn emit(p: Preset, variation: &str, midi: u8, velocity: f64, frames: u64) {
    let rate = SampleRate::new(RATE).unwrap();
    let audio =
        p.id.render(hz_for_midi(midi), velocity, FrameCount::new(frames), rate)
            .unwrap();
    let samples = audio.channel(0).unwrap();
    let active_end = frames.min(4_800) as usize;
    let recent_count = frames.min(4_800) as usize;
    let (peak, rms) = stats(samples);
    let (_, first_100ms_rms) = stats(&samples[..active_end]);
    let (_, final_100ms_rms) = stats(&samples[samples.len() - recent_count..]);
    println!(
        "{},{},{},{},{:.9},{},{:.12},{:.9},{:.9},{:.9},{:.6},{:.6}",
        p.name,
        p.gm_program,
        variation,
        midi,
        velocity,
        frames,
        hz_for_midi(midi),
        peak,
        rms,
        first_100ms_rms,
        final_100ms_rms,
        dbfs(peak),
    );
}

fn main() {
    println!(
        "preset,gm_program_1_based,variation,midi_note,velocity,frames,frequency_hz,peak_linear,rms_full_window,first_100ms_rms,final_100ms_rms,peak_dbfs"
    );
    for p in PRESETS {
        emit(*p, "baseline_e4_v0.3_halfbeat112", 64, 0.3, BASE_GATE);
        emit(*p, "velocity_0.15", 64, 0.15, BASE_GATE);
        emit(*p, "velocity_0.60", 64, 0.60, BASE_GATE);
        emit(*p, "pitch_e2", 40, 0.3, BASE_GATE);
        emit(*p, "pitch_a5", 81, 0.3, BASE_GATE);
        emit(*p, "gate_quarterbeat112", 64, 0.3, 6_429);
        emit(*p, "gate_onebeat112", 64, 0.3, 25_714);
    }
}
