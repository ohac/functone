use functone_project::model::{
    NoteEvent, NoteEventId, Pitch, ProjectDefaults, Ratio, SequenceDefaults, SequenceDefinition,
    SequenceId, SequenceInstance, SequenceInstanceId, TempoChange, TempoMapDefinition, TempoMapId,
    TimePosition, TimeRange, TuningDefinition, TuningId, TuningScale,
};
use functone_project::{FiniteF64, Rational};
use std::collections::BTreeMap;

fn rational(numerator: i64, denominator: u64) -> Rational {
    Rational::new(numerator, denominator).unwrap()
}

fn note(
    id: &str,
    start: Rational,
    duration: Rational,
    gate: Rational,
    pitch: Pitch,
    amplitude: f64,
) -> NoteEvent {
    NoteEvent {
        id: id.parse::<NoteEventId>().unwrap(),
        start,
        duration,
        gate,
        pitch,
        amplitude: FiniteF64::new(amplitude).unwrap(),
        pan: None,
    }
}

#[test]
fn nested_sketch_composes_public_musical_and_sequence_models_without_resolution() {
    let equal_like_id = "equal_like".parse::<TuningId>().unwrap();
    let alternate_id = "alternate".parse::<TuningId>().unwrap();
    let mut tunings = BTreeMap::new();
    tunings.insert(
        equal_like_id.clone(),
        TuningDefinition {
            name: Some("equal_like".to_owned()),
            description: None,
            reference_hz: FiniteF64::new(440.0).unwrap(),
            reference_degree: 69,
            period_ratio: Ratio::Rational(rational(2, 1)),
            scale: TuningScale::EqualDivisions { divisions: 12 },
        },
    );
    tunings.insert(
        alternate_id.clone(),
        TuningDefinition {
            name: Some("alternate".to_owned()),
            description: Some("Rational and real authored ratios".to_owned()),
            reference_hz: FiniteF64::new(432.0).unwrap(),
            reference_degree: 0,
            period_ratio: Ratio::Rational(rational(2, 1)),
            scale: TuningScale::Ratios {
                ratios: vec![
                    Ratio::Rational(rational(1, 1)),
                    Ratio::Real(FiniteF64::new(1.5).unwrap()),
                ],
            },
        },
    );

    let normal_id = "normal".parse::<TempoMapId>().unwrap();
    let changing_id = "changing".parse::<TempoMapId>().unwrap();
    let mut tempo_maps = BTreeMap::new();
    tempo_maps.insert(
        normal_id.clone(),
        TempoMapDefinition {
            name: Some("normal".to_owned()),
            description: None,
            base_bpm: rational(120, 1),
            changes: Vec::new(),
        },
    );
    tempo_maps.insert(
        changing_id.clone(),
        TempoMapDefinition {
            name: Some("changing".to_owned()),
            description: None,
            base_bpm: rational(100, 1),
            changes: vec![TempoChange {
                at: rational(8, 1),
                bpm: rational(90, 1),
            }],
        },
    );

    let project_defaults = ProjectDefaults {
        tuning: Some(equal_like_id.clone()),
        tempo_map: Some(normal_id.clone()),
    };

    let phrase_id = "phrase".parse::<SequenceId>().unwrap();
    let verse_id = "verse".parse::<SequenceId>().unwrap();
    let chorus_id = "chorus".parse::<SequenceId>().unwrap();
    let song_id = "song".parse::<SequenceId>().unwrap();

    let mut phrase = SequenceDefinition::new(rational(4, 1));
    phrase.name = Some("Phrase".to_owned());
    phrase.notes = vec![
        note(
            "n1",
            rational(0, 1),
            rational(1, 1),
            rational(3, 4),
            Pitch::Degree(0),
            0.8,
        ),
        note(
            "n2",
            rational(1, 1),
            rational(1, 1),
            rational(1, 1),
            Pitch::Degree(4),
            0.7,
        ),
        note(
            "n3",
            rational(2, 1),
            rational(1, 1),
            rational(1, 2),
            Pitch::Degree(7),
            0.6,
        ),
        note(
            "n4",
            rational(3, 1),
            rational(3, 2),
            rational(1, 1),
            Pitch::Hertz(FiniteF64::new(440.0).unwrap()),
            0.5,
        ),
    ];

    let mut verse = SequenceDefinition::new(rational(8, 1));
    verse.name = Some("Verse".to_owned());
    verse.defaults = SequenceDefaults {
        tuning: Some(equal_like_id.clone()),
        tempo_map: None,
    };
    let mut verse_phrase = SequenceInstance::new(
        "phrase_use".parse::<SequenceInstanceId>().unwrap(),
        phrase_id.clone(),
    );
    verse_phrase.repeat = 2;
    verse.instances.push(verse_phrase);

    let mut chorus = SequenceDefinition::new(rational(8, 1));
    chorus.name = Some("Chorus".to_owned());
    chorus.defaults = SequenceDefaults {
        tuning: None,
        tempo_map: Some(normal_id.clone()),
    };
    let mut chorus_phrase = SequenceInstance::new(
        "phrase_use".parse::<SequenceInstanceId>().unwrap(),
        phrase_id.clone(),
    );
    chorus_phrase.amplitude_scale = FiniteF64::new(0.8).unwrap();
    chorus_phrase.repeat = 2;
    chorus.instances.push(chorus_phrase);

    let mut song = SequenceDefinition::new(rational(16, 1));
    song.name = Some("Nested Sketch".to_owned());
    song.defaults = SequenceDefaults {
        tuning: Some(alternate_id.clone()),
        tempo_map: Some(changing_id.clone()),
    };
    song.notes.push(note(
        "song_note",
        rational(1, 2),
        rational(1, 1),
        rational(1, 1),
        Pitch::Degree(2),
        0.9,
    ));
    song.instances.push(SequenceInstance::new(
        "verse_use".parse::<SequenceInstanceId>().unwrap(),
        verse_id.clone(),
    ));
    let mut chorus_use = SequenceInstance::new(
        "chorus_use".parse::<SequenceInstanceId>().unwrap(),
        chorus_id.clone(),
    );
    chorus_use.start = rational(8, 1);
    chorus_use.transpose = 4;
    chorus_use.time_scale = rational(1, 2);
    chorus_use.amplitude_scale = FiniteF64::new(1.2).unwrap();
    song.instances.push(chorus_use);

    let mut sequences = BTreeMap::new();
    sequences.insert(phrase_id.clone(), phrase);
    sequences.insert(verse_id.clone(), verse);
    sequences.insert(chorus_id.clone(), chorus);
    sequences.insert(song_id.clone(), song);

    // The typed IDs key the three independent definition maps. No resolver or
    // expansion is involved in these lookups.
    assert_eq!(tunings.len(), 2);
    assert!(tunings.contains_key(&equal_like_id));
    assert!(tunings.contains_key(&alternate_id));
    assert_eq!(tempo_maps.len(), 2);
    assert!(tempo_maps.contains_key(&normal_id));
    assert!(tempo_maps.contains_key(&changing_id));
    assert_eq!(sequences.len(), 4);
    assert_eq!(sequences[&phrase_id].notes.len(), 4);
    assert_eq!(sequences[&phrase_id].instances.len(), 0);
    assert_eq!(sequences[&verse_id].notes.len(), 0);
    assert_eq!(sequences[&verse_id].instances.len(), 1);
    assert_eq!(sequences[&chorus_id].notes.len(), 0);
    assert_eq!(sequences[&chorus_id].instances.len(), 1);
    assert_eq!(sequences[&song_id].notes.len(), 1);
    assert_eq!(sequences[&song_id].instances.len(), 2);
    assert_eq!(
        sequences
            .values()
            .map(|definition| definition.notes.len())
            .sum::<usize>(),
        5
    );
    assert_eq!(
        sequences
            .values()
            .map(|definition| definition.instances.len())
            .sum::<usize>(),
        4
    );
    assert_eq!(sequences[&verse_id].instances[0].sequence, phrase_id);
    assert_eq!(sequences[&chorus_id].instances[0].sequence, phrase_id);
    assert_eq!(
        sequences[&verse_id].instances[0].id,
        sequences[&chorus_id].instances[0].id
    );

    let phrase_notes = &sequences[&"phrase".parse::<SequenceId>().unwrap()].notes;
    assert_eq!(
        phrase_notes
            .iter()
            .map(|note| note.id.as_str())
            .collect::<Vec<_>>(),
        ["n1", "n2", "n3", "n4"]
    );
    assert_eq!(
        phrase_notes
            .iter()
            .map(|note| note.start)
            .collect::<Vec<_>>(),
        [
            rational(0, 1),
            rational(1, 1),
            rational(2, 1),
            rational(3, 1)
        ]
    );
    assert_eq!(
        phrase_notes
            .iter()
            .map(|note| note.duration)
            .collect::<Vec<_>>(),
        [
            rational(1, 1),
            rational(1, 1),
            rational(1, 1),
            rational(3, 2)
        ]
    );
    assert_eq!(
        phrase_notes
            .iter()
            .map(|note| note.gate)
            .collect::<Vec<_>>(),
        [
            rational(3, 4),
            rational(1, 1),
            rational(1, 2),
            rational(1, 1)
        ]
    );
    assert_eq!(
        phrase_notes
            .iter()
            .map(|note| note.amplitude)
            .collect::<Vec<_>>(),
        [0.8, 0.7, 0.6, 0.5].map(|value| FiniteF64::new(value).unwrap())
    );
    assert!(matches!(phrase_notes[0].pitch, Pitch::Degree(0)));
    assert!(matches!(phrase_notes[3].pitch, Pitch::Hertz(_)));
    assert_eq!(phrase_notes[0].gate, rational(3, 4));
    assert_eq!(phrase_notes[3].duration, rational(3, 2));
    let n4_end = phrase_notes[3]
        .start
        .checked_add(phrase_notes[3].duration)
        .unwrap();
    assert_eq!(n4_end, rational(9, 2));
    assert!(n4_end.cmp_checked(sequences[&phrase_id].length).is_gt());
    assert_eq!(sequences[&song_id].notes[0].start, rational(1, 2));
    assert_eq!(sequences[&song_id].instances[1].start, rational(8, 1));
    assert_eq!(sequences[&song_id].instances[1].transpose, 4);
    assert_eq!(sequences[&song_id].instances[1].time_scale, rational(1, 2));
    assert_eq!(sequences[&song_id].instances[1].repeat, 1);
    assert_eq!(sequences[&verse_id].instances[0].repeat, 2);
    assert_eq!(sequences[&chorus_id].instances[0].repeat, 2);
    assert_eq!(
        sequences[&phrase_id].length,
        rational(4, 1),
        "child transforms do not mutate the shared definition"
    );
    assert_eq!(
        sequences[&phrase_id].notes[0].amplitude,
        FiniteF64::new(0.8).unwrap(),
        "instance amplitude transforms do not mutate source notes"
    );

    assert_eq!(project_defaults.tuning.as_ref(), Some(&equal_like_id));
    assert_eq!(project_defaults.tempo_map.as_ref(), Some(&normal_id));
    assert_eq!(
        sequences[&song_id].defaults.tuning.as_ref(),
        Some(&alternate_id)
    );
    assert_eq!(
        sequences[&song_id].defaults.tempo_map.as_ref(),
        Some(&changing_id)
    );
    assert_eq!(sequences[&verse_id].defaults.tempo_map, None);
    assert_eq!(sequences[&chorus_id].defaults.tuning, None);
    assert!(sequences[&phrase_id].defaults.is_empty());
    assert_eq!(
        tunings[sequences[&verse_id].defaults.tuning.as_ref().unwrap()]
            .name
            .as_deref(),
        Some("equal_like")
    );
    assert_eq!(
        tempo_maps[sequences[&chorus_id].defaults.tempo_map.as_ref().unwrap()]
            .name
            .as_deref(),
        Some("normal")
    );

    // Timeline values are independent of Sequence length and retain their map ID.
    let independent_position = TimePosition::Beat {
        tempo_map: changing_id.clone(),
        value: rational(-1, 2),
    };
    let render_range = TimeRange {
        start: independent_position.clone(),
        end: TimePosition::Beat {
            tempo_map: changing_id.clone(),
            value: rational(20, 1),
        },
    };
    assert_eq!(render_range.start.kind_name(), "beat");
    assert_eq!(render_range.end.kind_name(), "beat");
    assert_eq!(
        render_range.start,
        TimePosition::Beat {
            tempo_map: changing_id.clone(),
            value: rational(-1, 2),
        }
    );
    assert_eq!(sequences[&song_id].length, rational(16, 1));

    let original_sequences = sequences.clone();
    let mut edited_sequences = sequences.clone();
    assert_eq!(edited_sequences, original_sequences);
    edited_sequences.get_mut(&phrase_id).unwrap().notes[0].amplitude =
        FiniteF64::new(0.25).unwrap();
    assert_eq!(
        sequences[&phrase_id].notes[0].amplitude,
        FiniteF64::new(0.8).unwrap()
    );
    assert_eq!(sequences[&phrase_id].notes[0].id.as_str(), "n1");
    assert_eq!(edited_sequences[&phrase_id].notes[0].id.as_str(), "n1");
    assert_eq!(edited_sequences[&verse_id], original_sequences[&verse_id]);
    assert_eq!(edited_sequences[&chorus_id], original_sequences[&chorus_id]);
    assert_eq!(edited_sequences[&song_id], original_sequences[&song_id]);
    assert_ne!(edited_sequences, original_sequences);

    let mut invalid_sequences = original_sequences.clone();
    let invalid_tuning_id = "missing_tuning".parse::<TuningId>().unwrap();
    let invalid_tempo_id = "missing_tempo".parse::<TempoMapId>().unwrap();
    let invalid_sequence_id = "missing_sequence".parse::<SequenceId>().unwrap();
    {
        let invalid_song = invalid_sequences.get_mut(&song_id).unwrap();
        invalid_song.length = rational(-1, 1);
        invalid_song.instances[0].sequence = invalid_sequence_id.clone();
        invalid_song.defaults.tuning = Some(invalid_tuning_id.clone());
        invalid_song.defaults.tempo_map = Some(invalid_tempo_id.clone());
    }
    {
        let invalid_phrase = invalid_sequences.get_mut(&phrase_id).unwrap();
        invalid_phrase.notes[0].duration = rational(-1, 1);
        invalid_phrase.notes[3].pitch = Pitch::Hertz(FiniteF64::new(-440.0).unwrap());
    }
    invalid_sequences.get_mut(&verse_id).unwrap().instances[0].repeat = 0;
    invalid_sequences.get_mut(&chorus_id).unwrap().instances[0].time_scale = rational(0, 1);

    assert_eq!(sequences, original_sequences);
    assert_eq!(invalid_sequences[&song_id].length, rational(-1, 1));
    assert_eq!(
        invalid_sequences[&song_id].instances[0].sequence,
        invalid_sequence_id
    );
    assert_eq!(
        invalid_sequences[&song_id].defaults.tuning,
        Some(invalid_tuning_id)
    );
    assert_eq!(
        invalid_sequences[&song_id].defaults.tempo_map,
        Some(invalid_tempo_id)
    );
    assert_eq!(
        invalid_sequences[&phrase_id].notes[0].duration,
        rational(-1, 1)
    );
    assert_eq!(
        invalid_sequences[&phrase_id].notes[3].pitch,
        Pitch::Hertz(FiniteF64::new(-440.0).unwrap())
    );
    assert_eq!(invalid_sequences[&verse_id].instances[0].repeat, 0);
    assert_eq!(
        invalid_sequences[&chorus_id].instances[0].time_scale,
        rational(0, 1)
    );
    assert_eq!(
        invalid_sequences[&phrase_id]
            .notes
            .iter()
            .map(|note| note.id.as_str())
            .collect::<Vec<_>>(),
        ["n1", "n2", "n3", "n4"]
    );
    assert_eq!(
        invalid_sequences[&song_id].instances[0].id.as_str(),
        "verse_use"
    );
    assert_eq!(
        invalid_sequences[&song_id].instances[1].id.as_str(),
        "chorus_use"
    );
    assert_ne!(invalid_sequences, original_sequences);

    // The model currently stores five authored Notes and four Instances.
    // A future valid expansion would yield 17 occurrences (8 verse, 8 chorus,
    // and one direct Song Note); this test deliberately does not expand them.
    assert_eq!(
        sequences
            .values()
            .map(|definition| definition.notes.len())
            .sum::<usize>(),
        5
    );
}
