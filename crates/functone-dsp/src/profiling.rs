//! Bounded, opt-in Runtime profiling records. Enabled only by `render-profiling`.

use std::{
    collections::BTreeMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

#[derive(Default, Clone, Copy)]
struct Entry {
    calls: u64,
    units: u64,
    inclusive_ns: u128,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static ENTRIES: OnceLock<Mutex<BTreeMap<&'static str, Entry>>> = OnceLock::new();

pub(crate) fn set_enabled(enabled: bool) {
    ACTIVE.store(enabled, Ordering::Relaxed);
}

pub(crate) struct Scope {
    name: &'static str,
    units: u64,
    start: Option<Instant>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        let Some(start) = self.start else { return };
        let entries = ENTRIES.get_or_init(|| Mutex::new(BTreeMap::new()));
        if let Ok(mut entries) = entries.lock() {
            let entry = entries.entry(self.name).or_default();
            entry.calls = entry.calls.saturating_add(1);
            entry.units = entry.units.saturating_add(self.units);
            entry.inclusive_ns = entry
                .inclusive_ns
                .saturating_add(start.elapsed().as_nanos());
        }
    }
}

#[inline]
pub(crate) fn scope(name: &'static str, units: u64) -> Scope {
    Scope {
        name,
        units,
        start: ACTIVE.load(Ordering::Relaxed).then(Instant::now),
    }
}

pub(crate) fn snapshot_json() -> String {
    let entries = ENTRIES.get_or_init(|| Mutex::new(BTreeMap::new()));
    let Ok(entries) = entries.lock() else {
        return "null".into();
    };
    let records = entries
        .iter()
        .map(|(name, entry)| {
            format!(
                "{{\"name\":\"{name}\",\"calls\":{},\"units\":{},\"inclusive_ns\":{}}}",
                entry.calls, entry.units, entry.inclusive_ns
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"cache_and_operation_phases\":[{records}]}}")
}
