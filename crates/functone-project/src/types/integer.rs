use core::fmt;

/// Strict decimal integer conversion failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum IntegerError {
    InvalidSyntax,
    NegativeUnsigned,
    NegativeZero,
    OutOfRange,
}

impl fmt::Display for IntegerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidSyntax => "invalid decimal integer syntax",
            Self::NegativeUnsigned => "negative value cannot be converted to an unsigned integer",
            Self::NegativeZero => "negative zero is not a valid integer spelling",
            Self::OutOfRange => "integer is outside the target type range",
        })
    }
}

impl std::error::Error for IntegerError {}

/// Parse a decoded ASCII decimal string as i64.
pub fn parse_i64_decimal(text: &str) -> Result<i64, IntegerError> {
    validate_signed_decimal(text)?;
    text.parse().map_err(|_| IntegerError::OutOfRange)
}

/// Parse a decoded ASCII decimal string as u64.
pub fn parse_u64_decimal(text: &str) -> Result<u64, IntegerError> {
    if text.starts_with('-') {
        if text == "-0" {
            return Err(IntegerError::NegativeZero);
        }
        if is_signed_decimal(text) {
            return Err(IntegerError::NegativeUnsigned);
        }
        return Err(IntegerError::InvalidSyntax);
    }
    validate_unsigned_decimal(text)?;
    text.parse().map_err(|_| IntegerError::OutOfRange)
}

pub(super) fn parse_i32_decimal(text: &str) -> Result<i32, IntegerError> {
    validate_signed_decimal(text)?;
    text.parse().map_err(|_| IntegerError::OutOfRange)
}

pub(super) fn parse_u32_decimal(text: &str) -> Result<u32, IntegerError> {
    parse_u64_decimal(text)
        .and_then(|value| u32::try_from(value).map_err(|_| IntegerError::OutOfRange))
}

fn validate_signed_decimal(text: &str) -> Result<(), IntegerError> {
    if text == "-0" {
        return Err(IntegerError::NegativeZero);
    }
    if is_signed_decimal(text) {
        Ok(())
    } else {
        Err(IntegerError::InvalidSyntax)
    }
}

fn validate_unsigned_decimal(text: &str) -> Result<(), IntegerError> {
    if is_unsigned_decimal(text) {
        Ok(())
    } else {
        Err(IntegerError::InvalidSyntax)
    }
}

fn is_unsigned_decimal(text: &str) -> bool {
    let bytes = text.as_bytes();
    match bytes {
        [b'0'] => true,
        [b'1'..=b'9', rest @ ..] => rest.iter().all(u8::is_ascii_digit),
        _ => false,
    }
}

