//! Early fixed-tempo Sequence rendering through per-Note Voice Graphs.

use functone_core::{
    FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate, encode_wav,
};
use functone_dsp::{
    AudioGraph, AudioOp, ControlPoint, ControlSignal, Envelope, GraphError, Interpolation,
    Reproducibility, SineSpec, control_gain, mix,
};
use functone_project::{
    FiniteF64, JsonLimits,
    model::{
        GraphDefinition, LiteralValue, NodeDefinition, NodeId, NodeOutputRef, NoteField,
        ParameterId, Pitch as ProjectPitch, PrimitiveInputBinding, SignalBinding, StaticBinding,
        TypedLiteral,
    },
    reader::{EarlySequenceEnvelope, read_early_sequence_project},
};
use functone_seq::{
    BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational, RenderedVoice,
    TempoMap, Tuning,
};

/// CLI render-size cap, shared with the earlier Graph path's mono output cap.
const MAX_SEQUENCE_FRAMES: u64 = 8_000_000;
/// Bound temporary per-Voice buffers retained by `NoteSequence::render_with`.
const MAX_SEQUENCE_VOICE_FRAMES: u64 = 16_000_000;
/// Bound simultaneous Sine voices while retaining useful chord support.
const MAX_SEQUENCE_POLYPHONY: usize = 64;

