struct Example {
    id: &'static str,
    name: &'static str,
    summary: &'static str,
    features: &'static [&'static str],
    operations: &'static [&'static str],
    project: &'static str,
}

fn catalog() -> Vec<Example> {
    vec![
        Example {
            id: "minimal",
            name: "Minimal renderable project",
            summary: "A short four-note Sine sequence.",
            features: &["sequence", "note", "tuning"],
            operations: &["sine"],
            project: crate::init::MINIMAL,
        },
        Example {
            id: "melody",
            name: "Melody",
            summary: "A monophonic melody authored with a Sequence Renderer.",
            features: &["sequence", "note", "sequence_renderer"],
            operations: &["sine"],
            project: include_str!("../../../examples/early_cli/ode_to_joy_project.json"),
        },
        Example {
            id: "polyphonic",
            name: "Polyphonic chords",
            summary: "A chordal project with simultaneous Notes.",
            features: &["sequence", "polyphony"],
            operations: &["sine", "mix_matrix"],
            project: include_str!("../../../examples/early_cli/chord_project.json"),
        },
        Example {
            id: "arrangement",
            name: "Multi-part arrangement",
            summary: "Multiple musical parts combined in a render Graph.",
            features: &["multiple_sequences", "graph_mix"],
            operations: &["sine", "gain", "mix_matrix"],
            project: include_str!("../../../examples/early_cli/multi_part_project.json"),
        },
        Example {
            id: "percussion",
            name: "GM percussion",
            summary: "Multiple GM percussion notes in one Sequence.",
            features: &["gm_percussion", "sequence"],
            operations: &["gm_percussion"],
            project: include_str!(
                "../../../examples/early_cli/gm_percussion_sequence_project.json"
            ),
        },
        Example {
            id: "modulated-delay",
            name: "Modulated Delay modes",
            summary: "Dry, chorus, vibrato, and flanger variants of one GM Clean Guitar signal.",
            features: &["gm_instrument", "modulated_delay", "graph_outputs"],
            operations: &["gm_instrument", "audio_pad", "modulated_delay"],
            project: include_str!("../../../examples/early_cli/modulated_delay_project.json"),
        },
        Example {
            id: "stereo-chorus",
            name: "Stereo Chorus phase comparison",
            summary: "Dry and modulated-delay comparisons with independent stereo LFO phase offsets.",
            features: &["stereo_chorus", "modulated_delay", "graph_outputs"],
            operations: &[
                "gm_instrument",
                "audio_pad",
                "mix_matrix",
                "modulated_delay",
                "stereo_chorus",
            ],
            project: include_str!("../../../examples/early_cli/stereo_chorus_project.json"),
        },
        Example {
            id: "tremolo-auto-pan",
            name: "Tremolo and Auto Pan",
            summary: "Dry, amplitude-modulated, and stereo-panned GM Electric Piano outputs.",
            features: &["tremolo", "auto_pan", "graph_outputs"],
            operations: &["gm_instrument", "tremolo", "auto_pan"],
            project: include_str!("../../../examples/early_cli/tremolo_auto_pan_project.json"),
        },
        Example {
            id: "wah",
            name: "Manual, Auto and LFO Wah",
            summary: "Dry and three Wah control styles applied to one GM Program 29 Version 2 funk performance.",
            features: &[
                "gm_instrument",
                "manual_wah",
                "auto_wah",
                "lfo_wah",
                "graph_outputs",
            ],
            operations: &["gm_instrument", "wah", "auto_wah", "lfo_wah"],
            project: include_str!("../../../examples/early_cli/wah_comparison_project.json"),
        },
        Example {
            id: "drive-effects",
            name: "Saturation, Overdrive and Distortion",
            summary: "Dry, un-oversampled saturation, and two oversampled drive settings on one GM Clean Guitar Version 2 phrase.",
            features: &["gm_instrument", "waveshaper", "distortion", "graph_outputs"],
            operations: &["gm_instrument", "waveshaper", "distortion"],
            project: include_str!("../../../examples/early_cli/drive_effects_project.json"),
        },
        Example {
            id: "guitar-amp-cabinet",
            name: "Guitar amplifier and cabinet models",
            summary: "Dry, clean, crunch, and high-gain amp/cabinet chains on one polyphonic GM guitar performance.",
            features: &[
                "gm_instrument",
                "guitar_amp",
                "guitar_cabinet",
                "graph_outputs",
            ],
            operations: &["guitar_amp", "guitar_cabinet"],
            project: include_str!("../../../examples/early_cli/guitar_amp_cabinet_project.json"),
        },
        Example {
            id: "per-note-release",
            name: "Per-note Release override",
            summary: "A repeated GM percussion Sequence with explicit per-note Release overrides.",
            features: &[
                "gm_percussion",
                "sequence",
                "voice_envelope",
                "per_note_release_frames",
            ],
            operations: &["gm_percussion"],
            project: include_str!(
                "../../../examples/authoring/gm_percussion_per_note_release.json"
            ),
        },
        Example {
            id: "per-note-envelope",
            name: "Per-note Attack and Release overrides",
            summary: "Repeated GM percussion with independently inherited and overridden Note Envelopes.",
            features: &[
                "gm_percussion",
                "sequence",
                "voice_envelope",
                "per_note_attack_frames",
                "per_note_release_frames",
            ],
            operations: &["gm_percussion"],
            project: include_str!(
                "../../../examples/authoring/gm_percussion_per_note_envelope.json"
            ),
        },
        Example {
            id: "sine-pitch-curve",
            name: "Per-note Sine Pitch Curve",
            summary: "Gate-relative pitch bend and vibrato on a NoteField-frequency Sine Voice.",
            features: &[
                "sequence",
                "pitch_curve",
                "voice_envelope",
                "swing",
                "tempo_map",
            ],
            operations: &["sine"],
            project: include_str!("../../../examples/authoring/sine_pitch_curve.json"),
        },
        Example {
            id: "oscillator-pitch-curves",
            name: "Per-note Basic Oscillator Pitch Curves",
            summary: "Independent bend/vibrato curves on triangle, square, sawtooth, and pulse Voices.",
            features: &[
                "sequence",
                "pitch_curve",
                "voice_envelope",
                "oscillator_waveforms",
            ],
            operations: &["oscillator"],
            project: include_str!("../../../examples/authoring/oscillator_pitch_curves.json"),
        },
        Example {
            id: "harmonic-stack-pitch-curve",
            name: "Per-note HarmonicStack Pitch Curve",
            summary: "Independent fundamental bends while keeping each Voice's Nyquist-safe partial set fixed.",
            features: &[
                "sequence",
                "pitch_curve",
                "voice_envelope",
                "harmonic_stack",
            ],
            operations: &["harmonic_stack"],
            project: include_str!("../../../examples/authoring/harmonic_stack_pitch_curve.json"),
        },
        Example {
            id: "gm-synth-bass-pitch-curve",
            name: "GM Synth Bass 1 Pitch Curve",
            summary: "GM Program 39 with an integrated variable-frequency harmonic stack; other GM programs are not yet enabled.",
            features: &[
                "sequence",
                "pitch_curve",
                "voice_envelope",
                "gm_pitch_curve",
            ],
            operations: &["gm_instrument"],
            project: include_str!("../../../examples/authoring/gm_synth_bass_pitch_curve.json"),
        },
        Example {
            id: "formant-vowel-pitch-curves",
            name: "Five Formant Vowel Pitch Curves",
            summary: "Five sequential Japanese vowel Source Presets with independent NoteField F0 bends and unchanged formants.",
            features: &[
                "sequence",
                "pitch_curve",
                "voice_envelope",
                "formant_vowel_pitch_curve",
            ],
            operations: &["source_preset"],
            project: include_str!("../../../examples/authoring/formant_vowel_pitch_curves.json"),
        },
        Example {
            id: "ipa-vowel-catalog",
            name: "IPA Vowel Catalog Comparison",
            summary: "Six static IPA vowel presets rendered at the same F0, with named mono outputs and a stereo comparison mix.",
            features: &[
                "source_preset",
                "ipa_vowel_catalog",
                "formant_synth",
                "pitch_curve",
            ],
            operations: &["source_preset", "mix_matrix"],
            project: include_str!("../../../examples/authoring/ipa_vowel_catalog_comparison.json"),
        },
        Example {
            id: "configurable-formant-synth",
            name: "Configurable FormantSynth",
            summary: "An authored three-formant resonator bank transitioning between vowel-like configurations.",
            features: &["formant_synth", "formant_keyframes", "formant_transition"],
            operations: &["formant_synth"],
            project: include_str!("../../../examples/authoring/configurable_formant_synth.json"),
        },
        Example {
            id: "formant-synth-pitch-curve-voice",
            name: "FormantSynth with Note Pitch Curve",
            summary: "A NoteField-bound FormantSynth combines frame-keyframed resonator changes with a gate-relative F0 curve and Voice Release.",
            features: &[
                "formant_synth",
                "pitch_curve",
                "voice_envelope",
                "formant_transition",
            ],
            operations: &["formant_synth"],
            project: include_str!(
                "../../../examples/authoring/formant_synth_pitch_curve_voice.json"
            ),
        },
        Example {
            id: "formant-synth-note-formant-curves",
            name: "FormantSynth Note Formant Curves",
            summary: "One FormantSynth Voice Graph sings several Notes with independent Gate-relative vowel transitions.",
            features: &[
                "formant_synth",
                "per_note_formant_curve",
                "pitch_curve",
                "voice_envelope",
            ],
            operations: &["formant_synth"],
            project: include_str!(
                "../../../examples/authoring/formant_synth_note_formant_curves.json"
            ),
        },
        Example {
            id: "ipa-diphthong-formant-curves",
            name: "IPA-reference Diphthong Formant Curves",
            summary: "One FormantSynth Voice Graph performs five sequential, Gate-relative vowel transitions; the first Note also includes a Pitch Curve.",
            features: &[
                "ipa_vowel_catalog",
                "per_note_formant_curve",
                "pitch_curve",
                "voice_envelope",
            ],
            operations: &["formant_synth"],
            project: include_str!("../../../examples/authoring/ipa_diphthong_formant_curves.json"),
        },
        Example {
            id: "ipa-vocalise-formant-arrangement",
            name: "Vocalise: Five Vowel Journeys",
            summary: "An original short vocalise combines static IPA vowel targets, five Gate-relative transitions, Note Pitch/Amplitude Curves, piano chords, and a padded Stereo FDN Chamber.",
            features: &[
                "ipa_vowel_catalog",
                "per_note_formant_curve",
                "pitch_curve",
                "per_note_amplitude_curve",
                "voice_envelope",
                "stereo_fdn_reverb",
                "audio_pad",
            ],
            operations: &[
                "formant_synth",
                "gm_instrument",
                "mix_matrix",
                "audio_pad",
                "effect_preset",
            ],
            project: include_str!(
                "../../../examples/authoring/ipa_vocalise_formant_arrangement.json"
            ),
        },
        Example {
            id: "per-note-amplitude-curve",
            name: "Per-note Amplitude Curves",
            summary: "Gate-relative crescendo and diminuendo curves on GM, FormantSynth, and an un-enveloped Sine Voice, with stereo Pan and Pitch/Formant Curve combinations.",
            features: &[
                "per_note_amplitude_curve",
                "voice_envelope",
                "pitch_curve",
                "per_note_formant_curve",
                "per_note_pan",
            ],
            operations: &["gm_instrument", "formant_synth", "sine", "mix_matrix"],
            project: include_str!("../../../examples/authoring/per_note_amplitude_curve.json"),
        },
        Example {
            id: "effects",
            name: "Effects",
            summary: "Sequence composition with Project-level effects.",
            features: &["effects", "sequence_composition"],
            operations: &["gm_percussion", "biquad", "compressor", "limiter"],
            project: include_str!("../../../examples/early_cli/mp2a_effects_project.json"),
        },
        Example {
            id: "tempo",
            name: "Tempo map",
            summary: "A melody with a piecewise-constant tempo change.",
            features: &["tempo_map", "rational_beat_position"],
            operations: &["sine"],
            project: include_str!("../../../examples/early_cli/tempo_map_discovery_project.json"),
        },
        Example {
            id: "afterglow",
            name: "Afterglow",
            summary: "The AI0 16-bar jazz authoring trial; self-contained.",
            features: &["sequence", "repeat", "gm_percussion", "effects"],
            operations: &["gm_instrument", "gm_percussion", "mix_matrix", "reverb"],
            project: include_str!("../../../examples/ai0_trial/ai0_jazz_16bars.json"),
        },
    ]
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|value| value == "--help" || value == "-h") {
        println!(
            "Discover complete, embedded Project examples.\nUsage: functone examples list [--json]\n       functone examples show EXAMPLE-ID\n`show` writes Project JSON to stdout; redirect to a new file."
        );
        return Ok(());
    }
    match args.get(1).map(String::as_str) {
        Some("list") => {
            let json = args.get(2).is_some_and(|value| value == "--json");
            if args.len() > if json { 3 } else { 2 }
                || args.iter().skip(2).any(|value| value != "--json")
            {
                return Err("usage: functone examples list [--json]".into());
            }
            let examples = catalog();
            if json {
                let items = examples
                    .iter()
                    .map(metadata_json)
                    .collect::<Vec<_>>()
                    .join(",");
                println!("[{}]", items);
            } else {
                for example in &examples {
                    println!("{:14} {} — {}", example.id, example.name, example.summary);
                }
                println!(
                    "{} embedded complete Projects; no external assets.",
                    examples.len()
                );
            }
            Ok(())
        }
        Some("show") if args.len() == 3 => {
            let example = catalog()
                .into_iter()
                .find(|example| example.id == args[2])
                .ok_or_else(|| {
                    format!(
                        "unknown Example `{}`; use `functone examples list`",
                        args[2]
                    )
                })?;
            print!("{}", example.project);
            if !example.project.ends_with('\n') {
                println!();
            }
            Ok(())
        }
        _ => Err("usage: functone examples <list [--json]|show EXAMPLE-ID>".into()),
    }
}

