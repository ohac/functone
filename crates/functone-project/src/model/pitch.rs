//! Project-owned musical pitch and frequency-ratio values.
//!
//! These types preserve the authored representation. They do not resolve a
//! Tuning, convert between degrees and Hertz, or impose musical validity
//! constraints. `Ratio::numeric_cmp()` compares variants numerically without
//! changing their stored representation or Model Equality.
//!
//! ```
//! use functone_project::model::{Pitch, Ratio};
//! use functone_project::{FiniteF64, Rational};
//!
//! let degree = Pitch::Degree(i64::MIN);
//! let frequency = Pitch::Hertz(FiniteF64::new(-0.0).unwrap());
//! let exact_ratio = Ratio::Rational(Rational::new(3, 2).unwrap());
//! let real_ratio = Ratio::Real(FiniteF64::new(1.5).unwrap());
//!
//! assert_ne!(degree, frequency);
//! assert_ne!(exact_ratio, real_ratio);
//! ```

use crate::types::{FiniteF64, Rational};
use core::cmp::Ordering;

/// A Project pitch, retaining whether it was authored as a scale degree, an
/// absolute frequency, or a General MIDI percussion selector.
///
/// Degree values are signed scale steps, not MIDI note numbers or semitones.
/// Hertz values retain every finite binary64 value, including zero, negative
/// values, signed zero, and subnormals. GM percussion numbers in the 35–81
/// range are instrument selectors, not frequencies or tuning degrees.
/// Musical validity is checked later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pitch {
    /// A signed scale degree, with no implied division or tuning.
    Degree(i64),
    /// An authored absolute frequency in Hertz.
    Hertz(FiniteF64),
    /// A General MIDI percussion note number (35 through 81 inclusive).
    ///
    /// This is an instrument selector, not a scale degree or frequency.
    GmPercussion(u8),
}

/// A Project frequency ratio retaining its authored numeric representation.
///
/// `Rational` and `Real` are distinct Model variants even when they denote
/// the same mathematical value. Numeric comparison across variants is
/// provided by [`Ratio::numeric_cmp`]. Hash is Rust collection support,
/// not a persistent content hash. Zero and negative ratios remain
/// representable for later semantic validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ratio {
    /// An exact normalized rational value.
    Rational(Rational),
    /// A finite binary64 value preserving its bit pattern.
    Real(FiniteF64),
}

impl Ratio {
    /// Compare the represented mathematical values exactly.
    ///
    /// This numeric ordering is distinct from Model Equality: a Rational and
    /// a Real can compare numerically equal while remaining unequal as
    /// `Ratio` values, and Real positive and negative zero compare numerically
    /// equal while retaining distinct bitwise Model Equality.
    pub fn numeric_cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Rational(left), Self::Rational(right)) => left.cmp_checked(*right),
            (Self::Real(left), Self::Real(right)) => left.numeric_cmp(*right),
            (Self::Rational(rational), Self::Real(real)) => rational_real_cmp(*rational, *real),
            (Self::Real(real), Self::Rational(rational)) => {
                rational_real_cmp(*rational, *real).reverse()
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumericSign {
    Negative,
    Zero,
    Positive,
}

#[derive(Clone, Copy)]
struct Binary64Parts {
    sign: NumericSign,
    mantissa: u64,
    exponent: i32,
}

fn rational_real_cmp(rational: Rational, real: FiniteF64) -> Ordering {
    let numerator = rational.numerator();
    let rational_sign = match numerator.cmp(&0) {
        Ordering::Less => NumericSign::Negative,
        Ordering::Equal => NumericSign::Zero,
        Ordering::Greater => NumericSign::Positive,
    };
    let binary = decompose_finite_f64(real);

    if rational_sign != binary.sign {
        return sign_cmp(rational_sign, binary.sign);
    }
    if rational_sign == NumericSign::Zero {
        return Ordering::Equal;
    }

    let magnitude_order = compare_positive_rational_to_binary(
        numerator.unsigned_abs(),
        rational.denominator(),
        binary.mantissa,
        binary.exponent,
    );
    if rational_sign == NumericSign::Negative {
        magnitude_order.reverse()
    } else {
        magnitude_order
    }
}

fn sign_cmp(left: NumericSign, right: NumericSign) -> Ordering {
    match (left, right) {
        (NumericSign::Negative, NumericSign::Negative)
        | (NumericSign::Zero, NumericSign::Zero)
        | (NumericSign::Positive, NumericSign::Positive) => Ordering::Equal,
        (NumericSign::Negative, _) | (NumericSign::Zero, NumericSign::Positive) => Ordering::Less,
        (_, NumericSign::Negative) | (NumericSign::Positive, NumericSign::Zero) => {
            Ordering::Greater
        }
    }
}

fn decompose_finite_f64(value: FiniteF64) -> Binary64Parts {
    let bits = value.to_bits();
    let sign_bit = bits >> 63;
    let exponent_field = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1_u64 << 52) - 1);

    let (mantissa, exponent) = if exponent_field == 0 {
        (fraction, -1074)
    } else {
        ((1_u64 << 52) | fraction, exponent_field - 1075)
    };

    let sign = if mantissa == 0 {
        NumericSign::Zero
    } else if sign_bit == 1 {
        NumericSign::Negative
    } else {
        NumericSign::Positive
    };

    Binary64Parts {
        sign,
        mantissa,
        exponent,
    }
}

fn compare_positive_rational_to_binary(
    numerator: u64,
    denominator: u64,
    mantissa: u64,
    exponent: i32,
) -> Ordering {
    debug_assert!(numerator > 0);
    debug_assert!(denominator > 0);
    debug_assert!(mantissa > 0);

    let left = numerator as u128;
    // A finite binary64 mantissa is at most 53 bits; multiplying it by the
    // 64-bit denominator therefore needs at most 117 bits in this u128.
    let right = (mantissa as u128) * (denominator as u128);
    let left_bits = bit_len(left) as i32;
    let right_bits = bit_len(right) as i32;
    let scaled_right_bits = right_bits + exponent;

    // Compare effective bit lengths before shifting. This also avoids trying
    // to shift by extreme binary64 exponents such as -1074 or +971.
    match left_bits.cmp(&scaled_right_bits) {
        Ordering::Equal => {}
        order => return order,
    }

    if exponent >= 0 {
        let shift = exponent as u32;
        // Equal bit lengths imply the shifted value is at most `left`, which
        // has at most 64 bits; thus the shift is < 128 and cannot overflow.
        debug_assert!(shift < 128);
        debug_assert!(right_bits + exponent <= 128);
        left.cmp(&(right << shift))
    } else {
        let shift = (-exponent) as u32;
        // Equal bit lengths imply this shifted value has the bit length of
        // `right` (at most 117 bits), so the shift is < 128 and cannot overflow.
        debug_assert!(shift < 128);
        debug_assert!(left_bits + (-exponent) <= 128);
        (left << shift).cmp(&right)
    }
}

fn bit_len(value: u128) -> u32 {
    u128::BITS - value.leading_zeros()
}
