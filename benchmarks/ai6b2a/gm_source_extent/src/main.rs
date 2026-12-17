use functone_core::{FrameCount, SampleRate, content_hash};
use functone_dsp::presets::gm::{ALL_GM_PERCUSSION_PRESETS, GmPresetId};
use std::fmt::Write as _;

fn hex(hash: &[u8]) -> String {
    let mut s = String::new();
    for b in hash {
        write!(&mut s, "{b:02x}").unwrap();
    }
    s
}
fn max_diff(a: &[functone_core::Sample], b: &[functone_core::Sample]) -> (usize, u64) {
    let mut n = 0;
    let mut max = 0;
    for (x, y) in a.iter().zip(b) {
        let d = (i64::from(x.raw()) - i64::from(y.raw())).unsigned_abs();
        if d > 0 {
            n += 1;
        }
        max = max.max(d);
    }
    (n, max)
}
fn emit(
    kind: &str,
    name: &str,
    number: u32,
    gate: u64,
    release: u64,
    renders: [&functone_core::AudioBuffer; 4],
) {
    let [short, long, repeat, long_repeat] = renders;
    let a = short.channel(0).unwrap();
    let b = long.channel(0).unwrap();
    let (different, max) = max_diff(a, &b[..a.len()]);
    println!(
        "{kind},{number},{name},{gate},{release},{},{},{},{},{},{},{},{},{},{},{}",
        short.frame_count(),
        long.frame_count(),
        different,
        max,
        a.last().unwrap().raw(),
        b.last().unwrap().raw(),
        short == repeat,
        long == long_repeat,
        hex(&content_hash(short, SampleRate::new(48000).unwrap())),
        hex(&content_hash(long, SampleRate::new(48000).unwrap())),
        b.iter().all(|s| s.raw() == 0)
    );
}
fn main() {
    let rate = SampleRate::new(48000).unwrap();
    println!(
        "kind,number,name,gate_frames,release_frames,short_frames,long_frames,prefix_different_samples,prefix_max_abs_raw_diff,gate_last_raw,extended_last_raw,short_repeat_exact,long_repeat_exact,short_sha256,long_sha256,extended_all_zero"
    );
    for id in ALL_GM_PERCUSSION_PRESETS {
        for gate in [480_u64, 2400, 9600, 48000] {
            for release in [280_u64, 4800] {
                let short = id.render(0.8, FrameCount::new(gate), rate).unwrap();
                let longer = id
                    .render(0.8, FrameCount::new(gate + release + 1), rate)
                    .unwrap();
                let repeat = id.render(0.8, FrameCount::new(gate), rate).unwrap();
                let long_repeat = id
                    .render(0.8, FrameCount::new(gate + release + 1), rate)
                    .unwrap();
                emit(
                    "percussion",
                    id.name(),
                    u32::from(id.note_number()),
                    gate,
                    release,
                    [&short, &longer, &repeat, &long_repeat],
                );
            }
        }
    }
    let melodic = [
        ("electric_piano_1", GmPresetId::ElectricPiano1, 220.0),
        ("finger_bass", GmPresetId::ElectricBassFinger, 110.0),
        ("muted_guitar", GmPresetId::ElectricGuitarMuted, 220.0),
        ("alto_sax", GmPresetId::AltoSax, 220.0),
        ("vibraphone", GmPresetId::Vibraphone, 220.0),
        ("warm_pad", GmPresetId::Pad2Warm, 220.0),
    ];
    for (name, id, freq) in melodic {
        for gate in [480_u64, 2400, 9600, 48000] {
            for release in [280_u64, 4800] {
                let short = id.render(freq, 0.8, FrameCount::new(gate), rate).unwrap();
                let longer = id
                    .render(freq, 0.8, FrameCount::new(gate + release + 1), rate)
                    .unwrap();
                let repeat = id.render(freq, 0.8, FrameCount::new(gate), rate).unwrap();
                let long_repeat = id
                    .render(freq, 0.8, FrameCount::new(gate + release + 1), rate)
                    .unwrap();
                emit(
                    "instrument",
                    name,
                    u32::from(id.program_number()),
                    gate,
                    release,
                    [&short, &longer, &repeat, &long_repeat],
                );
            }
        }
    }
}
