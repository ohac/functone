//! Manual H.3f.5 measurements. These tests are ignored by ordinary `cargo test`.
//!
//! Run in Release, serially, for example:
//! `cargo test -p functone-project --test model_layout_measurements --release -- --ignored --nocapture --test-threads=1`

use std::collections::BTreeMap;
use std::hint::black_box;
use std::mem::{align_of, size_of};
use std::time::{Duration, Instant};

use functone_project::FiniteF64;
use functone_project::Rational;
use functone_project::model::{
    AssetDefinition, AssetId, AssetPath, AssetPathError, AudioAssetFormat, BuiltinValue,
    ControlCurve, ControlDefinition, ControlInterpolation, ControlPoint, FileHash, FileHashError,
    LiteralValue, SignalBinding, StaticBinding, TempoMapId, TypedLiteral,
};

// This is emitted into LLVM IR for the wasm32-unknown-unknown layout check.
// Every entry is a size, alignment pair in the order listed by layout_values().
#[used]
static H3F5_LAYOUT_EXPORT: [usize; 54] = [
    size_of::<AssetId>(),
    align_of::<AssetId>(),
    size_of::<AssetPath>(),
    align_of::<AssetPath>(),
    size_of::<FileHash>(),
    align_of::<FileHash>(),
    size_of::<std::option::Option<FileHash>>(),
    align_of::<std::option::Option<FileHash>>(),
    size_of::<AudioAssetFormat>(),
    align_of::<AudioAssetFormat>(),
    size_of::<AssetDefinition>(),
    align_of::<AssetDefinition>(),
    size_of::<std::option::Option<AssetDefinition>>(),
    align_of::<std::option::Option<AssetDefinition>>(),
    size_of::<AssetPathError>(),
    align_of::<AssetPathError>(),
    size_of::<FileHashError>(),
    align_of::<FileHashError>(),
    size_of::<FiniteF64>(),
    align_of::<FiniteF64>(),
    size_of::<Rational>(),
    align_of::<Rational>(),
    size_of::<TempoMapId>(),
    align_of::<TempoMapId>(),
    size_of::<ControlInterpolation>(),
    align_of::<ControlInterpolation>(),
    size_of::<ControlPoint<i64>>(),
    align_of::<ControlPoint<i64>>(),
    size_of::<ControlPoint<Rational>>(),
    align_of::<ControlPoint<Rational>>(),
    size_of::<Vec<FiniteF64>>(),
    align_of::<Vec<FiniteF64>>(),
    size_of::<Vec<ControlPoint<i64>>>(),
    align_of::<Vec<ControlPoint<i64>>>(),
    size_of::<Vec<ControlPoint<Rational>>>(),
    align_of::<Vec<ControlPoint<Rational>>>(),
    size_of::<ControlCurve>(),
    align_of::<ControlCurve>(),
    size_of::<ControlDefinition>(),
    align_of::<ControlDefinition>(),
    size_of::<Box<ControlDefinition>>(),
    align_of::<Box<ControlDefinition>>(),
    size_of::<std::option::Option<ControlDefinition>>(),
    align_of::<std::option::Option<ControlDefinition>>(),
    size_of::<BuiltinValue>(),
    align_of::<BuiltinValue>(),
    size_of::<TypedLiteral>(),
    align_of::<TypedLiteral>(),
    size_of::<LiteralValue>(),
    align_of::<LiteralValue>(),
    size_of::<StaticBinding>(),
    align_of::<StaticBinding>(),
    size_of::<SignalBinding>(),
    align_of::<SignalBinding>(),
];

