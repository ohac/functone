use functone_project::model::{
    Pitch, ProjectDefaults, ProjectSettings, Ratio, TempoChange, TempoMapDefinition, TempoMapId,
    TimePosition, TimeRange, TuningDefinition, TuningId, TuningScale,
};
use functone_project::{FiniteF64, Rational};
use std::str::FromStr;

#[test]
fn public_musical_foundations_models_compose_without_resolving_or_normalizing() {
    let pitches = [
        Pitch::Degree(i64::MIN),
        Pitch::Hertz(FiniteF64::new(440.0).unwrap()),
    ];
    assert_eq!(pitches[0], Pitch::Degree(i64::MIN));
    assert_eq!(pitches[1], Pitch::Hertz(FiniteF64::new(440.0).unwrap()));

    let rational_three_halves = Ratio::Rational(Rational::new(3, 2).unwrap());
    let real_three_halves = Ratio::Real(FiniteF64::new(1.5).unwrap());
    assert_eq!(
        rational_three_halves.numeric_cmp(&real_three_halves),
        std::cmp::Ordering::Equal
    );
    assert_ne!(rational_three_halves, real_three_halves);

    let ratios = vec![
        rational_three_halves,
        real_three_halves,
        Ratio::Rational(Rational::new(1, 1).unwrap()),
        Ratio::Rational(Rational::new(0, 1).unwrap()),
    ];
    let tuning = TuningDefinition {
        name: Some(String::new()),
        description: Some("authored description".to_owned()),
        reference_hz: FiniteF64::NEG_ZERO,
        reference_degree: i64::MAX,
        period_ratio: Ratio::Rational(Rational::new(0, 1).unwrap()),
        scale: TuningScale::Ratios {
            ratios: ratios.clone(),
        },
    };
    assert_eq!(tuning.name.as_deref(), Some(""));
    assert_eq!(tuning.reference_hz, FiniteF64::NEG_ZERO);
    assert_eq!(tuning.scale, TuningScale::Ratios { ratios });

    let changes = vec![
        TempoChange {
            at: Rational::new(4, 1).unwrap(),
            bpm: Rational::zero(),
        },
        TempoChange {
            at: Rational::new(-1, 2).unwrap(),
            bpm: Rational::new(-30, 1).unwrap(),
        },
        TempoChange {
            at: Rational::new(-1, 2).unwrap(),
            bpm: Rational::new(-30, 1).unwrap(),
        },
    ];
    let tempo = TempoMapDefinition {
        name: None,
        description: None,
        base_bpm: Rational::zero(),
        changes: changes.clone(),
    };
    assert_eq!(tempo.changes, changes);

    let unresolved_map = TempoMapId::from_str("missing_tempo_map").unwrap();
    let position = TimePosition::Beat {
        tempo_map: unresolved_map.clone(),
        value: Rational::new(-7, 3).unwrap(),
    };
    let range = TimeRange {
        start: TimePosition::Frame(10),
        end: TimePosition::Frame(-10),
    };
    assert_eq!(position.kind_name(), "beat");
    assert_eq!(
        position,
        TimePosition::Beat {
            tempo_map: unresolved_map.clone(),
            value: Rational::new(-7, 3).unwrap(),
        }
    );
    assert_eq!(range.start, TimePosition::Frame(10));
    assert_eq!(range.end, TimePosition::Frame(-10));

    let defaults = ProjectDefaults {
        tuning: Some(TuningId::from_str("missing_tuning").unwrap()),
        tempo_map: Some(unresolved_map),
    };
    let settings = ProjectSettings { sample_rate: 0 };
    assert_eq!(
        defaults.tempo_map,
        Some(TempoMapId::from_str("missing_tempo_map").unwrap())
    );
    assert_eq!(settings.sample_rate, 0);
}
