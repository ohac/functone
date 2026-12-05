# H.3d.2 Exact Ratio Numeric Comparison

H.3d.2 adds `Ratio::numeric_cmp(&self, &Self) -> Ordering`. It compares the
mathematical values represented by the `Rational` and `Real` variants without
changing their stored representation, Model Equality, or Hash behavior. It
does not add `Ord`/`PartialOrd`, arithmetic, or Rational/Real conversions.

## Comparison paths

- Rational/Rational delegates to `Rational::cmp_checked`, which compares
  signed cross-products exactly in `i128`. A signed i64 numerator magnitude
  is at most 2^63 and a u64 denominator is at most 2^64 - 1, so each product
  has magnitude at most 2^127 - 2^63 and fits in `i128`.
- Real/Real delegates to `FiniteF64::numeric_cmp`; finite values are compared
  by their numeric value, so positive and negative zero compare Equal.
- Real/Rational reverses the Rational/Real result.
- Rational/Real classifies each operand as negative, zero, or positive first.
  Opposite signs determine the result immediately; both zeros compare Equal.
  Same-sign nonzero inputs compare magnitudes, and negative inputs reverse
  that result.

## Exact mixed Rational/binary64 comparison

For Rational numerator `n`, positive denominator `d`, and finite binary64
value `f`, the implementation compares `|n| / d` with the exact binary
representation `m * 2^e`. It extracts the exponent and fraction from
`FiniteF64::to_bits()`:

- Normal: `m = 2^52 + fraction`, `e = exponent_field - 1075`.
- Subnormal: `m = fraction`, `e = -1074`.

FiniteF64 already excludes NaN and infinities. Zero is classified before the
positive-mantissa comparison, so both signed-zero bit patterns use numeric
zero semantics.

The magnitude comparison transforms `|n| / d` versus `m * 2^e` into
`a` versus `b * 2^e`, where `a = n.unsigned_abs()` and `b = m * d`.
`a` is at most 64 bits. The mantissa is at most 53 bits and `d` is at most 64
bits, so `b < 2^117` and its multiplication fits in `u128`.

Before shifting, it compares `bit_len(a)` with `bit_len(b) + e`. The binary64
exponent is between -1074 and 971, so this addition fits in `i32`. If these
effective bit lengths differ, their order determines the exact comparison and
no shift is attempted. If they match:

- For `e >= 0`, compare `a` with `b << e`. Equality of bit lengths implies
  the shifted value has at most 64 bits, so the shift is below 128 and the
  operation fits in `u128`.
- For `e < 0`, compare `a << -e` with `b`. Equality implies the shifted
  value has the bit length of `b`, at most 117 bits; the shift is below 128
  and also fits in `u128`.

Thus the mixed path uses only bounded integer arithmetic and bit operations:
no floating arithmetic, approximation, epsilon, logarithm, arbitrary
precision integer, allocation, or Clone. The Rust tests cover both shift
directions, effective-bit-length early exits, signs, zeros, exponent
extremes, and numeric-equivalent representations.

## Independent reference fixture

`crates/functone-project/tests/generate_ratio_numeric_cmp_reference.py`
generates the checked-in 10,000-row
`crates/functone-project/tests/data/ratio_numeric_cmp_reference.csv` fixture.
It uses only Python's standard library, a fixed seed, `fractions.Fraction`,
and `Fraction.from_float()` to model each binary64 value exactly. Cases
include hand-selected sign/zero and binary64 boundaries, near-rounded rational
values and adjacent floats, plus deterministic random rational/bit-pattern
pairs. The fixed fixture contains 270 edge, 54 near, 7,257 random-near and
2,419 random-bit cases. Every Real is recorded as its 64-bit hexadecimal
pattern alongside the expected ordering. The Rust integration test reads this
same fixture in ordinary Native and WASI test runs; Python is needed only to
regenerate it.

Reproduce the fixture with:

```text
python3 crates/functone-project/tests/generate_ratio_numeric_cmp_reference.py
```

The H.3d.1 `Pitch`, `Ratio`, `Rational`, and `FiniteF64` data representations
are unchanged. Re-running the H.3d.1 Release layout harness after this change
produced the same observations on Native and WASI, and the same LLVM IR layout
constant on `wasm32-unknown-unknown`:

| Type | Native | `wasm32-wasip1` | `wasm32-unknown-unknown` |
|---|---:|---:|---:|
| `Pitch` | 16/8 | 16/8 | 16/8 |
| `Ratio` | 24/8 | 24/8 | 24/8 |
| `FiniteF64` | 8/8 | 8/8 | 8/8 |
| `Rational` | 16/8 | 16/8 | 16/8 |

Layout values remain observations, not ABI guarantees; see
[`H3D1_MODEL_LAYOUT.md`](H3D1_MODEL_LAYOUT.md).