fn is_signed_decimal(text: &str) -> bool {
    if let Some(negative) = text.strip_prefix('-') {
        !negative.is_empty()
            && negative.as_bytes()[0].is_ascii_digit()
            && negative.as_bytes()[0] != b'0'
            && negative.as_bytes()[1..].iter().all(u8::is_ascii_digit)
    } else {
        is_unsigned_decimal(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::JsonNumberRef;

    #[test]
    fn i32_and_u32_accept_only_json_integer_tokens_in_range() {
        let i32_cases = [
            ("0", Some(0)),
            ("1", Some(1)),
            ("-1", Some(-1)),
            ("-2147483648", Some(i32::MIN)),
            ("2147483647", Some(i32::MAX)),
            ("2147483648", None),
            ("-2147483649", None),
            ("-0", None),
            ("1.0", None),
            ("1e0", None),
            ("999999999999999999999999999999", None),
        ];
        for (text, expected) in i32_cases {
            let result = JsonNumberRef::new(text).unwrap().to_i32();
            match expected {
                Some(value) => assert_eq!(result, Ok(value), "{text}"),
                None => assert!(result.is_err(), "{text}"),
            }
        }

        let u32_cases = [
            ("0", Some(0)),
            ("1", Some(1)),
            ("4294967295", Some(u32::MAX)),
            ("4294967296", None),
            ("-1", None),
            ("-0", None),
            ("1.0", None),
            ("1e0", None),
        ];
        for (text, expected) in u32_cases {
            let result = JsonNumberRef::new(text).unwrap().to_u32();
            match expected {
                Some(value) => assert_eq!(result, Ok(value), "{text}"),
                None => assert!(result.is_err(), "{text}"),
            }
        }
        assert_eq!(
            JsonNumberRef::new("-0").unwrap().to_i32(),
            Err(IntegerError::NegativeZero)
        );
        assert_eq!(
            JsonNumberRef::new("-0").unwrap().to_u32(),
            Err(IntegerError::NegativeZero)
        );
        assert_eq!(
            JsonNumberRef::new("-1").unwrap().to_u32(),
            Err(IntegerError::NegativeUnsigned)
        );
        assert_eq!(
            JsonNumberRef::new("1.0").unwrap().to_i32(),
            Err(IntegerError::InvalidSyntax)
        );
        assert_eq!(
            JsonNumberRef::new("2147483648").unwrap().to_i32(),
            Err(IntegerError::OutOfRange)
        );
    }

    #[test]
    fn i64_and_u64_parse_decoded_decimal_strings_with_exact_bounds() {
        let min = i64::MIN.to_string();
        let max = i64::MAX.to_string();
        let signed = [
            ("0", Some(0)),
            ("1", Some(1)),
            ("-1", Some(-1)),
            (min.as_str(), Some(i64::MIN)),
            (max.as_str(), Some(i64::MAX)),
        ];
        for (text, expected) in signed {
            assert_eq!(
                parse_i64_decimal(text),
                expected.ok_or(IntegerError::OutOfRange)
            );
        }
        for invalid in [
            "",
            "-0",
            "+1",
            "01",
            "-01",
            " 1",
            "1 ",
            "1.0",
            "1e0",
            "\n1",
            "１２３",
            "−1",
            "1\t",
            "\0",
        ] {
            assert!(parse_i64_decimal(invalid).is_err(), "{invalid:?}");
            assert!(parse_u64_decimal(invalid).is_err(), "{invalid:?}");
        }
        assert_eq!(parse_i64_decimal("-0"), Err(IntegerError::NegativeZero));
        assert_eq!(
            parse_i64_decimal("9223372036854775808"),
            Err(IntegerError::OutOfRange)
        );
        assert_eq!(
            parse_i64_decimal("-9223372036854775809"),
            Err(IntegerError::OutOfRange)
        );
        assert_eq!(parse_i64_decimal("-01"), Err(IntegerError::InvalidSyntax));

        assert_eq!(parse_u64_decimal("0"), Ok(0));
        assert_eq!(parse_u64_decimal("1"), Ok(1));
        assert_eq!(parse_u64_decimal("18446744073709551615"), Ok(u64::MAX));
        assert_eq!(
            parse_u64_decimal("18446744073709551616"),
            Err(IntegerError::OutOfRange)
        );
        assert_eq!(parse_u64_decimal("-1"), Err(IntegerError::NegativeUnsigned));
        assert_eq!(parse_u64_decimal("-0"), Err(IntegerError::NegativeZero));
    }

    #[test]
    fn integer_round_trips_cover_boundaries_and_deterministic_samples() {
        for value in [i32::MIN, -1, 0, 1, i32::MAX] {
            assert_eq!(
                JsonNumberRef::new(&value.to_string()).unwrap().to_i32(),
                Ok(value)
            );
        }
        for value in [u32::MIN, 1, 42, u32::MAX] {
            assert_eq!(
                JsonNumberRef::new(&value.to_string()).unwrap().to_u32(),
                Ok(value)
            );
        }
        for value in [i64::MIN, -1, 0, 1, i64::MAX] {
            assert_eq!(parse_i64_decimal(&value.to_string()), Ok(value));
        }
        for value in [u64::MIN, 1, 42, u64::MAX] {
            assert_eq!(parse_u64_decimal(&value.to_string()), Ok(value));
        }

        let mut state = 0x5eed_u64;
        for _ in 0..256 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let signed = state as i64;
            assert_eq!(parse_i64_decimal(&signed.to_string()), Ok(signed));
            assert_eq!(parse_u64_decimal(&state.to_string()), Ok(state));
            let small_signed = state as i32;
            assert_eq!(
                JsonNumberRef::new(&small_signed.to_string())
                    .unwrap()
                    .to_i32(),
                Ok(small_signed)
            );
            let small_unsigned = state as u32;
            assert_eq!(
                JsonNumberRef::new(&small_unsigned.to_string())
                    .unwrap()
                    .to_u32(),
                Ok(small_unsigned)
            );
        }
    }
}