fn report_layout() {
    macro_rules! row {
        ($name:literal, $ty:ty) => {
            println!(
                "layout,{},{},{}",
                $name,
                size_of::<$ty>(),
                align_of::<$ty>()
            );
        };
    }
    println!("layout_header,type,size_bytes,align_bytes");
    row!("AssetId", AssetId);
    row!("AssetPath", AssetPath);
    row!("FileHash", FileHash);
    row!("Option<FileHash>", std::option::Option<FileHash>);
    row!("AudioAssetFormat", AudioAssetFormat);
    row!("AssetDefinition", AssetDefinition);
    row!(
        "Option<AssetDefinition>",
        std::option::Option<AssetDefinition>
    );
    row!("AssetPathError", AssetPathError);
    row!("FileHashError", FileHashError);
    row!("FiniteF64", FiniteF64);
    row!("Rational", Rational);
    row!("TempoMapId", TempoMapId);
    row!("ControlInterpolation", ControlInterpolation);
    row!("ControlPoint<i64>", ControlPoint<i64>);
    row!("ControlPoint<Rational>", ControlPoint<Rational>);
    row!("Vec<FiniteF64>", Vec<FiniteF64>);
    row!("Vec<ControlPoint<i64>>", Vec<ControlPoint<i64>>);
    row!("Vec<ControlPoint<Rational>>", Vec<ControlPoint<Rational>>);
    row!("ControlCurve", ControlCurve);
    row!("ControlDefinition", ControlDefinition);
    row!("Box<ControlDefinition>", Box<ControlDefinition>);
    row!("ControlDefinition_payload", ControlDefinition);
    row!(
        "Option<ControlDefinition>",
        std::option::Option<ControlDefinition>
    );
    row!("BuiltinValue", BuiltinValue);
    row!("TypedLiteral", TypedLiteral);
    row!("LiteralValue", LiteralValue);
    row!("StaticBinding", StaticBinding);
    row!("SignalBinding", SignalBinding);
}

#[derive(Clone, Copy, Debug)]
enum ControlKind {
    Samples,
    Frame,
    Seconds,
    Beat,
}

impl ControlKind {
    fn name(self) -> &'static str {
        match self {
            Self::Samples => "samples",
            Self::Frame => "frame",
            Self::Seconds => "seconds",
            Self::Beat => "beat",
        }
    }
}

#[derive(Clone, PartialEq)]
enum MeasuredModel {
    Control(ControlDefinition),
    AssetVec(Vec<AssetDefinition>),
    AssetMap(BTreeMap<AssetId, AssetDefinition>),
}

impl MeasuredModel {
    fn len(&self) -> usize {
        match self {
            Self::Control(ControlDefinition::Samples { values, .. }) => values.len(),
            Self::Control(ControlDefinition::Curve(ControlCurve::Frame { points })) => points.len(),
            Self::Control(ControlDefinition::Curve(ControlCurve::Seconds { points })) => {
                points.len()
            }
            Self::Control(ControlDefinition::Curve(ControlCurve::Beat { points, .. })) => {
                points.len()
            }
            Self::Control(ControlDefinition::Constant { .. }) => 1,
            Self::AssetVec(values) => values.len(),
            Self::AssetMap(values) => values.len(),
        }
    }

    fn capacity(&self) -> String {
        match self {
            Self::Control(ControlDefinition::Samples { values, .. }) => {
                values.capacity().to_string()
            }
            Self::Control(ControlDefinition::Curve(ControlCurve::Frame { points })) => {
                points.capacity().to_string()
            }
            Self::Control(ControlDefinition::Curve(ControlCurve::Seconds { points })) => {
                points.capacity().to_string()
            }
            Self::Control(ControlDefinition::Curve(ControlCurve::Beat { points, .. })) => {
                points.capacity().to_string()
            }
            Self::Control(ControlDefinition::Constant { .. }) => "n/a".to_owned(),
            Self::AssetVec(values) => values.capacity().to_string(),
            Self::AssetMap(_) => "n/a (BTreeMap)".to_owned(),
        }
    }

    fn edit_edge(&mut self, last: bool) {
        match self {
            Self::Control(ControlDefinition::Samples { values, .. }) => {
                let index = if last { values.len() - 1 } else { 0 };
                values[index] = FiniteF64::new(3.0).unwrap();
            }
            Self::Control(ControlDefinition::Curve(curve)) => match curve {
                ControlCurve::Frame { points } => {
                    let index = if last { points.len() - 1 } else { 0 };
                    points[index].value = FiniteF64::new(3.0).unwrap();
                }
                ControlCurve::Seconds { points } | ControlCurve::Beat { points, .. } => {
                    let index = if last { points.len() - 1 } else { 0 };
                    points[index].value = FiniteF64::new(3.0).unwrap();
                }
            },
            Self::Control(ControlDefinition::Constant { value }) => {
                *value = FiniteF64::new(3.0).unwrap();
            }
            Self::AssetVec(values) => {
                let index = if last { values.len() - 1 } else { 0 };
                set_asset_marker(&mut values[index]);
            }
            Self::AssetMap(values) => {
                let key = if last {
                    values.keys().next_back().unwrap().clone()
                } else {
                    values.keys().next().unwrap().clone()
                };
                set_asset_marker(values.get_mut(&key).unwrap());
            }
        }
    }

