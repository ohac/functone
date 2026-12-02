use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};

use super::number_token::{JsonNumberRef, JsonNumberToken};

/// A finite IEEE 754 binary64 value, preserving its exact bit pattern.
#[derive(Clone, Copy, Debug)]
pub struct FiniteF64(f64);

/// Failure while converting or constructing a finite binary64 value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum FloatError {
    /// The standard library could not convert an otherwise validated number token.
    ConversionFailed,
    /// Correct rounding of the input number produced positive or negative infinity.
    Overflow,
    /// A direct constructor received NaN or infinity, or parsing unexpectedly returned NaN.
    NonFinite,
}

impl fmt::Display for FloatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ConversionFailed => "JSON number could not be converted to binary64",
            Self::Overflow => "JSON number rounds to infinity in binary64",
            Self::NonFinite => "value is not a finite binary64 number",
        })
    }
}

impl std::error::Error for FloatError {}

impl FiniteF64 {
    pub const ZERO: Self = Self(0.0);
    pub const NEG_ZERO: Self = Self(-0.0);
    pub const ONE: Self = Self(1.0);

    pub fn new(value: f64) -> Result<Self, FloatError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(FloatError::NonFinite)
        }
    }

    pub fn from_bits(bits: u64) -> Result<Self, FloatError> {
        Self::new(f64::from_bits(bits))
    }

    pub const fn get(self) -> f64 {
        self.0
    }

    pub const fn to_bits(self) -> u64 {
        self.0.to_bits()
    }

    /// Compare by mathematical numeric value; positive and negative zero compare equal.
    pub fn numeric_cmp(self, other: Self) -> Ordering {
        if self.0 < other.0 {
            Ordering::Less
        } else if self.0 > other.0 {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl JsonNumberRef<'_> {
    /// Convert this validated JSON number using Rust's correctly rounded binary64 parser.
    pub fn to_finite_f64(self) -> Result<FiniteF64, FloatError> {
        let value = self
            .as_str()
            .parse::<f64>()
            .map_err(|_| FloatError::ConversionFailed)?;
        if value.is_infinite() {
            return Err(FloatError::Overflow);
        }
        if value.is_nan() {
            return Err(FloatError::NonFinite);
        }
        FiniteF64::new(value)
    }
}

impl JsonNumberToken {
    pub fn to_finite_f64(&self) -> Result<FiniteF64, FloatError> {
        self.as_number_ref().to_finite_f64()
    }
}

impl PartialEq for FiniteF64 {
    fn eq(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Eq for FiniteF64 {}

impl Hash for FiniteF64 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.to_bits().hash(state);
    }
}

impl PartialOrd for FiniteF64 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FiniteF64 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl TryFrom<f64> for FiniteF64 {
    type Error = FloatError;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<FiniteF64> for f64 {
    fn from(value: FiniteF64) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{JsonNumberRef, JsonNumberToken};
    use std::collections::{BTreeSet, HashSet};

    fn number(text: &str) -> Result<FiniteF64, FloatError> {
        JsonNumberRef::new(text)
            .expect("fixture must be a JSON number")
            .to_finite_f64()
    }

    #[test]
    fn fixed_decimal_vectors_have_the_expected_binary64_bits() {
        let cases = [
            ("0", 0x0000_0000_0000_0000),
            ("0.0", 0x0000_0000_0000_0000),
            ("0e100", 0x0000_0000_0000_0000),
            ("-0", 0x8000_0000_0000_0000),
            ("-0.0", 0x8000_0000_0000_0000),
            ("-0e100", 0x8000_0000_0000_0000),
            ("1", 0x3ff0_0000_0000_0000),
            ("-1", 0xbff0_0000_0000_0000),
            ("0.1", 0x3fb9_9999_9999_999a),
            ("0.5", 0x3fe0_0000_0000_0000),
            ("9007199254740992", 0x4340_0000_0000_0000),
            ("9007199254740993", 0x4340_0000_0000_0000),
            ("9007199254740994", 0x4340_0000_0000_0001),
            ("9007199254740995", 0x4340_0000_0000_0002),
            ("5e-324", 0x0000_0000_0000_0001),
            ("-5e-324", 0x8000_0000_0000_0001),
            ("1e-400", 0x0000_0000_0000_0000),
            ("-1e-400", 0x8000_0000_0000_0000),
            ("2.2250738585072014e-308", 0x0010_0000_0000_0000),
            ("1.7976931348623157e308", 0x7fef_ffff_ffff_ffff),
            ("1.7976931348623158e308", 0x7fef_ffff_ffff_ffff),
            ("-1.7976931348623157e308", 0xffef_ffff_ffff_ffff),
            ("9007199254740993.0", 0x4340_0000_0000_0000),
        ];
        for (text, expected_bits) in cases {
            let value = number(text).unwrap();
            assert_eq!(value.to_bits(), expected_bits, "{text}");
            assert_eq!(FiniteF64::from_bits(expected_bits).unwrap(), value);
        }

        let owned = JsonNumberToken::new("0.1".to_owned()).unwrap();
        assert_eq!(
            owned.to_finite_f64().unwrap().to_bits(),
            0x3fb9_9999_9999_999a
        );
    }

    #[test]
    fn overflow_is_rejected_and_underflow_keeps_the_sign_bit() {
        for text in ["1e309", "-1e309", "1e400", "-1e400"] {
            assert_eq!(number(text), Err(FloatError::Overflow), "{text}");
        }
        assert_eq!(number("-1e-400").unwrap().to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(FiniteF64::new(f64::INFINITY), Err(FloatError::NonFinite));
        assert_eq!(
            FiniteF64::new(f64::NEG_INFINITY),
            Err(FloatError::NonFinite)
        );
        assert_eq!(FiniteF64::new(f64::NAN), Err(FloatError::NonFinite));
        for bits in [
            f64::INFINITY.to_bits(),
            f64::NEG_INFINITY.to_bits(),
            0x7ff0_0000_0000_0001,
            0x7ff8_0000_0000_0001,
            0xfff0_0000_0000_0001,
            0xfff8_0000_0000_0001,
        ] {
            assert_eq!(FiniteF64::from_bits(bits), Err(FloatError::NonFinite));
        }
    }

    #[test]
    fn finite_constructors_preserve_every_bit_and_subnormal_value() {
        let bits = [
            0x0000_0000_0000_0000,
            0x8000_0000_0000_0000,
            0x0000_0000_0000_0001,
            0x8000_0000_0000_0001,
            0x000f_ffff_ffff_ffff,
            0x800f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x8010_0000_0000_0000,
            0x7fef_ffff_ffff_ffff,
            0xffef_ffff_ffff_ffff,
        ];
        for original in bits {
            let from_bits = FiniteF64::from_bits(original).unwrap();
            assert_eq!(from_bits.to_bits(), original);
            assert_eq!(
                FiniteF64::new(f64::from_bits(original)).unwrap().to_bits(),
                original
            );
        }
        assert_eq!(FiniteF64::NEG_ZERO.to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(FiniteF64::ZERO.to_bits(), 0);
        assert_eq!(FiniteF64::ONE.to_bits(), 0x3ff0_0000_0000_0000);
        assert_eq!(
            f64::from(FiniteF64::NEG_ZERO).to_bits(),
            0x8000_0000_0000_0000
        );
        assert_eq!(
            FiniteF64::try_from(-0.0).unwrap().to_bits(),
            0x8000_0000_0000_0000
        );
    }

    #[test]
    fn equality_hash_order_and_numeric_comparison_have_distinct_contracts() {
        let positive_zero = FiniteF64::ZERO;
        let negative_zero = FiniteF64::NEG_ZERO;
        assert_ne!(positive_zero, negative_zero);
        assert_eq!(negative_zero.cmp(&positive_zero), Ordering::Less);
        assert_eq!(negative_zero.numeric_cmp(positive_zero), Ordering::Equal);
        assert!(negative_zero.get() == positive_zero.get());

        let one_a = number("1").unwrap();
        let one_b = number("1.0").unwrap();
        let one_c = number("1e0").unwrap();
        assert_eq!(one_a, one_b);
        assert_eq!(one_b, one_c);
        assert_eq!(one_a.numeric_cmp(one_c), Ordering::Equal);
        let rounded_a = number("9007199254740992").unwrap();
        let rounded_b = number("9007199254740993").unwrap();
        assert_eq!(rounded_a, rounded_b);

        let ordered = BTreeSet::from([positive_zero, negative_zero, one_a]);
        assert_eq!(ordered.len(), 3);
        let hashed = HashSet::from([positive_zero, negative_zero, one_a, one_b]);
        assert_eq!(hashed.len(), 3);

        let mut values = [
            FiniteF64::from_bits(0xffef_ffff_ffff_ffff).unwrap(),
            FiniteF64::from_bits(0x8000_0000_0000_0001).unwrap(),
            positive_zero,
            negative_zero,
            FiniteF64::from_bits(1).unwrap(),
            FiniteF64::from_bits(0x0010_0000_0000_0000).unwrap(),
            FiniteF64::from_bits(0x7fef_ffff_ffff_ffff).unwrap(),
        ];
        values.sort();
        assert_eq!(values[0].to_bits(), 0xffef_ffff_ffff_ffff);
        assert_eq!(values[1].to_bits(), 0x8000_0000_0000_0001);
        assert_eq!(values[2].to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(values[3].to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(values[4].to_bits(), 0x0000_0000_0000_0001);
        assert_eq!(values[5].to_bits(), 0x0010_0000_0000_0000);
        assert_eq!(values[6].to_bits(), 0x7fef_ffff_ffff_ffff);
        for left in values {
            for right in values {
                assert_eq!(left.cmp(&right) == Ordering::Equal, left == right);
                assert_eq!(left.partial_cmp(&right), Some(left.cmp(&right)));
            }
        }
    }

    #[test]
    fn round_to_nearest_ties_to_even_at_one_and_its_neighbors() {
        let cases = [
            (
                "1.00000000000000011102230246251565404236316680908203124",
                0x3ff0_0000_0000_0000,
            ),
            (
                "1.00000000000000011102230246251565404236316680908203125",
                0x3ff0_0000_0000_0000,
            ),
            (
                "1.00000000000000011102230246251565404236316680908203126",
                0x3ff0_0000_0000_0001,
            ),
            (
                "1.00000000000000033306690738754696212708950042724609374",
                0x3ff0_0000_0000_0001,
            ),
            (
                "1.00000000000000033306690738754696212708950042724609375",
                0x3ff0_0000_0000_0002,
            ),
            (
                "1.00000000000000033306690738754696212708950042724609376",
                0x3ff0_0000_0000_0002,
            ),
            (
                "-1.00000000000000011102230246251565404236316680908203125",
                0xbff0_0000_0000_0000,
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(number(text).unwrap().to_bits(), expected, "{text}");
        }
    }

    #[test]
    fn underflow_and_subnormal_boundary_ties_use_even_significands() {
        let zero_halfway = decimal_binary_fraction_midpoint(1, 0);
        assert_eq!(number(&zero_halfway).unwrap().to_bits(), 0);
        assert_eq!(
            number(&decimal_binary_fraction_midpoint(1, -1))
                .unwrap()
                .to_bits(),
            0
        );
        assert_eq!(
            number(&decimal_binary_fraction_midpoint(1, 1))
                .unwrap()
                .to_bits(),
            1
        );
        assert_eq!(
            number(&format!("-{zero_halfway}")).unwrap().to_bits(),
            0x8000_0000_0000_0000
        );
        assert_eq!(
            number(&format!("-{}", decimal_binary_fraction_midpoint(1, 1)))
                .unwrap()
                .to_bits(),
            0x8000_0000_0000_0001
        );

        let normal_halfway = decimal_binary_fraction_midpoint((1_u64 << 53) - 1, 0);
        assert_eq!(
            number(&decimal_binary_fraction_midpoint((1_u64 << 53) - 1, -1))
                .unwrap()
                .to_bits(),
            0x000f_ffff_ffff_ffff
        );
        assert_eq!(
            number(&normal_halfway).unwrap().to_bits(),
            0x0010_0000_0000_0000
        );
        assert_eq!(
            number(&decimal_binary_fraction_midpoint((1_u64 << 53) - 1, 1))
                .unwrap()
                .to_bits(),
            0x0010_0000_0000_0000
        );
    }

    #[test]
    fn maximum_finite_overflow_rounding_boundary_is_not_saturated() {
        // Exact integer threshold: 2^1024 - 2^970. At the tie, ties-to-even
        // selects the overflowing 2^1024 result rather than max finite.
        let below = "179769313486231580793728971405303415079934132710037826936173778980444968292764750946649017977587207096330286416692887910946555547851940402630657488671505820681908902000708383676273854845817711531764475730270069855571366959622842914819860834936475292719074168444365510704342711559699508093042880177904174497791";
        let halfway = "179769313486231580793728971405303415079934132710037826936173778980444968292764750946649017977587207096330286416692887910946555547851940402630657488671505820681908902000708383676273854845817711531764475730270069855571366959622842914819860834936475292719074168444365510704342711559699508093042880177904174497792";
        let above = "179769313486231580793728971405303415079934132710037826936173778980444968292764750946649017977587207096330286416692887910946555547851940402630657488671505820681908902000708383676273854845817711531764475730270069855571366959622842914819860834936475292719074168444365510704342711559699508093042880177904174497793";
        assert_eq!(number(below).unwrap().to_bits(), 0x7fef_ffff_ffff_ffff);
        assert_eq!(number(halfway), Err(FloatError::Overflow));
        assert_eq!(number(above), Err(FloatError::Overflow));
        assert_eq!(
            number(&format!("-{below}")).unwrap().to_bits(),
            0xffef_ffff_ffff_ffff
        );
        assert_eq!(number(&format!("-{halfway}")), Err(FloatError::Overflow));
    }

    #[test]
    fn very_long_mantissas_and_exponents_do_not_use_fixed_width_exponents() {
        let positive_zero = format!("0e{}", "9".repeat(5_000));
        let negative_zero = format!("-0e-{}", "9".repeat(5_000));
        assert_eq!(number(&positive_zero).unwrap().to_bits(), 0);
        assert_eq!(
            number(&negative_zero).unwrap().to_bits(),
            0x8000_0000_0000_0000
        );
        assert_eq!(
            number(&format!("1e{}", "9".repeat(5_000))),
            Err(FloatError::Overflow)
        );
        assert_eq!(
            number(&format!("-1e-{}", "9".repeat(5_000)))
                .unwrap()
                .to_bits(),
            0x8000_0000_0000_0000
        );

        let cancel = format!("1{}e-5000", "0".repeat(5_000));
        assert_eq!(number(&cancel).unwrap().to_bits(), 0x3ff0_0000_0000_0000);
        let token = JsonNumberToken::new(cancel.clone()).unwrap();
        assert_eq!(
            token.to_finite_f64().unwrap().to_bits(),
            0x3ff0_0000_0000_0000
        );
    }

    #[test]
    fn deterministic_finite_bit_patterns_round_trip_and_emit_cross_platform_transcript() {
        let mut state = 0x5eed_cafe_d15c_a11e_u64;
        let mut checked = 0usize;
        let mut transcript = 0xcbf2_9ce4_8422_2325_u64;
        let mut feed = |bytes: &[u8]| {
            for byte in bytes {
                transcript ^= u64::from(*byte);
                transcript = transcript.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        let fixed = [
            "0",
            "-0",
            "0.1",
            "1e-400",
            "-1e-400",
            "5e-324",
            "-5e-324",
            "2.2250738585072014e-308",
            "1.7976931348623157e308",
            "1e309",
            "1.00000000000000011102230246251565404236316680908203125",
        ];
        for text in fixed {
            feed(&(text.len() as u64).to_le_bytes());
            feed(text.as_bytes());
            match number(text) {
                Ok(value) => {
                    feed(&[0]);
                    feed(&value.to_bits().to_le_bytes());
                }
                Err(error) => {
                    feed(&[1, float_error_id(error)]);
                }
            }
        }

        while checked < 10_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let bits = state;
            let exponent = (bits >> 52) & 0x7ff;
            if exponent == 0x7ff {
                continue;
            }
            let value = FiniteF64::from_bits(bits).unwrap();
            let decimal = value.get().to_string();
            let parsed = JsonNumberRef::new(&decimal)
                .unwrap()
                .to_finite_f64()
                .unwrap();
            assert_eq!(parsed.to_bits(), bits, "bits={bits:016x} decimal={decimal}");
            feed(&bits.to_le_bytes());
            feed(&(decimal.len() as u64).to_le_bytes());
            feed(decimal.as_bytes());
            feed(&parsed.to_bits().to_le_bytes());
            checked += 1;
        }
        assert_eq!(checked, 10_000);
        assert_eq!(transcript, 0x15fe_ff1c_c315_046f);
        println!("H2C_NATIVE_WASI_TRANSCRIPT cases={checked} digest={transcript:016x}");
    }

    fn float_error_id(error: FloatError) -> u8 {
        match error {
            FloatError::ConversionFailed => 0,
            FloatError::Overflow => 1,
            FloatError::NonFinite => 2,
        }
    }

    fn decimal_binary_fraction_midpoint(coefficient: u64, delta: i8) -> String {
        let mut digits = vec![1_u8];
        for _ in 0..1075 {
            multiply_decimal_digits(&mut digits, 5);
        }
        multiply_decimal_digits(&mut digits, coefficient);
        match delta {
            -1 => subtract_one_decimal_digit(&mut digits),
            0 => {}
            1 => add_one_decimal_digit(&mut digits),
            _ => unreachable!(),
        }
        let significant = digits
            .iter()
            .rev()
            .map(|digit| char::from(b'0' + *digit))
            .collect::<String>();
        format!("0.{}{}", "0".repeat(1075 - significant.len()), significant)
    }

    fn multiply_decimal_digits(digits: &mut Vec<u8>, factor: u64) {
        let mut carry = 0_u64;
        for digit in digits.iter_mut() {
            let value = u64::from(*digit) * factor + carry;
            *digit = (value % 10) as u8;
            carry = value / 10;
        }
        while carry > 0 {
            digits.push((carry % 10) as u8);
            carry /= 10;
        }
    }

    fn add_one_decimal_digit(digits: &mut Vec<u8>) {
        let mut carry = 1_u8;
        for digit in digits.iter_mut() {
            let value = *digit + carry;
            *digit = value % 10;
            carry = value / 10;
            if carry == 0 {
                return;
            }
        }
        if carry != 0 {
            digits.push(carry);
        }
    }

    fn subtract_one_decimal_digit(digits: &mut [u8]) {
        for digit in digits.iter_mut() {
            if *digit == 0 {
                *digit = 9;
            } else {
                *digit -= 1;
                return;
            }
        }
    }
}
