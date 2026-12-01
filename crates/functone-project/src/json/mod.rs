//! Internal JSON lexical support. This module is deliberately not public.

mod error;
mod lexer;
mod limits;
pub(crate) mod number;
mod parser;
mod string;
mod token;
mod value;

#[cfg(test)]
mod tests;

use error::{JsonError, JsonErrorKind, LimitKind};
#[cfg(test)]
use lexer::Lexer;
#[cfg(test)]
use limits::JsonLimits;
#[cfg(test)]
use string::decode_json_string;
#[cfg(test)]
use token::TokenKind;
