//! Time-coordinate values in the Project model.
//!
//! ```
//! use functone_project::model::{TimePosition, TimeRange};
//! use functone_project::Rational;
//!
//! let range = TimeRange {
//!     start: TimePosition::Seconds(Rational::new(0, 1).unwrap()),
//!     end: TimePosition::Beat {
//!         tempo_map: "missing_map".parse().unwrap(),
//!         value: Rational::new(4, 1).unwrap(),
//!     },
//! };
//! assert_eq!(range.start.kind_name(), "seconds");
//! assert_eq!(range.end.kind_name(), "beat");
//! ```

use super::TempoMapId;
use crate::types::Rational;

/// An absolute Project timeline coordinate.
///
/// Coordinates retain their authored domain. This type does not resolve
/// tempo maps, convert units, or round positions to sample frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimePosition {
    /// An absolute signed sample-frame position.
    Frame(i64),
    /// An absolute rational position in seconds.
    Seconds(Rational),
    /// An absolute rational beat position under a required tempo map.
    Beat {
        tempo_map: TempoMapId,
        value: Rational,
    },
}

impl TimePosition {
    /// Returns the tagged Project Format name for this coordinate domain.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Frame(_) => "frame",
            Self::Seconds(_) => "seconds",
            Self::Beat { .. } => "beat",
        }
    }
}

/// The endpoints of a half-open Project time range, `[start, end)`.
///
/// Endpoint order and coordinate compatibility are semantic checks left to a
/// later validator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeRange {
    /// Inclusive start coordinate.
    pub start: TimePosition,
    /// Exclusive end coordinate.
    pub end: TimePosition,
}