    fn remove_last(&mut self) {
        match self {
            Self::Control(ControlDefinition::Samples { values, .. }) => {
                values.pop();
            }
            Self::Control(ControlDefinition::Curve(curve)) => match curve {
                ControlCurve::Frame { points } => {
                    points.pop();
                }
                ControlCurve::Seconds { points } | ControlCurve::Beat { points, .. } => {
                    points.pop();
                }
            },
            Self::Control(ControlDefinition::Constant { .. }) => panic!("not a collection"),
            Self::AssetVec(values) => {
                values.pop();
            }
            Self::AssetMap(values) => {
                values.pop_last();
            }
        }
    }

    fn owned_bytes(&self, owned_string_capacity: usize) -> usize {
        match self {
            Self::Control(definition) => {
                let (capacity, element_size) = match definition {
                    ControlDefinition::Samples { values, .. } => {
                        (values.capacity(), size_of::<FiniteF64>())
                    }
                    ControlDefinition::Curve(ControlCurve::Frame { points }) => {
                        (points.capacity(), size_of::<ControlPoint<i64>>())
                    }
                    ControlDefinition::Curve(ControlCurve::Seconds { points }) => {
                        (points.capacity(), size_of::<ControlPoint<Rational>>())
                    }
                    ControlDefinition::Curve(ControlCurve::Beat { points, .. }) => {
                        (points.capacity(), size_of::<ControlPoint<Rational>>())
                    }
                    ControlDefinition::Constant { .. } => (0, 0),
                };
                size_of::<ControlDefinition>() + capacity * element_size + owned_string_capacity
            }
            Self::AssetVec(values) => {
                size_of::<Vec<AssetDefinition>>()
                    + values.capacity() * size_of::<AssetDefinition>()
                    + owned_string_capacity
            }
            Self::AssetMap(values) => {
                size_of::<BTreeMap<AssetId, AssetDefinition>>()
                    + values.len() * (size_of::<AssetId>() + size_of::<AssetDefinition>())
                    + owned_string_capacity
            }
        }
    }
}

fn measured_value(index: usize) -> FiniteF64 {
    FiniteF64::new((index % 2048) as f64 / 1024.0 - 1.0).unwrap()
}

fn build_control(kind: ControlKind, count: usize, incremental: bool) -> (MeasuredModel, usize) {
    match kind {
        ControlKind::Samples => {
            let mut values = if incremental {
                Vec::new()
            } else {
                Vec::with_capacity(count)
            };
            for index in 0..count {
                values.push(measured_value(index));
            }
            (
                MeasuredModel::Control(ControlDefinition::Samples { start: -17, values }),
                0,
            )
        }
        ControlKind::Frame => {
            let mut points = if incremental {
                Vec::new()
            } else {
                Vec::with_capacity(count)
            };
            for index in 0..count {
                points.push(ControlPoint {
                    at: (index as i64) * 16,
                    value: measured_value(index),
                    interpolation: if index % 2 == 0 {
                        ControlInterpolation::Step
                    } else {
                        ControlInterpolation::Linear
                    },
                });
            }
            (
                MeasuredModel::Control(ControlDefinition::Curve(ControlCurve::Frame { points })),
                0,
            )
        }
        ControlKind::Seconds => {
            let mut points = Vec::with_capacity(count);
            for index in 0..count {
                points.push(ControlPoint {
                    at: Rational::new(index as i64, 1024).unwrap(),
                    value: measured_value(index),
                    interpolation: if index % 2 == 0 {
                        ControlInterpolation::Step
                    } else {
                        ControlInterpolation::Linear
                    },
                });
            }
            (
                MeasuredModel::Control(ControlDefinition::Curve(ControlCurve::Seconds { points })),
                0,
            )
        }
        ControlKind::Beat => {
            let tempo_text = String::with_capacity(16);
            let mut tempo_text = tempo_text;
            tempo_text.push_str("main_tempo");
            let tempo_capacity = tempo_text.capacity();
            let tempo_map = TempoMapId::try_from(tempo_text).unwrap();
            let mut points = Vec::with_capacity(count);
            for index in 0..count {
                points.push(ControlPoint {
                    at: Rational::new(index as i64, 960).unwrap(),
                    value: measured_value(index),
                    interpolation: if index % 2 == 0 {
                        ControlInterpolation::Step
                    } else {
                        ControlInterpolation::Linear
                    },
                });
            }
            (
                MeasuredModel::Control(ControlDefinition::Curve(ControlCurve::Beat {
                    tempo_map,
                    points,
                })),
                tempo_capacity,
            )
        }
    }
}

