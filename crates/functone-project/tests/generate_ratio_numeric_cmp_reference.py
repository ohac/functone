#!/usr/bin/env python3
"""Regenerate the deterministic Ratio comparison reference fixture.

Run from the repository root with:

    python3 crates/functone-project/tests/generate_ratio_numeric_cmp_reference.py

The fixture uses only Python's standard library. Its expected ordering is
computed independently with fractions.Fraction.from_float, which represents
each finite binary64 value exactly.
"""

from fractions import Fraction
import math
from pathlib import Path
import random
import struct


I64_MIN = -(1 << 63)
I64_MAX = (1 << 63) - 1
U64_MAX = (1 << 64) - 1
CASE_COUNT = 10_000
SEED = 0x4833443252415449


def bits_of(value: float) -> int:
    return struct.unpack(">Q", struct.pack(">d", value))[0]


def float_of(bits: int) -> float:
    return struct.unpack(">d", struct.pack(">Q", bits))[0]


def cmp(left: Fraction, right: Fraction) -> int:
    return (left > right) - (left < right)


def main() -> None:
    cases: list[tuple[str, int, int, int, int]] = []

    def add(category: str, numerator: int, denominator: int, bits: int) -> None:
        value = float_of(bits)
        if not math.isfinite(value):
            return
        expected = cmp(Fraction(numerator, denominator), Fraction.from_float(value))
        cases.append((category, numerator, denominator, bits, expected))

    special_bits = [
        0x0000000000000000,  # +0
        0x8000000000000000,  # -0
        0x0000000000000001,  # minimum positive subnormal
        0x8000000000000001,  # minimum negative subnormal
        0x000FFFFFFFFFFFFF,  # maximum positive subnormal
        0x0010000000000000,  # minimum positive normal
        0x8010000000000000,  # minimum negative normal
        0x7FEFFFFFFFFFFFFF,  # maximum finite positive
        0xFFEFFFFFFFFFFFFF,  # maximum finite negative
        bits_of(1.0),
        bits_of(-1.0),
        bits_of(2.0),
        bits_of(-2.0),
        bits_of(float(1 << 53)),
        bits_of(float(1 << 63)),
    ]
    edge_rationals = [
        (0, 1),
        (0, U64_MAX),
        (1, 1),
        (-1, 1),
        (1, 10),
        (-1, 10),
        (1, 3),
        (-1, 3),
        (3, 2),
        (-3, 2),
        (I64_MIN, 1),
        (I64_MAX, 1),
        (I64_MIN, U64_MAX),
        (I64_MAX, U64_MAX),
        (1, U64_MAX),
        (-1, U64_MAX),
        ((1 << 53) + 1, 1 << 53),
        ((1 << 53) - 1, 1 << 53),
    ]

    for numerator, denominator in edge_rationals:
        for bits in special_bits:
            add("edge", numerator, denominator, bits)

        exact_rounded = float(Fraction(numerator, denominator))
        if math.isfinite(exact_rounded):
            rounded_bits = bits_of(exact_rounded)
            add("near", numerator, denominator, rounded_bits)
            for adjacent in (
                math.nextafter(exact_rounded, -math.inf),
                math.nextafter(exact_rounded, math.inf),
            ):
                if math.isfinite(adjacent):
                    add("near", numerator, denominator, bits_of(adjacent))

    rng = random.Random(SEED)
    while len(cases) < CASE_COUNT:
        numerator = rng.randint(I64_MIN, I64_MAX)
        denominator = rng.choice((rng.randint(1, U64_MAX), U64_MAX, 1))
        approximation = float(Fraction(numerator, denominator))
        if math.isfinite(approximation):
            add("random_near", numerator, denominator, bits_of(approximation))
            below = math.nextafter(approximation, -math.inf)
            above = math.nextafter(approximation, math.inf)
            if math.isfinite(below):
                add("random_near", numerator, denominator, bits_of(below))
            if math.isfinite(above):
                add("random_near", numerator, denominator, bits_of(above))

        exponent_field = rng.randrange(0x7FF)
        arbitrary_bits = (
            (rng.getrandbits(1) << 63)
            | (exponent_field << 52)
            | rng.getrandbits(52)
        )
        add("random_bits", numerator, denominator, arbitrary_bits)

    cases = cases[:CASE_COUNT]
    output = Path(__file__).with_name("data") / "ratio_numeric_cmp_reference.csv"
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("w", encoding="ascii", newline="\n") as stream:
        stream.write("# category,numerator,denominator,real_bits_hex,ordering\n")
        for category, numerator, denominator, bits, expected in cases:
            stream.write(
                f"{category},{numerator},{denominator},{bits:016x},{expected}\n"
            )
    print(f"wrote {len(cases)} reference comparisons to {output}")


if __name__ == "__main__":
    main()
