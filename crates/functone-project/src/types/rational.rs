use core::fmt;

use crate::types::{IntegerError, parse_i64_decimal, parse_u64_decimal};
pub use functone_math::{Rational, RationalError};

/// Failure to parse the Project Format's decoded `numerator/denominator` text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RationalParseError {
    InvalidSyntax,
    Numerator(IntegerError),
    Denominator(IntegerError),
    ZeroDenominator,
    Construction(RationalError),
}

impl fmt::Display for RationalParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax => f.write_str("invalid rational string syntax"),
            Self::Numerator(error) => write!(f, "invalid rational numerator: {error}"),
            Self::Denominator(error) => write!(f, "invalid rational denominator: {error}"),
            Self::ZeroDenominator => f.write_str("rational denominator must not be zero"),
            Self::Construction(error) => write!(f, "could not construct rational: {error}"),
        }
    }
}

impl std::error::Error for RationalParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Numerator(error) | Self::Denominator(error) => Some(error),
            Self::Construction(error) => Some(error),
            Self::InvalidSyntax | Self::ZeroDenominator => None,
        }
    }
}

/// Parse decoded Project Format rational text using strict bounded components.
///
/// Each component must fit its final `i64` or `u64` type before the existing
/// Rational constructor performs normalization.
pub fn parse_rational(text: &str) -> Result<Rational, RationalParseError> {
    let (numerator, denominator) = text
        .split_once('/')
        .ok_or(RationalParseError::InvalidSyntax)?;
    if denominator.contains('/') {
        return Err(RationalParseError::InvalidSyntax);
    }

    let numerator = parse_i64_decimal(numerator).map_err(RationalParseError::Numerator)?;
    let denominator = parse_u64_decimal(denominator).map_err(RationalParseError::Denominator)?;
    if denominator == 0 {
        return Err(RationalParseError::ZeroDenominator);
    }
    Rational::new(numerator, denominator).map_err(RationalParseError::Construction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn parses_strict_fraction_text_and_normalizes_after_component_range_checks() {
        let cases = [
            ("1/2", 1, 2),
            ("2/4", 1, 2),
            ("6/8", 3, 4),
            ("-6/8", -3, 4),
            ("0/5", 0, 1),
            ("120/1", 120, 1),
            ("240/2", 120, 1),
            ("1/18446744073709551615", 1, u64::MAX),
            ("-9223372036854775808/1", i64::MIN, 1),
            ("-9223372036854775808/2", i64::MIN / 2, 1),
            ("9223372036854775807/1", i64::MAX, 1),
            ("0/18446744073709551615", 0, 1),
        ];
        for (text, numerator, denominator) in cases {
            let value = parse_rational(text).unwrap();
            assert_eq!(value.numerator(), numerator, "{text}");
            assert_eq!(value.denominator(), denominator, "{text}");
        }
        let shared: functone_math::Rational = parse_rational("1/2").unwrap();
        let project: Rational = shared;
        assert_eq!(project, shared);
        let shared_error: functone_math::RationalError = RationalError::ZeroDenominator;
        let project_error: RationalError = shared_error;
        assert_eq!(project_error, RationalError::ZeroDenominator);
    }

    #[test]
    fn fraction_failures_have_stable_structured_classification() {
        for text in ["", "1", "0.5", "1/2/3", "1//2"] {
            assert_eq!(
                parse_rational(text),
                Err(RationalParseError::InvalidSyntax),
                "{text:?}"
            );
        }
        for text in [
            "1e2/1", "/2", "/", "01/2", "-0/1", "+1/2", "１２/2", "−1/2", " 1/2",
        ] {
            assert!(
                matches!(parse_rational(text), Err(RationalParseError::Numerator(_))),
                "{text:?}"
            );
        }
        for text in [
            "1/", "1/02", "1/+2", "1/-2", "1/ 2", "1/２", "1/2\t", "1/2\n",
        ] {
            assert!(
                matches!(
                    parse_rational(text),
                    Err(RationalParseError::Denominator(_))
                ),
                "{text:?}"
            );
        }
        assert_eq!(
            parse_rational("1/0"),
            Err(RationalParseError::ZeroDenominator)
        );
        assert_eq!(
            parse_rational("0/0"),
            Err(RationalParseError::ZeroDenominator)
        );
        assert_eq!(
            parse_rational("1/-0"),
            Err(RationalParseError::Denominator(IntegerError::NegativeZero))
        );
        assert_eq!(
            parse_rational("9223372036854775808/2"),
            Err(RationalParseError::Numerator(IntegerError::OutOfRange))
        );
        assert_eq!(
            parse_rational("-9223372036854775809/3"),
            Err(RationalParseError::Numerator(IntegerError::OutOfRange))
        );
        for text in ["2/18446744073709551616", "0/18446744073709551616"] {
            assert_eq!(
                parse_rational(text),
                Err(RationalParseError::Denominator(IntegerError::OutOfRange)),
                "{text}"
            );
        }
    }

    #[test]
    fn display_round_trips_and_equals_use_normalized_value() {
        for text in [
            "1/2",
            "2/4",
            "-6/8",
            "0/8",
            "120/1",
            "1/18446744073709551615",
        ] {
            let value = parse_rational(text).unwrap();
            let display = value.to_string();
            assert_eq!(parse_rational(&display), Ok(value));
            assert_eq!(parse_rational(&display).unwrap().to_string(), display);
        }
        assert_eq!(parse_rational("6/8").unwrap().to_string(), "3/4");
        assert_eq!(parse_rational("0/8").unwrap().to_string(), "0/1");
        let values = HashSet::from([
            parse_rational("1/2").unwrap(),
            parse_rational("2/4").unwrap(),
            parse_rational("0/1").unwrap(),
            parse_rational("0/5").unwrap(),
        ]);
        assert_eq!(values.len(), 2);
    }

    #[test]
    fn huge_components_are_range_errors_not_parser_limits_or_panics() {
        let digits = "9".repeat(5_000);
        assert_eq!(
            parse_rational(&format!("{digits}/1")),
            Err(RationalParseError::Numerator(IntegerError::OutOfRange))
        );
        assert_eq!(
            parse_rational(&format!("1/{digits}")),
            Err(RationalParseError::Denominator(IntegerError::OutOfRange))
        );
    }

    #[test]
    fn deterministic_rational_round_trips_and_native_wasi_transcript() {
        const SEED: u64 = 0x6d61_7468_7261_7469;
        let mut state = SEED;
        // FNV-1a transcript: integers are little-endian, variable text is
        // length-prefixed, and outcomes use explicit local tags.
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let feed = |digest: &mut u64, bytes: &[u8]| {
            for byte in bytes {
                *digest ^= u64::from(*byte);
                *digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        let fixed = [
            "1/2",
            "6/8",
            "-6/8",
            "0/9",
            "-0/1",
            "1/0",
            "1/-2",
            "01/2",
            "9223372036854775808/2",
            "1/18446744073709551616",
        ];
        for input in fixed {
            feed(&mut digest, &(input.len() as u64).to_le_bytes());
            feed(&mut digest, input.as_bytes());
            match parse_rational(input) {
                Ok(value) => {
                    feed(&mut digest, &[0]);
                    feed(&mut digest, &value.numerator().to_le_bytes());
                    feed(&mut digest, &value.denominator().to_le_bytes());
                    feed(&mut digest, value.to_string().as_bytes());
                }
                Err(error) => {
                    feed(&mut digest, &[1, rational_error_id(error)]);
                }
            }
        }

        let left = parse_rational("-7/12").unwrap();
        let right = parse_rational("5/18").unwrap();
        for result in [
            left.checked_add(right),
            left.checked_sub(right),
            left.checked_mul(right),
            left.checked_div(right),
        ] {
            match result {
                Ok(value) => {
                    feed(&mut digest, &[0]);
                    feed(&mut digest, &value.numerator().to_le_bytes());
                    feed(&mut digest, &value.denominator().to_le_bytes());
                }
                Err(error) => feed(
                    &mut digest,
                    &[
                        1,
                        rational_error_id(RationalParseError::Construction(error)),
                    ],
                ),
            }
        }
        feed(
            &mut digest,
            &[match left.cmp(&right) {
                core::cmp::Ordering::Less => 0,
                core::cmp::Ordering::Equal => 1,
                core::cmp::Ordering::Greater => 2,
            }],
        );

        let mut checked = 0;
        while checked < 10_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let numerator = state as i64;
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let denominator = state.max(1);
            let value = Rational::new(numerator, denominator).unwrap();
            let displayed = value.to_string();
            let parsed = parse_rational(&displayed).unwrap();
            assert_eq!(parsed, value);
            assert_eq!(parsed.cmp(&value), core::cmp::Ordering::Equal);
            assert_eq!(parsed.to_string(), displayed);
            assert_eq!(
                i128::from(numerator) * i128::from(value.denominator()),
                i128::from(value.numerator()) * i128::from(denominator)
            );
            feed(&mut digest, &numerator.to_le_bytes());
            feed(&mut digest, &denominator.to_le_bytes());
            feed(&mut digest, &value.numerator().to_le_bytes());
            feed(&mut digest, &value.denominator().to_le_bytes());
            feed(&mut digest, &(displayed.len() as u64).to_le_bytes());
            feed(&mut digest, displayed.as_bytes());
            checked += 1;
        }
        assert_eq!(checked, 10_000);
        assert_eq!(SEED, 0x6d61_7468_7261_7469);
        assert_eq!(digest, 0x6061_5f0c_cd2b_ff47);
        println!("H2D_NATIVE_WASI_TRANSCRIPT cases={checked} digest={digest:016x}");
    }

    fn rational_error_id(error: RationalParseError) -> u8 {
        match error {
            RationalParseError::InvalidSyntax => 0,
            RationalParseError::Numerator(IntegerError::InvalidSyntax) => 1,
            RationalParseError::Numerator(IntegerError::NegativeUnsigned) => 2,
            RationalParseError::Numerator(IntegerError::NegativeZero) => 3,
            RationalParseError::Numerator(IntegerError::OutOfRange) => 4,
            RationalParseError::Denominator(IntegerError::InvalidSyntax) => 5,
            RationalParseError::Denominator(IntegerError::NegativeUnsigned) => 6,
            RationalParseError::Denominator(IntegerError::NegativeZero) => 7,
            RationalParseError::Denominator(IntegerError::OutOfRange) => 8,
            RationalParseError::ZeroDenominator => 9,
            RationalParseError::Construction(RationalError::ZeroDenominator) => 10,
            RationalParseError::Construction(RationalError::DivisionByZero) => 11,
            RationalParseError::Construction(RationalError::NonPositive) => 12,
            RationalParseError::Construction(RationalError::Overflow) => 13,
        }
    }
}
