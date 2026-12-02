#![forbid(unsafe_code)]

//! Shared exact numeric types used across portable Functone crates.

mod rational;

pub use rational::{Rational, RationalError};
