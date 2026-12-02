use core::fmt;
use core::hash::Hash;

use crate::json::number::is_valid_number_lexeme;

use super::integer::{IntegerError, parse_i32_decimal, parse_u32_decimal};

/// A borrowed, validated JSON number token. Equality is lexical.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct JsonNumberRef<'a>(&'a str);

/// An owned, validated JSON number token. Equality is lexical.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct JsonNumberToken(String);

/// A string that is not exactly one valid JSON number token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum NumberTokenError {
    InvalidSyntax,
}

impl fmt::Display for NumberTokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax => f.write_str("invalid JSON number token"),
        }
    }
}

impl std::error::Error for NumberTokenError {}

impl<'a> JsonNumberRef<'a> {
    pub fn new(text: &'a str) -> Result<Self, NumberTokenError> {
        if !is_valid_number_lexeme(text) {
            return Err(NumberTokenError::InvalidSyntax);
        }
        Ok(Self(text))
    }

    /// Construct from a token already accepted by the shared JSON Lexer.
    /// Kept crate-private so external callers cannot bypass validation.
    pub(crate) const fn from_validated(text: &'a str) -> Self {
        Self(text)
    }

    pub const fn as_str(self) -> &'a str {
        self.0
    }

    pub fn to_owned(self) -> JsonNumberToken {
        JsonNumberToken(self.0.to_owned())
    }

    pub fn to_i32(self) -> Result<i32, IntegerError> {
        parse_i32_decimal(self.0)
    }

    pub fn to_u32(self) -> Result<u32, IntegerError> {
        parse_u32_decimal(self.0)
    }
}

impl JsonNumberToken {
    pub fn new(text: String) -> Result<Self, NumberTokenError> {
        JsonNumberRef::new(&text)?;
        Ok(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_number_ref(&self) -> JsonNumberRef<'_> {
        JsonNumberRef(&self.0)
    }

    pub fn into_string(self) -> String {
        self.0
    }

    /// Copy a lexeme already validated by the JSON parser without rescanning it.
    /// Used by the H.2e RawLiteral owning conversion and later Project Reader.
    #[allow(dead_code)]
    pub(crate) fn try_from_validated(
        number: JsonNumberRef<'_>,
    ) -> Result<Self, std::collections::TryReserveError> {
        let text = number.as_str();
        let mut owned = String::new();
        owned.try_reserve_exact(text.len())?;
        owned.push_str(text);
        Ok(Self(owned))
    }

    pub fn to_i32(&self) -> Result<i32, IntegerError> {
        self.as_number_ref().to_i32()
    }

    pub fn to_u32(&self) -> Result<u32, IntegerError> {
        self.as_number_ref().to_u32()
    }
}

impl AsRef<str> for JsonNumberRef<'_> {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl AsRef<str> for JsonNumberToken {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for JsonNumberRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Display for JsonNumberToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialEq<JsonNumberToken> for JsonNumberRef<'_> {
    fn eq(&self, other: &JsonNumberToken) -> bool {
        self.0 == other.0
    }
}

impl PartialEq<JsonNumberRef<'_>> for JsonNumberToken {
    fn eq(&self, other: &JsonNumberRef<'_>) -> bool {
        self.0 == other.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash(value: &impl Hash) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn number_token_preserves_lexemes_and_uses_lexical_equality() {
        let valid = [
            "0",
            "-0",
            "0.0",
            "-0.0",
            "1",
            "1.0",
            "1.00",
            "1e0",
            "1E0",
            "1E+00",
            "1.2300e+004",
            "9007199254740993",
            "18446744073709551616",
            "1e400",
            "1e-400",
        ];
        for text in valid {
            let borrowed = JsonNumberRef::new(text).unwrap();
            assert_eq!(borrowed.as_str(), text);
            let owned = borrowed.to_owned();
            assert_eq!(owned.as_str(), text);
            assert_eq!(owned.as_number_ref(), borrowed);
            assert_eq!(owned.into_string(), text);
        }

        for (left, right) in [
            ("1", "1.0"),
            ("1.0", "1.00"),
            ("1e0", "1E+00"),
            ("0", "-0"),
            ("0.0", "-0.0"),
        ] {
            assert_ne!(
                JsonNumberToken::new(left.to_owned()).unwrap(),
                JsonNumberToken::new(right.to_owned()).unwrap()
            );
        }
        let equal_a = JsonNumberToken::new("1E+00".to_owned()).unwrap();
        let equal_b = JsonNumberToken::new("1E+00".to_owned()).unwrap();
        assert_eq!(equal_a, equal_b);
        assert_eq!(hash(&equal_a), hash(&equal_b));
        let borrowed_a = JsonNumberRef::new("1E+00").unwrap();
        let borrowed_b = JsonNumberRef::new("1E+00").unwrap();
        assert_eq!(borrowed_a, borrowed_b);
        assert_eq!(hash(&borrowed_a), hash(&borrowed_b));
        assert_eq!(equal_a.to_i32(), Err(IntegerError::InvalidSyntax));
        assert_eq!(
            JsonNumberToken::new("2147483648".to_owned())
                .unwrap()
                .to_i32(),
            Err(IntegerError::OutOfRange)
        );
    }

    #[test]
    fn standalone_number_validation_is_unbounded_but_exact() {
        let long = format!("{}e{}", "9".repeat(5_000), "0".repeat(1_000));
        assert_eq!(JsonNumberToken::new(long.clone()).unwrap().as_str(), long);
        for invalid in [
            "", " 1", "1 ", "01", "-01", "+1", ".5", "1.", "1e", "1e+", "NaN", "Infinity", "0x10",
            "1_000",
        ] {
            let error = JsonNumberRef::new(invalid).unwrap_err();
            assert_eq!(error, NumberTokenError::InvalidSyntax, "{invalid:?}");
        }
    }
}
