//! Internal JSON lexical support. This module is deliberately not public.

pub(crate) mod error;
mod lexer;
pub(crate) mod limits;
pub(crate) mod number;
pub(crate) mod parser;
pub(crate) mod project_reader;
pub(crate) mod semantic_edit;
mod string;
mod token;
pub(crate) mod value;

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
