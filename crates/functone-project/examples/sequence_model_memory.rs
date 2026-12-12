//! Construct Sequence Model workloads for manual memory and timing inspection.
//!
//! This example is intentionally not a test or benchmark target. Run one
//! workload per process, for example:
//!
//! ```text
//! cargo build -p functone-project --release --example sequence_model_memory
//! ./target/release/examples/sequence_model_memory W2
//! ```

use std::fmt::Write as _;
use std::hint::black_box;
use std::mem::size_of;
use std::time::Instant;

use functone_project::model::{
    NoteEvent, NoteEventId, Pitch, SequenceDefaults, SequenceDefinition, SequenceId,
    SequenceInstance, SequenceInstanceId, TempoMapId, TuningId,
};
use functone_project::{FiniteF64, Rational};

#[derive(Clone, Copy)]
struct Workload {
    name: &'static str,
    notes: usize,
    instances: usize,
    length: i64,
}

fn workload(name: &str) -> Option<Workload> {
    Some(match name {
        "W0" => Workload {
            name: "W0",
            notes: 0,
            instances: 0,
            length: 1,
        },
        "W1" => Workload {
            name: "W1",
            notes: 10_000,
            instances: 0,
            length: 20_000,
        },
        "W2" => Workload {
            name: "W2",
            notes: 100_000,
            instances: 0,
            length: 200_000,
        },
        "W3" => Workload {
            name: "W3",
            notes: 1_000_000,
            instances: 0,
            length: 2_000_000,
        },
        "W4" => Workload {
            name: "W4",
            notes: 0,
            instances: 10_000,
            length: 1,
        },
        _ => return None,
    })
}

fn fixed_id(prefix: char, index: usize) -> String {
    let mut value = String::with_capacity(8);
    write!(&mut value, "{prefix}{index:07}").expect("writing to String cannot fail");
    assert_eq!(value.len(), 8);
    value
}

fn shared_sequence_id() -> String {
    let mut value = String::with_capacity(8);
    value.push_str("phrase01");
    value
}

fn build(workload: Workload) -> (SequenceDefinition, usize, std::time::Duration) {
    let started = Instant::now();
    let mut sequence = SequenceDefinition::new(
        Rational::new(workload.length, 1).expect("fixed workload length is representable"),
    );
    sequence.notes = Vec::with_capacity(workload.notes);
    sequence.instances = Vec::with_capacity(workload.instances);
    let mut owned_id_capacity = 0_usize;

    for index in 0..workload.notes {
        let id_text = fixed_id('n', index);
        owned_id_capacity += id_text.capacity();
        let id = NoteEventId::try_from(id_text).expect("generated Note ID is valid");
        sequence.notes.push(NoteEvent {
            id,
            start: Rational::new(index as i64, 1).expect("workload index fits Rational"),
            duration: Rational::one(),
            gate: Rational::one(),
            pitch: Pitch::Degree(60),
            amplitude: FiniteF64::ONE,

            pan: None,
        });
    }

    for index in 0..workload.instances {
        let id_text = fixed_id('i', index);
        owned_id_capacity += id_text.capacity();
        let id = SequenceInstanceId::try_from(id_text).expect("generated Instance ID is valid");

        let target_text = shared_sequence_id();
        owned_id_capacity += target_text.capacity();
        let target = SequenceId::try_from(target_text).expect("fixed Sequence ID is valid");
        sequence.instances.push(SequenceInstance::new(id, target));
    }

    (sequence, owned_id_capacity, started.elapsed())
}

fn checked_storage_estimate(sequence: &SequenceDefinition, string_capacity: usize) -> usize {
    size_of::<SequenceDefinition>()
        + sequence.notes.capacity() * size_of::<NoteEvent>()
        + sequence.instances.capacity() * size_of::<SequenceInstance>()
        + string_capacity
}

fn main() {
    let Some(name) = std::env::args().nth(1) else {
        eprintln!("usage: sequence_model_memory W0|W1|W2|W3|W4");
        std::process::exit(2);
    };
    let Some(workload) = workload(&name) else {
        eprintln!("unknown workload {name:?}; use W0, W1, W2, W3, or W4");
        std::process::exit(2);
    };

    let (sequence, owned_id_capacity, build_time) = build(workload);
    let sequence = black_box(sequence);
    let owned_estimate = checked_storage_estimate(&sequence, owned_id_capacity);
    let target = if cfg!(target_os = "wasi") {
        "wasm32-wasip1"
    } else if cfg!(target_arch = "wasm32") {
        "wasm32 (unknown-unknown or other wasm target)"
    } else {
        std::env::consts::ARCH
    };

    println!("workload={}", workload.name);
    println!("target={target}");
    println!(
        "notes={} note_capacity={}",
        sequence.notes.len(),
        sequence.notes.capacity()
    );
    println!(
        "instances={} instance_capacity={}",
        sequence.instances.len(),
        sequence.instances.capacity()
    );
    println!("explicit_length={}/1", workload.length);
    println!(
        "owned_id_string_capacity_bytes={owned_id_capacity} (exact backing String capacities before ownership move)"
    );
    println!(
        "inline_size_bytes: SequenceDefinition={} Vec<SequenceDefinition>={} SequenceDefaults={} String={} Option<String>={} NoteEvent={} SequenceInstance={} SequenceId={} NoteEventId={} SequenceInstanceId={} TuningId={} Option<TuningId>={} TempoMapId={} Option<TempoMapId>={} Rational={} Pitch={} FiniteF64={} Vec<NoteEvent>={} Vec<SequenceInstance>={}",
        size_of::<SequenceDefinition>(),
        size_of::<Vec<SequenceDefinition>>(),
        size_of::<SequenceDefaults>(),
        size_of::<String>(),
        size_of::<Option<String>>(),
        size_of::<NoteEvent>(),
        size_of::<SequenceInstance>(),
        size_of::<SequenceId>(),
        size_of::<NoteEventId>(),
        size_of::<SequenceInstanceId>(),
        size_of::<TuningId>(),
        size_of::<Option<TuningId>>(),
        size_of::<TempoMapId>(),
        size_of::<Option<TempoMapId>>(),
        size_of::<Rational>(),
        size_of::<Pitch>(),
        size_of::<FiniteF64>(),
        size_of::<Vec<NoteEvent>>(),
        size_of::<Vec<SequenceInstance>>(),
    );
    println!("owned_storage_estimate_bytes={owned_estimate}");
    println!("model_build_seconds={:.9}", build_time.as_secs_f64());
    println!("metadata=None defaults=empty repeat_does_not_expand_model_storage=true");
    black_box(&sequence);
}
