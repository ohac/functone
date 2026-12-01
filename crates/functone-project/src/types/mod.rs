//! Validated primitive types used by the Project Data Model.

mod integer;
mod logical_id;
mod number_token;

pub use integer::{IntegerError, parse_i64_decimal, parse_u64_decimal};
pub use logical_id::{LogicalId, LogicalIdError};
pub use number_token::{JsonNumberRef, JsonNumberToken, NumberTokenError};
