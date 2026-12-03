use core::borrow::Borrow;
use core::fmt;
use core::str::FromStr;

use crate::types::{LogicalId, LogicalIdError};

macro_rules! define_typed_ids {
    ($($name:ident),+ $(,)?) => {
        $(
            #[doc = concat!("A validated persistent `", stringify!($name), "` identifier.")]
            #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub struct $name(LogicalId);

            impl $name {
                /// Wraps an already validated logical identifier.
                pub fn new(id: LogicalId) -> Self {
                    Self(id)
                }

                /// Returns the wrapped validated logical identifier.
                pub fn as_logical_id(&self) -> &LogicalId {
                    &self.0
                }

                /// Returns the ID's validated ASCII spelling.
                pub fn as_str(&self) -> &str {
                    self.0.as_str()
                }

                /// Unwraps the validated logical identifier.
                pub fn into_logical_id(self) -> LogicalId {
                    self.0
                }
            }

            impl From<LogicalId> for $name {
                fn from(id: LogicalId) -> Self {
                    Self::new(id)
                }
            }

            impl FromStr for $name {
                type Err = LogicalIdError;

                fn from_str(value: &str) -> Result<Self, Self::Err> {
                    LogicalId::from_str(value).map(Self)
                }
            }

            impl TryFrom<String> for $name {
                type Error = LogicalIdError;

                fn try_from(value: String) -> Result<Self, Self::Error> {
                    LogicalId::try_from(value).map(Self)
                }
            }

            impl AsRef<str> for $name {
                fn as_ref(&self) -> &str {
                    self.as_str()
                }
            }

            impl Borrow<str> for $name {
                fn borrow(&self) -> &str {
                    self.as_str()
                }
            }

            impl fmt::Display for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str(self.as_str())
                }
            }
        )+
    };
}

define_typed_ids!(
    TuningId,
    TempoMapId,
    SequenceId,
    AssetId,
    GraphId,
    TargetId,
    NodeId,
    ParameterId,
    InputPortId,
    OutputPortId,
    NoteEventId,
    SequenceInstanceId,
    TargetOutputId,
    OperationId,
);