fn fixed_string(length: usize, byte: u8) -> String {
    let mut value = String::with_capacity(length);
    value.extend(std::iter::repeat_n(byte as char, length));
    value
}

fn asset_path(index: usize) -> (AssetPath, usize) {
    let mut value = String::with_capacity(48);
    value.push_str("assets/");
    value.push_str(&format!("{index:041}"));
    assert_eq!(value.len(), 48);
    let capacity = value.capacity();
    (AssetPath::try_from(value).unwrap(), capacity)
}

fn asset_id(index: usize) -> (AssetId, usize) {
    let mut value = String::with_capacity(16);
    value.push('a');
    value.push_str(&format!("{index:015}"));
    assert_eq!(value.len(), 16);
    let capacity = value.capacity();
    (AssetId::try_from(value).unwrap(), capacity)
}

fn build_asset(index: usize, full: bool) -> (AssetDefinition, usize) {
    let (path, mut string_capacity) = asset_path(index);
    let name = if full {
        let value = fixed_string(32, b'N');
        string_capacity += value.capacity();
        Some(value)
    } else {
        None
    };
    let description = if full {
        let value = fixed_string(128, b'D');
        string_capacity += value.capacity();
        Some(value)
    } else {
        None
    };
    let hash = if full {
        let mut bytes = [0_u8; 32];
        for (offset, byte) in bytes.iter_mut().enumerate() {
            *byte = (index as u8).wrapping_add(offset as u8);
        }
        Some(FileHash::from_bytes(bytes))
    } else {
        None
    };
    (
        AssetDefinition::Audio {
            name,
            description,
            path,
            format: AudioAssetFormat::Wav,
            file_hash: hash,
        },
        string_capacity,
    )
}

fn build_assets(count: usize, full: bool, map: bool) -> (MeasuredModel, usize) {
    let mut strings = 0;
    if map {
        let mut values = BTreeMap::new();
        for index in 0..count {
            let (key, capacity) = asset_id(index);
            strings += capacity;
            let (asset, asset_strings) = build_asset(index, full);
            strings += asset_strings;
            values.insert(key, asset);
        }
        (MeasuredModel::AssetMap(values), strings)
    } else {
        let mut values = Vec::with_capacity(count);
        for index in 0..count {
            let (asset, asset_strings) = build_asset(index, full);
            strings += asset_strings;
            values.push(asset);
        }
        (MeasuredModel::AssetVec(values), strings)
    }
}

fn set_asset_marker(asset: &mut AssetDefinition) {
    match asset {
        AssetDefinition::Audio { name, .. } => *name = Some("changed".to_owned()),
    }
}

fn millis(samples: &[Duration]) -> (f64, f64, f64) {
    let mut values = samples
        .iter()
        .map(Duration::as_secs_f64)
        .collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    let ms = |value: f64| value * 1000.0;
    (
        ms(values[0]),
        ms(values[values.len() / 2]),
        ms(values[values.len() - 1]),
    )
}

fn report_times(label: &str, count: usize, samples: &[Duration]) {
    let (min, median, max) = millis(samples);
    println!(
        "timing,{label},count={count},min_ms={min:.3},median_ms={median:.3},max_ms={max:.3},median_ns_per_element={:.2}",
        median * 1_000_000.0 / count.max(1) as f64
    );
}

