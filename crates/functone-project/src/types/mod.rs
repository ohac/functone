//! Validated primitive types used by the Project Data Model.

mod finite_f64;
mod integer;
mod logical_id;
mod number_token;
mod rational;
mod raw_literal;

pub use finite_f64::{FiniteF64, FloatError};
pub use integer::{IntegerError, parse_i64_decimal, parse_u64_decimal};
pub use logical_id::{LogicalId, LogicalIdError};
pub use number_token::{JsonNumberRef, JsonNumberToken, NumberTokenError};
pub use rational::{Rational, RationalError, RationalParseError, parse_rational};
pub use raw_literal::{
    RawArrayIter, RawLiteral, RawLiteralBuildError, RawLiteralKind, RawLiteralLimitKind,
    RawLiteralLimits, RawLiteralRef, RawObjectIter,
};
