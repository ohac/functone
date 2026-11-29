use functone_core::SampleRate;
use functone_seq::{BeatPosition, Bpm, Rational, TempoMap};

/// Shared specification-derived rational and tempo mapping vectors exercised
/// by Native Debug/Release and the WASI Debug/Release smoke binary.
pub fn verify_m4_2_exact_vectors() {
    assert_eq!(
        Rational::new(2, 4).expect("valid rational"),
        Rational::new(1, 2).expect("valid rational")
    );
    assert_eq!(
        Rational::new(1, 3)
            .expect("valid rational")
            .checked_add(Rational::new(1, 6).expect("valid rational"))
            .expect("exact rational sum"),
        Rational::new(1, 2).expect("valid rational")
    );
    assert_eq!(
        Rational::new(i64::MAX, 1)
            .expect("valid rational")
            .checked_add(Rational::one()),
        Err(functone_seq::RationalError::Overflow)
    );
    let quarter = BeatPosition::new(Rational::new(7, 3).expect("valid rational"));
    let negative = BeatPosition::new(Rational::new(-7, 3).expect("valid rational"));
    let tempo = TempoMap::new(
        SampleRate::new(48_000).expect("valid sample rate"),
        Bpm::new(Rational::new(120, 1).expect("valid BPM")).expect("positive BPM"),
        vec![],
    )
    .expect("valid tempo map");
    assert_eq!(tempo.frame_at(quarter).expect("mapped beat").get(), 56_000);
    assert_eq!(
        tempo
            .frame_at(negative)
            .expect("mapped negative beat")
            .get(),
        -56_000
    );
    let changed = TempoMap::new(
        SampleRate::new(48_000).expect("valid sample rate"),
        Bpm::new(Rational::new(120, 1).expect("valid BPM")).expect("positive BPM"),
        vec![functone_seq::TempoChange {
            at: BeatPosition::new(Rational::new(1, 1).expect("valid beat")),
            bpm: Bpm::new(Rational::new(60, 1).expect("valid BPM")).expect("positive BPM"),
        }],
    )
    .expect("valid changed tempo map");
    assert_eq!(
        changed
            .frame_at(BeatPosition::new(Rational::new(2, 1).expect("valid beat")))
            .expect("integrated tempo change")
            .get(),
        72_000
    );

    let tie_tempo = TempoMap::new(
        SampleRate::new(1).expect("valid sample rate"),
        Bpm::new(Rational::new(60, 1).expect("valid BPM")).expect("positive BPM"),
        vec![],
    )
    .expect("valid tempo map");
    assert_eq!(
        tie_tempo
            .frame_at(BeatPosition::new(
                Rational::new(3, 2).expect("valid rational")
            ))
            .expect("positive half-even frame")
            .get(),
        2
    );
    assert_eq!(
        tie_tempo
            .frame_at(BeatPosition::new(
                Rational::new(-3, 2).expect("valid rational")
            ))
            .expect("negative half-even frame")
            .get(),
        -2
    );
}

#[test]
fn m4_2_exact_tempo_vectors_match_the_contract() {
    verify_m4_2_exact_vectors();
}