fn measure_eq(model: &MeasuredModel, case: &str) -> (Duration, bool) {
    let mut altered = model.clone();
    let expected = match case {
        "EQ1" => true,
        "EQ2" => {
            altered.edit_edge(false);
            false
        }
        "EQ3" => {
            altered.edit_edge(true);
            false
        }
        "EQ4" => {
            altered.remove_last();
            false
        }
        _ => unreachable!(),
    };
    let repetitions = (1_000_000 / model.len().max(1)).max(1);
    let started = Instant::now();
    let mut observed = true;
    for _ in 0..repetitions {
        observed &= black_box(&altered) == black_box(model);
    }
    let elapsed = started.elapsed();
    (elapsed / repetitions as u32, observed == expected)
}

fn report_measurements(label: &str, count: usize, strings: usize, model: MeasuredModel) {
    let capacity = model.capacity();
    let owned = model.owned_bytes(strings);
    let cloned = model.clone();
    assert_eq!(model.len(), cloned.len());
    assert!(
        matches!((&model, &cloned), (MeasuredModel::Control(a), MeasuredModel::Control(b)) if a == b)
            || matches!((&model, &cloned), (MeasuredModel::AssetVec(a), MeasuredModel::AssetVec(b)) if a == b)
            || matches!((&model, &cloned), (MeasuredModel::AssetMap(a), MeasuredModel::AssetMap(b)) if a == b)
    );
    println!(
        "workload,{label},len={},capacity={capacity},clone_capacity={},string_capacity_bytes={strings},owned_estimate_bytes={owned}",
        model.len(),
        cloned.capacity()
    );

    let mut construction = Vec::with_capacity(5);
    for _ in 0..5 {
        let started = Instant::now();
        let value = black_box(model.clone());
        construction.push(started.elapsed());
        black_box(value);
    }
    report_times(&format!("{label}_clone"), count, &construction);

    for case in ["EQ1", "EQ2", "EQ3", "EQ4"] {
        let mut durations = Vec::with_capacity(5);
        let mut valid = true;
        for _ in 0..5 {
            let (duration, result) = measure_eq(&model, case);
            durations.push(duration);
            valid &= result;
        }
        assert!(valid, "comparison result mismatch for {label} {case}");
        report_times(&format!("{label}_{case}"), count, &durations);
    }

    let mut drops = Vec::with_capacity(5);
    for _ in 0..5 {
        let value = model.clone();
        let started = Instant::now();
        drop(black_box(value));
        drops.push(started.elapsed());
    }
    report_times(&format!("{label}_drop_clone"), count, &drops);
    black_box(model);
}

fn run_rss_case(case: &str) {
    if case == "baseline" {
        black_box(0_usize);
        return;
    }
    let model = match case {
        "control-samples-1m-construct" => build_control(ControlKind::Samples, 1_000_000, false).0,
        "control-frame-1m-construct" => build_control(ControlKind::Frame, 1_000_000, false).0,
        "control-seconds-1m-construct" => build_control(ControlKind::Seconds, 1_000_000, false).0,
        "control-beat-1m-construct" => build_control(ControlKind::Beat, 1_000_000, false).0,
        "control-samples-1m-clone" => build_control(ControlKind::Samples, 1_000_000, false).0,
        "asset-vec-full-100k-construct" => build_assets(100_000, true, false).0,
        "asset-map-full-100k-construct" | "asset-map-full-100k-clone" => {
            build_assets(100_000, true, true).0
        }
        _ => panic!("unknown RSS case {case}"),
    };
    if case.ends_with("-clone") {
        black_box((model.clone(), model));
    } else {
        black_box(model);
    }
}

