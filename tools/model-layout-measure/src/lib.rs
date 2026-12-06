#![forbid(unsafe_code)]
#![forbid(unsafe_op_in_unsafe_fn)]

//! Shared safe foundations for the Graph Model layout measurement tools.
//!
//! This package-local API is not part of the Project Model. The smoke check
//! verifies that a standalone measurement target can construct and inspect
//! the public empty [`functone_project::model::GraphDefinition`] API. It does
//! not measure layout, time, or allocations.

pub mod allocation_accounting;

pub use allocation_accounting::{
    AccountingError, AllocationAccounting, AllocationInterval, AllocationIntervalToken,
    AllocationSnapshot,
};

/// Selects which standalone measurement executable is being smoke-checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementMode {
    /// Ordinary allocator timing executable.
    Time,
    /// Future allocation-counting executable.
    Memory,
}

impl MeasurementMode {
    /// Returns the stable command output tag for this mode.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Time => "time",
            Self::Memory => "memory",
        }
    }
}

/// Checks that the public Project Graph constructor and empty fields are
/// available to this measurement-only package.
///
/// This is an architecture smoke check, not a Graph validator or measurement.
pub fn architecture_smoke_check() -> bool {
    let graph = functone_project::model::GraphDefinition::new();

    graph.name.is_none()
        && graph.description.is_none()
        && graph.parameters.is_empty()
        && graph.inputs.is_empty()
        && graph.nodes.is_empty()
        && graph.outputs.is_empty()
}

#[cfg(test)]
mod tests {
    use super::{MeasurementMode, architecture_smoke_check};

    #[test]
    fn measurement_modes_have_exact_distinct_tags() {
        assert_eq!(MeasurementMode::Time.as_str(), "time");
        assert_eq!(MeasurementMode::Memory.as_str(), "memory");
        assert_ne!(MeasurementMode::Time, MeasurementMode::Memory);
    }

    #[test]
    fn public_graph_definition_passes_architecture_smoke_check() {
        assert!(architecture_smoke_check());
    }
}
