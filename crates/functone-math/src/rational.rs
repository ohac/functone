use core::cmp::Ordering;
use core::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RationalError {
    ZeroDenominator,
    DivisionByZero,
    NonPositive,
    Overflow,
}

impl fmt::Display for RationalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroDenominator => "rational denominator is zero",
            Self::DivisionByZero => "division by zero",
            Self::NonPositive => "rational value must be positive",
            Self::Overflow => "rational arithmetic overflow",
        })
    }
}

impl std::error::Error for RationalError {}

/// A normalized signed rational with a strictly positive denominator.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Rational {
    numerator: i64,
    denominator: u64,
}

impl Rational {
    pub fn new(numerator: i64, denominator: u64) -> Result<Self, RationalError> {
        if denominator == 0 {
            return Err(RationalError::ZeroDenominator);
        }
        Self::from_wide(numerator as i128, denominator as u128)
    }

    pub const fn zero() -> Self {
        Self {
            numerator: 0,
            denominator: 1,
        }
    }

    pub const fn one() -> Self {
        Self {
            numerator: 1,
            denominator: 1,
        }
    }

    pub const fn numerator(self) -> i64 {
        self.numerator
    }

    pub const fn denominator(self) -> u64 {
        self.denominator
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, RationalError> {
        let left = (self.numerator as i128)
            .checked_mul(rhs.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let right = (rhs.numerator as i128)
            .checked_mul(self.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let numerator = left.checked_add(right).ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        Self::from_wide(numerator, denominator)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, RationalError> {
        let left = (self.numerator as i128)
            .checked_mul(rhs.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let right = (rhs.numerator as i128)
            .checked_mul(self.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let numerator = left.checked_sub(right).ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        Self::from_wide(numerator, denominator)
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, RationalError> {
        let numerator = (self.numerator as i128)
            .checked_mul(rhs.numerator as i128)
            .ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        Self::from_wide(numerator, denominator)
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, RationalError> {
        if rhs.numerator == 0 {
            return Err(RationalError::DivisionByZero);
        }
        let numerator_magnitude = (self.numerator.unsigned_abs() as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.numerator.unsigned_abs() as u128)
            .ok_or(RationalError::Overflow)?;
        let numerator = if (self.numerator < 0) != (rhs.numerator < 0) {
            -(i128::try_from(numerator_magnitude).map_err(|_| RationalError::Overflow)?)
        } else {
            i128::try_from(numerator_magnitude).map_err(|_| RationalError::Overflow)?
        };
        Self::from_wide(numerator, denominator)
    }

    /// Exact comparison without converting to floating point.
    pub fn cmp_checked(self, rhs: Self) -> Ordering {
        let left = self.numerator as i128 * rhs.denominator as i128;
        let right = rhs.numerator as i128 * self.denominator as i128;
        left.cmp(&right)
    }

    /// Negate the rational, reporting overflow for `i64::MIN / 1`.
    pub fn checked_neg(self) -> Result<Self, RationalError> {
        Self::from_wide(-(self.numerator as i128), self.denominator as u128)
    }

    fn from_wide(numerator: i128, denominator: u128) -> Result<Self, RationalError> {
        if denominator == 0 {
            return Err(RationalError::ZeroDenominator);
        }
        if numerator == 0 {
            return Ok(Self::zero());
        }
        let divisor = gcd_u128(numerator.unsigned_abs(), denominator);
        let magnitude = numerator.unsigned_abs() / divisor;
        let reduced_numerator = if numerator < 0 {
            if magnitude == (1_u128 << 127) {
                i128::MIN
            } else {
                -i128::try_from(magnitude).map_err(|_| RationalError::Overflow)?
            }
        } else {
            i128::try_from(magnitude).map_err(|_| RationalError::Overflow)?
        };
        let reduced_denominator = denominator / divisor;
        Ok(Self {
            numerator: i64::try_from(reduced_numerator).map_err(|_| RationalError::Overflow)?,
            denominator: u64::try_from(reduced_denominator).map_err(|_| RationalError::Overflow)?,
        })
    }
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a.max(1)
}

impl Ord for Rational {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_checked(*other)
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.numerator, self.denominator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};
    use std::hash::{Hash, Hasher};

    fn r(numerator: i64, denominator: u64) -> Rational {
        Rational::new(numerator, denominator).unwrap()
    }

    #[test]
    fn existing_rational_operations_and_error_contract_are_preserved() {
        assert_eq!(r(2, 4), r(1, 2));
        assert_eq!(r(-6, 8), r(-3, 4));
        assert_eq!(r(1, 3).checked_add(r(1, 6)).unwrap(), r(1, 2));
        assert_eq!(r(1, 3).checked_sub(r(1, 2)).unwrap(), r(-1, 6));
        assert_eq!(r(-2, 3).checked_mul(r(9, 4)).unwrap(), r(-3, 2));
        assert_eq!(r(-3, 2).checked_div(r(9, 4)).unwrap(), r(-2, 3));
        assert_eq!(Rational::new(1, 0), Err(RationalError::ZeroDenominator));
        assert_eq!(
            r(1, 2).checked_div(Rational::zero()),
            Err(RationalError::DivisionByZero)
        );
        assert_eq!(
            r(i64::MAX, 1).checked_add(Rational::one()),
            Err(RationalError::Overflow)
        );
        assert_eq!(
            r(1, u64::MAX).checked_mul(r(1, u64::MAX)),
            Err(RationalError::Overflow)
        );
        assert_eq!(
            Rational::from_wide(i128::MIN, 1_u128 << 127).unwrap(),
            r(-1, 1)
        );
        assert_eq!(r(i64::MIN, 1).checked_neg(), Err(RationalError::Overflow));
        assert_eq!(r(i64::MIN, 2).checked_neg().unwrap(), r(1_i64 << 62, 1));
    }

    #[test]
    fn construction_normalizes_extreme_signed_and_unsigned_boundaries() {
        let cases = [
            (i64::MIN, 1, i64::MIN, 1),
            (i64::MIN, 2, i64::MIN / 2, 1),
            (i64::MIN, 1_u64 << 63, -1, 1),
            (i64::MIN, u64::MAX, i64::MIN, u64::MAX),
            (i64::MAX, u64::MAX, i64::MAX, u64::MAX),
            (1, u64::MAX, 1, u64::MAX),
            (0, u64::MAX, 0, 1),
        ];
        for (n, d, expected_n, expected_d) in cases {
            let value = Rational::new(n, d).unwrap();
            assert_eq!(
                (value.numerator(), value.denominator()),
                (expected_n, expected_d)
            );
            assert!(value.denominator() >= 1);
            assert_eq!(
                gcd_u128(
                    value.numerator().unsigned_abs() as u128,
                    value.denominator() as u128
                ),
                1
            );
        }
        assert_eq!(Rational::new(i64::MAX, 1).unwrap().numerator(), i64::MAX);
        assert_eq!(Rational::new(i64::MIN, 1).unwrap().numerator(), i64::MIN);
        assert_eq!(
            Rational::new(i64::MAX, 1).unwrap().to_string(),
            "9223372036854775807/1"
        );
    }

    #[test]
    fn equality_hash_order_and_display_follow_normalized_numeric_value() {
        assert_eq!(r(1, 2), r(2, 4));
        assert_eq!(r(0, 7), Rational::zero());
        let values = HashSet::from([r(1, 2), r(2, 4), r(0, 8), r(0, 1)]);
        assert_eq!(values.len(), 2);

        let ordered = [
            r(-3, 2),
            r(-1, 1),
            r(-1, 2),
            r(0, 1),
            r(1, 3),
            r(1, 2),
            r(1, 1),
        ];
        for pair in ordered.windows(2) {
            assert_eq!(pair[0].cmp_checked(pair[1]), Ordering::Less);
            assert_eq!(pair[0].cmp(&pair[1]), Ordering::Less);
            assert_eq!(pair[0].partial_cmp(&pair[1]), Some(Ordering::Less));
        }
        let mut set = BTreeSet::from([r(1, 2), r(-1, 2), r(3, 6), r(0, 7)]);
        assert_eq!(set.len(), 3);
        assert_eq!(set.pop_first(), Some(r(-1, 2)));
        assert_eq!(set.pop_first(), Some(Rational::zero()));
        assert_eq!(set.pop_first(), Some(r(1, 2)));

        let displays = [
            (r(6, 8), "3/4"),
            (r(-6, 8), "-3/4"),
            (r(0, 8), "0/1"),
            (r(120, 1), "120/1"),
            (r(i64::MIN, 1), "-9223372036854775808/1"),
            (r(1, u64::MAX), "1/18446744073709551615"),
        ];
        for (value, expected) in displays {
            assert_eq!(value.to_string(), expected);
        }

        let mut first = std::collections::hash_map::DefaultHasher::new();
        let mut second = std::collections::hash_map::DefaultHasher::new();
        r(1, 2).hash(&mut first);
        r(2, 4).hash(&mut second);
        assert_eq!(first.finish(), second.finish());
    }

    #[test]
    fn exact_ordering_handles_extreme_cross_products_and_is_total() {
        let values = [
            r(i64::MIN, u64::MAX),
            r(i64::MIN, 1),
            r(-1, u64::MAX),
            r(0, 1),
            r(1, u64::MAX),
            r(i64::MAX, 1),
            r(i64::MAX, u64::MAX),
        ];
        for left in values {
            for right in values {
                assert_eq!(left.cmp(&right) == Ordering::Equal, left == right);
                assert_eq!(left.partial_cmp(&right), Some(left.cmp(&right)));
                assert_eq!(left.cmp_checked(right), left.cmp(&right));
            }
        }
        assert!(r(i64::MIN, 1) < r(i64::MIN, u64::MAX));
        assert!(r(i64::MAX, u64::MAX) < r(i64::MAX, 1));
    }

    #[test]
    fn deterministic_rational_display_round_trips() {
        const SEED: u64 = 0x7261_7469_6f6e_616c;
        let mut state = SEED;
        let mut checked = 0;
        for index in 0..10_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let numerator = state as i64;
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let denominator = state.max(1);
            let value = Rational::new(numerator, denominator).unwrap();
            let reduced_n = i128::from(value.numerator());
            let reduced_d = i128::from(value.denominator());
            assert_eq!(
                i128::from(numerator) * reduced_d,
                reduced_n * i128::from(denominator),
                "sample {index}"
            );
            assert_eq!(
                gcd_u128(
                    value.numerator().unsigned_abs() as u128,
                    value.denominator() as u128
                ),
                1
            );
            assert_eq!(
                Rational::new(value.numerator(), value.denominator()),
                Ok(value)
            );
            let displayed = value.to_string();
            let reparsed = parse_rational_for_test(&displayed).unwrap();
            assert_eq!(reparsed, value);
            assert_eq!(reparsed.to_string(), displayed);
            checked += 1;
        }
        assert_eq!(checked, 10_000);
        assert_eq!(SEED, 0x7261_7469_6f6e_616c);
    }

    fn parse_rational_for_test(text: &str) -> Result<Rational, ()> {
        let (numerator, denominator) = text.split_once('/').ok_or(())?;
        if denominator.contains('/') {
            return Err(());
        }
        let n = numerator.parse::<i64>().map_err(|_| ())?;
        let d = denominator.parse::<u64>().map_err(|_| ())?;
        Rational::new(n, d).map_err(|_| ())
    }
}
