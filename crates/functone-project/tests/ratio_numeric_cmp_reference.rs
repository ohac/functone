use functone_project::model::Ratio;
use functone_project::{FiniteF64, Rational};
use std::cmp::Ordering;

#[test]
fn ratio_numeric_comparison_matches_python_fraction_reference_fixture() {
    let mut checked = 0;
    for (line_number, line) in include_str!("data/ratio_numeric_cmp_reference.csv")
        .lines()
        .enumerate()
    {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let fields: Vec<_> = line.split(',').collect();
        assert_eq!(
            fields.len(),
            5,
            "invalid fixture row at line {}",
            line_number + 1
        );
        let category = fields[0];
        let numerator = fields[1].parse::<i64>().unwrap();
        let denominator = fields[2].parse::<u64>().unwrap();
        let real_bits = u64::from_str_radix(fields[3], 16).unwrap();
        let expected = match fields[4] {
            "-1" => Ordering::Less,
            "0" => Ordering::Equal,
            "1" => Ordering::Greater,
            other => panic!(
                "invalid expected ordering {other:?} at line {}",
                line_number + 1
            ),
        };

        let rational = Rational::new(numerator, denominator).unwrap();
        let real = FiniteF64::from_bits(real_bits).unwrap();
        assert_eq!(
            Ratio::Rational(rational).numeric_cmp(&Ratio::Real(real)),
            expected,
            "reference mismatch at fixture line {} ({category}: {numerator}/{denominator} vs {real_bits:016x})",
            line_number + 1,
        );
        checked += 1;
    }

    assert_eq!(checked, 10_000, "reference fixture case count changed");
}