fn metadata_json(example: &Example) -> String {
    let features = example
        .features
        .iter()
        .map(|item| crate::main_json_string(item))
        .collect::<Vec<_>>()
        .join(",");
    let operations = example
        .operations
        .iter()
        .map(|item| crate::main_json_string(item))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"id\":{},\"name\":{},\"summary\":{},\"features\":[{}],\"operations\":[{}],\"external_assets\":false,\"project_bytes\":{},\"recommended_profile\":\"standard\",\"graph\":\"main\",\"output\":\"audio\"}}",
        crate::main_json_string(example.id),
        crate::main_json_string(example.name),
        crate::main_json_string(example.summary),
        features,
        operations,
        example.project.len()
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn example_ids_are_unique_and_projects_are_embedded() {
        let examples = super::catalog();
        let mut ids = examples
            .iter()
            .map(|example| example.id)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), examples.len());
        assert_eq!(examples.len(), 28);
        let pitch_curve = examples
            .iter()
            .find(|example| example.id == "sine-pitch-curve")
            .expect("Sine Pitch Curve example is discoverable");
        assert!(pitch_curve.features.contains(&"pitch_curve"));
        let oscillator_pitch_curves = examples
            .iter()
            .find(|example| example.id == "oscillator-pitch-curves")
            .expect("four-waveform Oscillator Pitch Curve example is discoverable");
        assert!(oscillator_pitch_curves.features.contains(&"pitch_curve"));
        assert!(oscillator_pitch_curves.operations.contains(&"oscillator"));
        let harmonic_stack_pitch_curve = examples
            .iter()
            .find(|example| example.id == "harmonic-stack-pitch-curve")
            .expect("HarmonicStack Pitch Curve example is discoverable");
        assert!(harmonic_stack_pitch_curve.features.contains(&"pitch_curve"));
        assert!(
            harmonic_stack_pitch_curve
                .operations
                .contains(&"harmonic_stack")
        );
        let gm_synth_bass_pitch_curve = examples
            .iter()
            .find(|example| example.id == "gm-synth-bass-pitch-curve")
            .expect("GM Synth Bass 1 Pitch Curve example is discoverable");
        assert!(
            gm_synth_bass_pitch_curve
                .features
                .contains(&"gm_pitch_curve")
        );
        assert!(
            gm_synth_bass_pitch_curve
                .operations
                .contains(&"gm_instrument")
        );
        let formant_vowel_pitch_curves = examples
            .iter()
            .find(|example| example.id == "formant-vowel-pitch-curves")
            .expect("Formant Vowel Pitch Curves example is discoverable");
        assert!(
            formant_vowel_pitch_curves
                .features
                .contains(&"formant_vowel_pitch_curve")
        );
        let configurable_formant = examples
            .iter()
            .find(|example| example.id == "configurable-formant-synth")
            .expect("Configurable FormantSynth example is discoverable");
        assert!(configurable_formant.features.contains(&"formant_synth"));
        assert!(configurable_formant.operations.contains(&"formant_synth"));
        let formant_curve_voice = examples
            .iter()
            .find(|example| example.id == "formant-synth-pitch-curve-voice")
            .expect("FormantSynth Pitch Curve Voice example is discoverable");
        assert!(formant_curve_voice.features.contains(&"pitch_curve"));
        assert!(formant_curve_voice.operations.contains(&"formant_synth"));
        let note_formant_curves = examples
            .iter()
            .find(|example| example.id == "formant-synth-note-formant-curves")
            .expect("per-note Formant Curve example is discoverable");
        assert!(
            note_formant_curves
                .features
                .contains(&"per_note_formant_curve")
        );
        assert!(note_formant_curves.operations.contains(&"formant_synth"));
        let diphthongs = examples
            .iter()
            .find(|example| example.id == "ipa-diphthong-formant-curves")
            .expect("IPA transition example is discoverable");
        assert!(diphthongs.features.contains(&"per_note_formant_curve"));
        assert!(diphthongs.features.contains(&"pitch_curve"));
        assert_eq!(diphthongs.operations, &["formant_synth"]);
        let vocalise = examples
            .iter()
            .find(|example| example.id == "ipa-vocalise-formant-arrangement")
            .expect("musical IPA vocalise example is discoverable");
        assert!(vocalise.features.contains(&"ipa_vowel_catalog"));
        assert!(vocalise.features.contains(&"per_note_amplitude_curve"));
        assert!(vocalise.operations.contains(&"effect_preset"));
        let amplitude_curve = examples
            .iter()
            .find(|example| example.id == "per-note-amplitude-curve")
            .expect("per-note Amplitude Curve example is discoverable");
        assert!(
            amplitude_curve
                .features
                .contains(&"per_note_amplitude_curve")
        );
        assert!(amplitude_curve.operations.contains(&"gm_instrument"));
        let ipa_vowels = examples
            .iter()
            .find(|example| example.id == "ipa-vowel-catalog")
            .expect("IPA Vowel catalog example is discoverable");
        assert!(ipa_vowels.features.contains(&"ipa_vowel_catalog"));
        assert!(ipa_vowels.operations.contains(&"source_preset"));
        assert!(ipa_vowels.project.contains("ipa_vowel_schwa"));
        assert!(
            formant_vowel_pitch_curves
                .operations
                .contains(&"source_preset")
        );
        assert!(examples.iter().all(|example| !example.project.is_empty()));
    }
}
