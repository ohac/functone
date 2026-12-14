//! Opt-in CLI phase timing used only by the AI5b profiling build.

#[cfg(feature = "render-profiling")]
mod enabled {
    use std::{
        collections::BTreeMap,
        fs::OpenOptions,
        io::Write,
        path::Path,
        sync::{Mutex, OnceLock},
        time::Instant,
    };

    #[derive(Default, Clone, Copy)]
    struct Entry {
        calls: u64,
        units: u64,
        inclusive_ns: u128,
    }

    static ACTIVE: OnceLock<bool> = OnceLock::new();
    static ENTRIES: OnceLock<Mutex<BTreeMap<&'static str, Entry>>> = OnceLock::new();

    fn active() -> bool {
        *ACTIVE.get_or_init(|| std::env::var_os("FUNCTONE_PROFILE_PATH").is_some())
    }

    pub(crate) fn initialize() {
        functone_dsp::set_profiling_enabled(active());
    }

    pub(crate) struct Scope {
        name: &'static str,
        units: u64,
        started: Option<Instant>,
    }

    impl Drop for Scope {
        fn drop(&mut self) {
            let Some(started) = self.started else { return };
            let elapsed = started.elapsed().as_nanos();
            let entries = ENTRIES.get_or_init(|| Mutex::new(BTreeMap::new()));
            if let Ok(mut entries) = entries.lock() {
                let entry = entries.entry(self.name).or_default();
                entry.calls = entry.calls.saturating_add(1);
                entry.units = entry.units.saturating_add(self.units);
                entry.inclusive_ns = entry.inclusive_ns.saturating_add(elapsed);
            }
        }
    }

    pub(crate) fn scope(name: &'static str) -> Scope {
        scope_units(name, 0)
    }

    pub(crate) fn scope_units(name: &'static str, units: u64) -> Scope {
        Scope {
            name,
            units,
            started: active().then(Instant::now),
        }
    }

    pub(crate) fn count(name: &'static str, units: u64) {
        if !active() {
            return;
        }
        let entries = ENTRIES.get_or_init(|| Mutex::new(BTreeMap::new()));
        if let Ok(mut entries) = entries.lock() {
            let entry = entries.entry(name).or_default();
            entry.calls = entry.calls.saturating_add(1);
            entry.units = entry.units.saturating_add(units);
        }
    }

    fn json_string(value: &str) -> String {
        let mut output = String::from("\"");
        for ch in value.chars() {
            match ch {
                '"' => output.push_str("\\\""),
                '\\' => output.push_str("\\\\"),
                '\n' => output.push_str("\\n"),
                '\r' => output.push_str("\\r"),
                '\t' => output.push_str("\\t"),
                ch if ch < ' ' => output.push_str(&format!("\\u{:04x}", ch as u32)),
                ch => output.push(ch),
            }
        }
        output.push('"');
        output
    }

    pub(crate) fn write_profile(dsp_phases: String) -> Result<(), String> {
        let Some(path) = std::env::var_os("FUNCTONE_PROFILE_PATH") else {
            return Ok(());
        };
        let path = Path::new(&path);
        let entries = ENTRIES
            .get_or_init(|| Mutex::new(BTreeMap::new()))
            .lock()
            .map_err(|_| "profile aggregation lock is poisoned")?;
        let phases = entries
            .iter()
            .map(|(name, entry)| {
                format!(
                    "{{\"name\":{},\"calls\":{},\"units\":{},\"inclusive_ns\":{}}}",
                    json_string(name),
                    entry.calls,
                    entry.units,
                    entry.inclusive_ns
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            "{{\"profile_schema_version\":1,\"timing_kind\":\"inclusive_phase\",\"phases\":[{}],\"runtime\":{}}}\n",
            phases, dsp_phases
        );
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| {
                format!(
                    "cannot create {} without overwriting: {error}",
                    path.display()
                )
            })?;
        file.write_all(json.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    }
}

#[cfg(feature = "render-profiling")]
pub(crate) use enabled::count;
#[cfg(feature = "render-profiling")]
pub(crate) use enabled::{initialize, scope, scope_units, write_profile};

#[cfg(not(feature = "render-profiling"))]
pub(crate) struct Scope;

#[cfg(not(feature = "render-profiling"))]
impl Drop for Scope {
    #[inline(always)]
    fn drop(&mut self) {}
}

#[cfg(not(feature = "render-profiling"))]
#[inline(always)]
pub(crate) fn scope(_: &'static str) -> Scope {
    Scope
}

#[cfg(not(feature = "render-profiling"))]
#[inline(always)]
pub(crate) fn scope_units(_: &'static str, _: u64) -> Scope {
    Scope
}

#[cfg(not(feature = "render-profiling"))]
#[inline(always)]
pub(crate) fn count(_: &'static str, _: u64) {}

#[cfg(not(feature = "render-profiling"))]
#[inline(always)]
pub(crate) fn initialize() {}