#[test]
#[ignore = "manual Release layout/performance/memory measurements"]
fn measure_h3f5_model_layout_and_workloads() {
    println!(
        "measurement_target={},rustc_profile=release,repeat=5,warmup=1",
        if cfg!(target_os = "wasi") {
            "wasm32-wasip1"
        } else {
            std::env::consts::ARCH
        }
    );
    if let Ok(case) = std::env::var("FUNCTONE_H3F5_RSS") {
        run_rss_case(&case);
        return;
    }
    report_layout();

    for kind in [
        ControlKind::Samples,
        ControlKind::Frame,
        ControlKind::Seconds,
        ControlKind::Beat,
    ] {
        for count in [1_000, 100_000, 1_000_000] {
            let _warmup = build_control(kind, count.min(1_000), false).0;
            let mut builds = Vec::with_capacity(5);
            let mut last = None;
            let mut capacity = 0;
            let mut strings = 0;
            for _ in 0..5 {
                drop(last.take());
                let started = Instant::now();
                let (model, string_capacity) = build_control(kind, count, false);
                builds.push(started.elapsed());
                capacity = model.capacity().parse().unwrap();
                strings = string_capacity;
                last = Some(model);
            }
            let label = format!("{}-{count}", kind.name());
            report_times(&format!("{label}_construct"), count, &builds);
            let model = last.unwrap();
            println!(
                "capacity,{label},len={},capacity={capacity},owned_estimate_bytes={}",
                model.len(),
                model.owned_bytes(strings)
            );
            report_measurements(&label, count, strings, model);
        }
    }

    for (kind, name) in [
        (ControlKind::Samples, "samples"),
        (ControlKind::Frame, "frame"),
    ] {
        let count = 1_000_000;
        for incremental in [false, true] {
            let mut times = Vec::with_capacity(5);
            let mut final_capacity = 0;
            for _ in 0..5 {
                let started = Instant::now();
                let (value, _) = build_control(kind, count, incremental);
                times.push(started.elapsed());
                final_capacity = value.capacity().parse().unwrap();
                black_box(value);
            }
            report_times(&format!("incremental_{name}_{incremental}"), count, &times);
            println!(
                "incremental_capacity,{name},{incremental},len={count},capacity={final_capacity},unused_slots={}",
                final_capacity - count
            );
        }
    }

    let count = 2_880_000;
    let mut builds = Vec::with_capacity(5);
    let mut last = None;
    for _ in 0..5 {
        drop(last.take());
        let started = Instant::now();
        let (model, _) = build_control(ControlKind::Samples, count, false);
        builds.push(started.elapsed());
        last = Some(model);
    }
    report_times("samples-1-minute-48khz_construct", count, &builds);
    let model = last.unwrap();
    println!(
        "long_samples,seconds=60,sample_rate=48000,len={},capacity={},payload_bytes={},owned_estimate_bytes={}",
        model.len(),
        model.capacity(),
        count * size_of::<FiniteF64>(),
        model.owned_bytes(0)
    );

    if std::env::var_os("FUNCTONE_H3F5_RUN_W5B").is_some() {
        let count = 14_400_000;
        let started = Instant::now();
        let (model, _) = build_control(ControlKind::Samples, count, false);
        let elapsed = started.elapsed();
        println!(
            "long_samples,seconds=300,sample_rate=48000,len={},capacity={},payload_bytes={},construction_ms={:.3}",
            model.len(),
            model.capacity(),
            count * size_of::<FiniteF64>(),
            elapsed.as_secs_f64() * 1000.0
        );
        black_box(model);
    } else {
        println!(
            "long_samples,W5b=not_run,set_FUNCTONE_H3F5_RUN_W5B=1_to_run (optional 115.2_MB payload stress case)"
        );
    }

    for map in [false, true] {
        for count in [1_000, 100_000] {
            for full in [false, true] {
                let label = format!(
                    "asset-{}-{}-{count}",
                    if map { "map" } else { "vec" },
                    if full { "full" } else { "minimal" }
                );
                let (warmup, _) = build_assets(count.min(100), full, map);
                black_box(warmup);
                let mut times = Vec::with_capacity(5);
                let mut last = None;
                let mut strings = 0;
                for _ in 0..5 {
                    drop(last.take());
                    let started = Instant::now();
                    let (model, capacity) = build_assets(count, full, map);
                    times.push(started.elapsed());
                    strings = capacity;
                    last = Some(model);
                }
                report_times(&format!("{label}_construct"), count, &times);
                report_measurements(&label, count, strings, last.unwrap());
            }
        }
    }
}