pub(crate) fn render_project(
    input: &[u8],
    graph_name: &str,
    output_name: &str,
) -> Result<Vec<u8>, String> {
    let project = read_early_sequence_project(input, JsonLimits::default())
        .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
    if project.graph_id.as_str() != graph_name {
        return Err(format!(
            "selected Graph `{graph_name}` is unsupported; this Project renders Graph `{}`",
            project.graph_id
        ));
    }
    if project.output_id.as_str() != output_name {
        return Err(format!(
            "selected Output `{output_name}` is unsupported; this Project renders Output `{}`",
            project.output_id
        ));
    }
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let tuning = lower_tuning(&project.tuning)?;
    let tempo = TempoMap::new(
        rate,
        Bpm::new(project.tempo_map.base_bpm)
            .map_err(|error| format!("invalid Tempo Map: {error:?}"))?,
        Vec::new(),
    )
    .map_err(|error| format!("invalid Tempo Map: {error:?}"))?;
    let sequence = lower_sequence(&project.sequence.notes, project.amplitude_scale.get())?;
    let logical_frames = tempo
        .frames_between(
            BeatPosition::zero(),
            BeatPosition::new(project.sequence.length),
        )
        .map_err(|error| format!("Sequence length conversion failed: {error:?}"))?
        .get();
    if logical_frames > MAX_SEQUENCE_FRAMES {
        return Err(format!(
            "Sequence exceeds the Early CLI limit of {MAX_SEQUENCE_FRAMES} output frames"
        ));
    }

    let plans = sequence
        .plan(&tempo, &tuning)
        .map_err(|error| format!("Sequence planning failed: {error:?}"))?;
    preflight(&plans, project.envelope, project.voice_graph.nodes.len())?;
    let rendered = sequence
        .render_with(&tempo, &tuning, 1, |plan| {
            if !plan.frequency_hz.is_finite()
                || plan.frequency_hz <= 0.0
                || plan.frequency_hz >= f64::from(rate.get()) / 2.0
            {
                return Err(format!(
                    "resolved Note frequency {} Hz is outside the supported range",
                    plan.frequency_hz
                ));
            }
            let gate_frames = plan.gate_duration_frames().get();
            if gate_frames == 0 {
                return Err("Note Gate rounds to zero sample frames at this tempo".to_owned());
            }
            let voice_frames = gate_frames
                .checked_add(project.envelope.map_or(0, |value| value.release_frames))
                .and_then(|frames| frames.checked_add(u64::from(project.envelope.is_some())))
                .ok_or_else(|| "Voice envelope frame count overflow".to_owned())?;
            let audio = render_voice_graph(
                &project.voice_graph,
                &project.voice_arguments,
                project.voice_output_id.as_str(),
                &plan,
                rate,
                gate_frames,
                voice_frames,
                project.envelope,
            )?;
            let audio_start = audio.start();
            let audio = if let Some(envelope) = project.envelope {
                let gate_end = i64::try_from(gate_frames)
                    .map_err(|_| "Voice Gate exceeds the frame coordinate range".to_owned())?;
                let attack_end = i64::try_from(envelope.attack_frames)
                    .map_err(|_| "Envelope Attack exceeds the frame coordinate range".to_owned())?;
                let release_end = gate_end
                    .checked_add(i64::try_from(envelope.release_frames).map_err(|_| {
                        "Envelope Release exceeds the frame coordinate range".to_owned()
                    })?)
                    .ok_or_else(|| "Envelope Release frame position overflow".to_owned())?;
                let mut points = vec![ControlPoint {
                    position: FramePosition::new(0),
                    value: 0.0,
                    interpolation: Interpolation::Linear,
                }];
                points.push(ControlPoint {
                    position: FramePosition::new(attack_end),
                    value: 1.0,
                    interpolation: Interpolation::Linear,
                });
                if attack_end < gate_end {
                    points.push(ControlPoint {
                        position: FramePosition::new(gate_end),
                        value: 1.0,
                        interpolation: Interpolation::Linear,
                    });
                }
                points.push(ControlPoint {
                    position: FramePosition::new(release_end),
                    value: 0.0,
                    interpolation: Interpolation::Linear,
                });
                let curve = Envelope::new(points)
                    .map_err(|error| format!("could not construct Note Envelope: {error:?}"))?;
                let control = ControlSignal::curve(curve);
                control_gain(audio.buffer(), audio.start(), &control)
                    .map_err(|error| format!("Note Envelope application failed: {error:?}"))?
            } else {
                audio.buffer().clone()
            };
            Ok::<_, String>(RenderedVoice {
                audio: PositionedAudio::new(audio_start, audio)
                    .ok_or_else(|| "Voice Graph exceeds the frame coordinate range".to_owned())?,
                reproducibility: Reproducibility::Pure,
            })
        })
        .map_err(|error| format!("Sequence render failed: {error:?}"))?;

    let logical_frames = usize::try_from(logical_frames)
        .map_err(|_| "Sequence length exceeds the supported host range".to_owned())?;
    let logical_silence = PositionedAudio::new(
        FramePosition::new(0),
        functone_core::AudioBuffer::silence(1, logical_frames)
            .map_err(|error| format!("could not allocate Sequence extent: {error:?}"))?,
    )
    .ok_or_else(|| "Sequence extent exceeds the frame coordinate range".to_owned())?;
    let padded = mix(
        &[rendered.audio, logical_silence],
        &[vec![Sample::ONE, Sample::ONE]],
    )
    .map_err(|error| format!("Sequence extent mix failed: {error:?}"))?;
    if padded.start() != FramePosition::new(0) {
        return Err("early Sequence output must begin at frame zero".into());
    }
    if padded.buffer().frame_count() as u64 > MAX_SEQUENCE_FRAMES {
        return Err(format!(
            "rendered Sequence exceeds the Early CLI limit of {MAX_SEQUENCE_FRAMES} output frames"
        ));
    }
    encode_wav(padded.buffer(), rate, PcmFormat::Pcm24)
        .map_err(|error| format!("WAV encoding failed: {error:?}"))
}

struct LoweredVoiceNode {
    project_id: NodeId,
    runtime_id: u32,
    operation: AudioOp,
    inputs: Vec<NodeOutputRef>,
}

#[allow(clippy::too_many_arguments)]
fn render_voice_graph(
    definition: &GraphDefinition,
    arguments: &std::collections::BTreeMap<ParameterId, StaticBinding>,
    output_id: &str,
    plan: &functone_seq::ScheduledNote,
    rate: SampleRate,
    gate_frames: u64,
    voice_frames: u64,
    envelope: Option<EarlySequenceEnvelope>,
) -> Result<std::sync::Arc<functone_core::PositionedAudio>, String> {
    if definition.nodes.is_empty() || definition.nodes.len() > 256 {
        return Err("Voice Graph must contain between 1 and 256 Nodes".into());
    }
    let mut values = std::collections::BTreeMap::new();
    for (id, binding) in arguments {
        values.insert(id.clone(), resolve_note_binding(binding, plan)?);
    }
    let mut lowered = Vec::with_capacity(definition.nodes.len());
    for (index, (project_id, node)) in definition.nodes.iter().enumerate() {
        let NodeDefinition::Primitive(node) = node else {
            return Err(format!(
                "Voice Node `{project_id}` is not a supported Primitive"
            ));
        };
        let runtime_id = u32::try_from(index)
            .map_err(|_| "Voice Graph has too many Runtime Nodes".to_owned())?;
        let (operation, inputs) = match node.operation.as_str() {
            "sine" => {
                if !node.inputs.is_empty() {
                    return Err(format!("Sine Node `{project_id}` cannot have inputs"));
                }
                for key in node.parameters.keys() {
                    if !matches!(
                        key.as_str(),
                        "frequency_hz" | "amplitude" | "frames" | "phase_cycles"
                    ) {
                        return Err(format!("unsupported Sine Parameter `{key}`"));
                    }
                }
                let frequency_hz = voice_f64(node, "frequency_hz", &values, plan)?
                    .ok_or_else(|| format!("Sine Node `{project_id}` is missing frequency_hz"))?;
                if !frequency_hz.is_finite()
                    || frequency_hz <= 0.0
                    || frequency_hz >= f64::from(rate.get()) / 2.0
                {
                    return Err(format!(
                        "Sine Node `{project_id}` frequency is outside (0, Nyquist)"
                    ));
                }
                let mut frames = voice_frames_parameter(node, &values, plan)?
                    .ok_or_else(|| format!("Sine Node `{project_id}` is missing frames"))?;
                if envelope.is_some()
                    && frames == gate_frames
                    && sine_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "Sine Node `{project_id}` renders {frames} frames; this Voice requires {voice_frames}"
                    ));
                }
                let amplitude = voice_f64(node, "amplitude", &values, plan)?.unwrap_or(1.0);
                let amplitude = checked_sample(amplitude, &format!("{project_id}.amplitude"))?;
                let phase_cycles = voice_f64(node, "phase_cycles", &values, plan)?.unwrap_or(0.0);
                if !phase_cycles.is_finite() {
                    return Err(format!(
                        "Sine Node `{project_id}` phase_cycles must be finite"
                    ));
                }
                (
                    AudioOp::Sine(SineSpec {
                        frequency_hz,
                        amplitude,
                        frames: FrameCount::new(frames),
                        sample_rate: rate,
                        phase_cycles,
                    }),
                    Vec::new(),
                )
            }
            "gain" => {
                if node.parameters.keys().any(|key| key.as_str() != "gain") {
                    return Err(format!(
                        "Gain Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let gain = voice_f64(node, "gain", &values, plan)?.unwrap_or(1.0);
                let gain = checked_sample(gain, &format!("{project_id}.gain"))?;
                (AudioOp::Gain(gain), voice_single_input(node, "Gain")?)
            }
            "mix_matrix" => {
                if node.parameters.keys().any(|key| key.as_str() != "matrix") {
                    return Err(format!(
                        "Mix Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let matrix = voice_matrix(node)?;
                let inputs = voice_multiple_input(node)?;
                if matrix.len() != 1 || matrix[0].len() != inputs.len() {
                    return Err(format!(
                        "Mix Matrix at Node `{project_id}` must be one mono row with one coefficient per bound input"
                    ));
                }
                (AudioOp::Mix { matrix }, inputs)
            }
            operation => return Err(format!("unsupported Voice Operation `{operation}`")),
        };
        lowered.push(LoweredVoiceNode {
            project_id: project_id.clone(),
            runtime_id,
            operation,
            inputs,
        });
    }

    let mut runtime = AudioGraph::default();
    let ids = lowered
        .iter()
        .map(|node| (node.project_id.clone(), node.runtime_id))
        .collect::<std::collections::BTreeMap<_, _>>();
    for node in &lowered {
        runtime
            .add_node(
                node.runtime_id,
                node.operation.clone(),
                node.inputs.len(),
                1,
            )
            .map_err(|error| {
                format!(
                    "could not construct Voice Node `{}`: {error:?}",
                    node.project_id
                )
            })?;
    }
    let mut connections = 0_usize;
    for node in &lowered {
        for (input_index, source) in node.inputs.iter().enumerate() {
            if source.port.as_str() != "audio" || !ids.contains_key(&source.node) {
                return Err(format!(
                    "Voice binding at Node `{}` references missing or unsupported output {}:{}",
                    node.project_id, source.node, source.port
                ));
            }
            connections = connections
                .checked_add(1)
                .ok_or("Voice Graph connection count overflow")?;
            if connections > 256 {
                return Err("Voice Graph exceeds the 256 connection limit".into());
            }
            runtime
                .connect(
                    ids[&source.node],
                    0,
                    node.runtime_id,
                    u32::try_from(input_index)
                        .map_err(|_| "Voice Node input count exceeds u32".to_owned())?,
                )
                .map_err(|error| match error {
                    GraphError::Cycle => {
                        format!("Voice Graph contains a cycle at Node `{}`", node.project_id)
                    }
                    GraphError::TypeMismatch => format!(
                        "Voice Graph Port type mismatch at Node `{}`",
                        node.project_id
                    ),
                    GraphError::UnknownNode => {
                        format!("Voice Node `{}` references a missing Node", node.project_id)
                    }
                    other => format!(
                        "invalid Voice Graph connection at Node `{}`: {other:?}",
                        node.project_id
                    ),
                })?;
        }
    }
    let output = definition
        .outputs
        .get(output_id)
        .ok_or_else(|| format!("Voice Graph has no Output `{output_id}`"))?;
    let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
        return Err(format!(
            "Voice Output `{output_id}` must use a node_output source"
        ));
    };
    let source_id = *ids
        .get(&source.node)
        .ok_or_else(|| format!("Voice Output references missing Node `{}`", source.node))?;
    let audio = runtime
        .render((source_id, 0))
        .map_err(|error| format!("Voice Graph render failed: {error:?}"))?;
    if audio.buffer().frame_count() as u64 != voice_frames {
        return Err(format!(
            "Voice Graph output has {} frames; expected {voice_frames}",
            audio.buffer().frame_count()
        ));
    }
    Ok(audio)
}

fn resolve_note_binding(
    binding: &StaticBinding,
    plan: &functone_seq::ScheduledNote,
) -> Result<TypedLiteral, String> {
    match binding {
        StaticBinding::Literal(LiteralValue::Typed(value)) => Ok(value.clone()),
        StaticBinding::Literal(LiteralValue::Raw(_)) => {
            Err("Voice Argument cannot use a raw literal".into())
        }
        StaticBinding::Parameter(id) => Err(format!(
            "Voice Argument cannot resolve parent Parameter `{id}` in this early subset"
        )),
        StaticBinding::NoteField(field) => note_field_value(*field, plan),
    }
}

fn note_field_value(
    field: NoteField,
    plan: &functone_seq::ScheduledNote,
) -> Result<TypedLiteral, String> {
    match field {
        NoteField::FrequencyHz => finite_f64(plan.frequency_hz, "Note frequency"),
        NoteField::Amplitude => finite_f64(plan.amplitude, "Note amplitude"),
        NoteField::DurationFrames => {
            Ok(TypedLiteral::FrameCount(plan.note_duration_frames().get()))
        }
        NoteField::GateFrames => Ok(TypedLiteral::FrameCount(plan.gate_duration_frames().get())),
        NoteField::StartFrame => Ok(TypedLiteral::FramePosition(plan.start_frame.get())),
    }
}

fn finite_f64(value: f64, label: &str) -> Result<TypedLiteral, String> {
    FiniteF64::new(value)
        .map(TypedLiteral::F64)
        .map_err(|_| format!("{label} is not finite"))
}

fn voice_value<'a>(
    node: &'a functone_project::model::PrimitiveNodeDefinition,
    name: &str,
    values: &'a std::collections::BTreeMap<ParameterId, TypedLiteral>,
    plan: &'a functone_seq::ScheduledNote,
) -> Result<Option<TypedLiteral>, String> {
    let Some(binding) = node.parameters.get(name) else {
        return Ok(None);
    };
    let value = match binding {
        StaticBinding::Literal(LiteralValue::Typed(value)) => value.clone(),
        StaticBinding::Literal(LiteralValue::Raw(_)) => {
            return Err(format!("Voice Parameter `{name}` must be typed"));
        }
        StaticBinding::Parameter(id) => values.get(id).cloned().ok_or_else(|| {
            format!("Voice Parameter `{name}` references an unresolved Graph Parameter `{id}`")
        })?,
        StaticBinding::NoteField(field) => note_field_value(*field, plan)?,
    };
    Ok(Some(value))
}

fn voice_f64(
    node: &functone_project::model::PrimitiveNodeDefinition,
    name: &str,
    values: &std::collections::BTreeMap<ParameterId, TypedLiteral>,
    plan: &functone_seq::ScheduledNote,
) -> Result<Option<f64>, String> {
    match voice_value(node, name, values, plan)? {
        Some(TypedLiteral::F64(value)) => Ok(Some(value.get())),
        Some(_) => Err(format!("Voice Parameter `{name}` must resolve to f64")),
        None => Ok(None),
    }
}

fn voice_frames_parameter(
    node: &functone_project::model::PrimitiveNodeDefinition,
    values: &std::collections::BTreeMap<ParameterId, TypedLiteral>,
    plan: &functone_seq::ScheduledNote,
) -> Result<Option<u64>, String> {
    match voice_value(node, "frames", values, plan)? {
        Some(TypedLiteral::FrameCount(value)) => Ok(Some(value)),
        Some(_) => Err("Voice Sine `frames` must resolve to frame_count".into()),
        None => Ok(None),
    }
}

fn sine_frames_follow_gate(
    node: &functone_project::model::PrimitiveNodeDefinition,
    arguments: &std::collections::BTreeMap<ParameterId, StaticBinding>,
) -> bool {
    match node.parameters.get("frames") {
        Some(StaticBinding::NoteField(NoteField::GateFrames)) => true,
        Some(StaticBinding::Parameter(id)) => {
            arguments.get(id) == Some(&StaticBinding::NoteField(NoteField::GateFrames))
        }
        _ => false,
    }
}

fn voice_single_input(
    node: &functone_project::model::PrimitiveNodeDefinition,
    operation: &str,
) -> Result<Vec<NodeOutputRef>, String> {
    if node.inputs.len() != 1 || !node.inputs.contains_key("audio") {
        return Err(format!("{operation} requires exactly one `audio` input"));
    }
    match &node.inputs["audio"] {
        PrimitiveInputBinding::Single(SignalBinding::NodeOutput(reference)) => {
            Ok(vec![reference.clone()])
        }
        _ => Err(format!(
            "{operation} `audio` input must be a single node_output binding"
        )),
    }
}

fn voice_multiple_input(
    node: &functone_project::model::PrimitiveNodeDefinition,
) -> Result<Vec<NodeOutputRef>, String> {
    if node.inputs.len() != 1 || !node.inputs.contains_key("audio") {
        return Err("Mix requires one `audio` Multiple binding".into());
    }
    match &node.inputs["audio"] {
        PrimitiveInputBinding::Multiple(values) => values
            .iter()
            .map(|binding| match binding {
                SignalBinding::NodeOutput(reference) => Ok(reference.clone()),
                _ => Err("Mix inputs must be node_output bindings".into()),
            })
            .collect(),
        _ => Err("Mix `audio` input must use Multiple binding form".into()),
    }
}

fn voice_matrix(
    node: &functone_project::model::PrimitiveNodeDefinition,
) -> Result<Vec<Vec<Sample>>, String> {
    let Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Array(rows)))) =
        node.parameters.get("matrix")
    else {
        return Err("Mix matrix must be a literal array".into());
    };
    rows.iter()
        .enumerate()
        .map(|(row_index, row)| {
            let TypedLiteral::Array(columns) = row else {
                return Err(format!("Mix row {row_index} must be an array"));
            };
            columns
                .iter()
                .enumerate()
                .map(|(column_index, value)| match value {
                    TypedLiteral::F64(value) => {
                        checked_sample(value.get(), &format!("matrix[{row_index}][{column_index}]"))
                    }
                    _ => Err(format!(
                        "Mix coefficient [{row_index}][{column_index}] must be f64"
                    )),
                })
                .collect()
        })
        .collect()
}

fn checked_sample(value: f64, path: &str) -> Result<Sample, String> {
    let scaled = value * functone_core::Q28_SCALE as f64;
    let rounded = scaled.round_ties_even();
    if !value.is_finite()
        || !scaled.is_finite()
        || rounded < i32::MIN as f64
        || rounded > i32::MAX as f64
    {
        return Err(format!("{path} is outside the representable Q4.28 range"));
    }
    Sample::from_f64(value).ok_or_else(|| format!("{path} must be finite"))
}

fn lower_tuning(definition: &functone_project::model::TuningDefinition) -> Result<Tuning, String> {
    let divisions = match definition.scale {
        functone_project::model::TuningScale::EqualDivisions { divisions: 12 } => 12,
        _ => return Err("only twelve-division equal temperament is supported".into()),
    };
    if definition.period_ratio
        != functone_project::model::Ratio::Rational(
            Rational::new(2, 1).map_err(|error| format!("invalid octave Ratio: {error}"))?,
        )
    {
        return Err("the early Sequence renderer requires an octave Tuning period".into());
    }
    Tuning::equal_divisions(
        definition.reference_hz.get(),
        definition.reference_degree,
        2.0,
        divisions,
    )
    .map_err(|error| format!("Tuning conversion failed: {error:?}"))
}

fn lower_sequence(
    authored: &[functone_project::model::NoteEvent],
    amplitude_scale: f64,
) -> Result<NoteSequence, String> {
    if !amplitude_scale.is_finite() {
        return Err("Sequence Renderer amplitude_scale must be finite".into());
    }
    let events = authored
        .iter()
        .map(|note| {
            let pitch = match note.pitch {
                ProjectPitch::Degree(degree) => Pitch::ScaleDegree(degree),
                ProjectPitch::Hertz(hertz) => Pitch::Hertz(hertz.get()),
            };
            let amplitude = note.amplitude.get() * amplitude_scale;
            if !amplitude.is_finite() {
                return Err(format!(
                    "Note `{}` amplitude overflows after Renderer scaling",
                    note.id
                ));
            }
            NoteEvent::new(
                BeatPosition::new(note.start),
                BeatDuration::new(note.duration).map_err(|error| {
                    format!("Note `{}` duration is invalid: {error:?}", note.id)
                })?,
                BeatDuration::new(note.gate)
                    .map_err(|error| format!("Note `{}` gate is invalid: {error:?}", note.id))?,
                pitch,
                amplitude,
            )
            .map_err(|error| format!("Note `{}` is invalid: {error:?}", note.id))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(NoteSequence::new(events))
}

fn preflight(
    plans: &[functone_seq::ScheduledNote],
    envelope: Option<EarlySequenceEnvelope>,
    voice_node_count: usize,
) -> Result<(), String> {
    if plans.is_empty() {
        return Err("Sequence has no renderable Notes".into());
    }
    let mut total_voice_frames = 0_u64;
    let mut edges = Vec::with_capacity(plans.len().saturating_mul(2));
    for plan in plans {
        let gate_frames = plan.gate_duration_frames().get();
        let frames = match envelope {
            Some(envelope) => {
                if envelope.attack_frames > gate_frames {
                    return Err("Envelope Attack must not exceed a Note Gate".into());
                }
                gate_frames
                    .checked_add(envelope.release_frames)
                    .and_then(|frames| frames.checked_add(1))
                    .ok_or_else(|| "total Voice frame count overflow".to_owned())?
            }
            None => gate_frames,
        };
        if frames == 0 || frames > MAX_SEQUENCE_FRAMES {
            return Err("a Note Voice has an unsupported rendered frame count".into());
        }
        let gate_end = u64::try_from(plan.gate_end_frame.get())
            .map_err(|_| "a Note has a negative Gate end frame".to_owned())?;
        let voice_end = gate_end
            .checked_add(envelope.map_or(0, |value| value.release_frames))
            .and_then(|end| end.checked_add(u64::from(envelope.is_some())))
            .ok_or_else(|| "Sequence Voice end frame overflow".to_owned())?;
        if voice_end > MAX_SEQUENCE_FRAMES {
            return Err(format!(
                "a Note Voice ends beyond the Early CLI limit of {MAX_SEQUENCE_FRAMES} output frames"
            ));
        }
        let graph_frames = frames
            .checked_mul(
                u64::try_from(voice_node_count)
                    .map_err(|_| "Voice Graph Node count exceeds the supported range".to_owned())?,
            )
            .ok_or_else(|| "total Voice Graph render frames overflow".to_owned())?;
        total_voice_frames = total_voice_frames
            .checked_add(graph_frames)
            .ok_or_else(|| "total Sequence voice frames overflow".to_owned())?;
        if total_voice_frames > MAX_SEQUENCE_VOICE_FRAMES {
            return Err(format!(
                "Sequence exceeds the Early CLI limit of {MAX_SEQUENCE_VOICE_FRAMES} cumulative Voice Graph node-frames"
            ));
        }
        edges.push((plan.start_frame.get(), 1_i8));
        let voice_end = plan
            .gate_end_frame
            .get()
            .checked_add(
                i64::try_from(envelope.map_or(0, |value| value.release_frames)).map_err(|_| {
                    "Envelope Release exceeds the frame coordinate range".to_owned()
                })?,
            )
            .and_then(|end| end.checked_add(i64::from(envelope.is_some())))
            .ok_or_else(|| "Sequence Voice end frame overflow".to_owned())?;
        edges.push((voice_end, -1_i8));
    }
    edges.sort_unstable();
    let mut active = 0_usize;
    let mut peak = 0_usize;
    for (_, change) in edges {
        if change < 0 {
            active = active
                .checked_sub(1)
                .ok_or_else(|| "Sequence Gate intervals are inconsistent".to_owned())?;
        } else {
            active = active
                .checked_add(1)
                .ok_or_else(|| "Sequence polyphony count overflow".to_owned())?;
            peak = peak.max(active);
            if peak > MAX_SEQUENCE_POLYPHONY {
                return Err(format!(
                    "Sequence exceeds the Early CLI limit of {MAX_SEQUENCE_POLYPHONY} simultaneous Notes"
                ));
            }
        }
    }
    Ok(())
}
