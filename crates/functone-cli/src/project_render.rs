use crate::resource_limits::ResourceLimits;
use functone_core::{FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate};
use functone_dsp::{
    AudioGraph, AudioOp, AutoPanSpec, AutoWahSpec, BiquadKind, BiquadSpec, CompressorSpec,
    ControlSignal, DelaySpec, DistortionSpec, FdnReverbSpec, Formant, FormantKeyframe,
    FormantSynthSpec, GraphError, GuitarAmpKind, GuitarAmpSpec, GuitarCabinetSpec,
    HarmonicStackSpec, Knee, LfoWahSpec, LimiterSpec, ModulatedDelaySpec, OscillatorSpec,
    OscillatorWaveform, ReverbSpec, SineSpec, StereoChorusSpec,
    StereoFdnReverbEarlyReflectionsSpec, StereoFdnReverbSpec, TremoloSpec, WahSpec,
    WahSweepDirection, WaveshaperKind, WaveshaperSpec, oscillator_duty_threshold,
    oscillator_phase_increment,
    presets::{
        ALL_EFFECT_PRESETS, ALL_SOURCE_PRESETS,
        gm::{ALL_GM_PRESETS, GmPercussionId},
    },
};
use functone_project::{
    JsonLimits,
    model::{
        BuiltinValue, CompressorKnee, ControlCurve, ControlDefinition, GraphId, LiteralValue,
        NodeDefinition, NodeId, NodeOutputRef, OutputPortId, PortType, PrimitiveInputBinding,
        PrimitiveNodeDefinition, SignalBinding, StaticBinding, TypedLiteral,
    },
    reader::{
        MAX_EARLY_GRAPH_NODES, read_early_graph_project, read_early_sequence_composition_project,
    },
};
use std::collections::BTreeMap;
use std::io::Read;

/// Temporary E1 safety limit. The first slice bounds render allocation to
/// roughly 56 MiB for its mono Q4.28 buffer plus PCM24 output at 8M frames.
#[cfg(test)]
const MAX_EARLY_SINE_FRAMES: u64 = 8_000_000;
/// Temporary limit bounding Runtime connection insertion and cycle checks.
pub(crate) const MAX_EARLY_GRAPH_CONNECTIONS: usize = 256;
pub(crate) const MAX_STEM_OUTPUT_CHANNEL_FRAMES: u64 = 64_000_000;

pub(crate) struct RenderFileRequest<'a> {
    pub(crate) input: &'a [u8],
    pub(crate) input_path: &'a str,
    pub(crate) graph_name: &'a str,
    pub(crate) output_name: &'a str,
    pub(crate) wav_path: &'a str,
    pub(crate) limits: &'a ResourceLimits,
    pub(crate) format: PcmFormat,
    pub(crate) prepared_samples: Option<crate::sequence_render::PreparedSamples>,
    pub(crate) range: Option<crate::sequence_render::FrameRange>,
    pub(crate) preview: bool,
    pub(crate) cache_dir: Option<std::path::PathBuf>,
    pub(crate) cache_max_bytes: Option<u64>,
    pub(crate) plugin_authorization: crate::plugin::PluginAuthorization,
}

#[derive(Clone, Debug)]
pub(crate) struct NodeOutputSelection<'a> {
    pub(crate) node_name: &'a str,
    pub(crate) port_name: &'a str,
}

#[derive(Clone, Debug)]
pub(crate) struct NodeOutputSummary {
    pub(crate) operation_id: Option<String>,
    pub(crate) node_kind: &'static str,
    pub(crate) sample_rate: u32,
    pub(crate) channels: usize,
    pub(crate) native_frames: u64,
    pub(crate) start_frame: u64,
    pub(crate) end_frame: u64,
    pub(crate) internal_sample_peak: f64,
    pub(crate) pcm_out_of_range_count: u64,
    pub(crate) resource_usage_json: String,
}

pub(crate) struct NodeOutputsRequest<'a> {
    pub(crate) input: &'a [u8],
    pub(crate) input_path: &'a str,
    pub(crate) graph_name: &'a str,
    pub(crate) output_name: &'a str,
    pub(crate) selections: &'a [(String, String)],
    pub(crate) limits: &'a ResourceLimits,
    pub(crate) format: PcmFormat,
    pub(crate) range: Option<crate::sequence_render::FrameRange>,
    pub(crate) cache_dir: Option<std::path::PathBuf>,
    pub(crate) cache_max_bytes: Option<u64>,
    pub(crate) plugin_authorization: crate::plugin::PluginAuthorization,
}

struct RenderSettings {
    format: PcmFormat,
    prepared_samples: Option<crate::sequence_render::PreparedSamples>,
    range: Option<crate::sequence_render::FrameRange>,
    preview: bool,
    cache_dir: Option<std::path::PathBuf>,
    cache_max_bytes: Option<u64>,
    plugin_authorization: crate::plugin::PluginAuthorization,
}

pub(crate) fn validate_project(
    input: &[u8],
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
) -> Result<crate::sequence_render::PreflightSummary, String> {
    validate_project_selection(input, graph_name, Some(output_name), None, limits)
}

pub(crate) fn validate_node_output_project(
    input: &[u8],
    graph_name: &str,
    node_name: &str,
    port_name: &str,
    limits: &ResourceLimits,
) -> Result<crate::sequence_render::PreflightSummary, String> {
    validate_project_selection(
        input,
        graph_name,
        None,
        Some((node_name, port_name)),
        limits,
    )
}

fn project_has_sequence_renderer(input: &[u8]) -> Result<bool, String> {
    let summary = functone_project::reader::inspect_early_project(input, JsonLimits::default())
        .map_err(|error| format!("cannot inspect Project for Node Output: {error}"))?;
    Ok(summary.sequence_renderer_count > 0)
}

fn validate_project_selection(
    input: &[u8],
    graph_name: &str,
    output_name: Option<&str>,
    node_selection: Option<(&str, &str)>,
    limits: &ResourceLimits,
) -> Result<crate::sequence_render::PreflightSummary, String> {
    let project = read_early_graph_project(input, JsonLimits::default())
        .map_err(|error| format!("cannot read Project: {error}"))?;
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let graph_id: GraphId = graph_name
        .parse()
        .map_err(|error| format!("invalid Graph ID `{graph_name}`: {error}"))?;
    let graph = project
        .graphs
        .get(&graph_id)
        .ok_or_else(|| format!("Graph `{graph_name}` does not exist"))?;
    let target_node = if let Some((node_name, port_name)) = node_selection {
        let node_id: NodeId = node_name
            .parse()
            .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
        let port_id: OutputPortId = port_name
            .parse()
            .map_err(|error| format!("invalid Output Port ID `{port_name}`: {error}"))?;
        let definition = graph
            .nodes
            .get(&node_id)
            .ok_or_else(|| format!("Graph `{graph_name}` has no Node `{node_name}`"))?;
        if !matches!(definition, NodeDefinition::Primitive(_)) {
            return Err(format!(
                "Node `{node_name}` is not supported by the primitive Graph renderer"
            ));
        }
        if port_id.as_str() != "audio" {
            return Err(format!(
                "Node Output Port `{port_name}` is unavailable or not Audio"
            ));
        }
        let _ = port_id;
        node_id
    } else {
        let output_name = output_name.ok_or("Graph Output selection is missing")?;
        let output_id: OutputPortId = output_name
            .parse()
            .map_err(|error| format!("invalid Output ID `{output_name}`: {error}"))?;
        let output = graph
            .outputs
            .get(&output_id)
            .ok_or_else(|| format!("Graph `{graph_name}` has no Output `{output_name}`"))?;
        if output.port_type != PortType::Audio {
            return Err("selected Graph Output is not Audio".into());
        }
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err("selected Graph Output has no supported node_output source".into());
        };
        if source.port.as_str() != "audio" || !graph.nodes.contains_key(&source.node) {
            return Err(format!(
                "Graph Output references missing or unsupported Node Output `{}:{}`",
                source.node, source.port
            ));
        }
        source.node.clone()
    };
    if graph.nodes.len() > MAX_EARLY_GRAPH_NODES {
        return Err(format!(
            "Resource limit exceeded: graph_nodes requires {} (limit {MAX_EARLY_GRAPH_NODES})",
            graph.nodes.len()
        ));
    }
    let ids: BTreeMap<NodeId, u32> = graph
        .nodes
        .keys()
        .enumerate()
        .map(|(index, id)| {
            u32::try_from(index)
                .map(|runtime_id| (id.clone(), runtime_id))
                .map_err(|_| "Graph contains too many Nodes for Runtime IDs".to_owned())
        })
        .collect::<Result<_, _>>()?;
    let mut lowered = Vec::with_capacity(graph.nodes.len());
    let mut next_runtime_id =
        u32::try_from(graph.nodes.len()).map_err(|_| "Graph contains too many Nodes")?;
    let mut connections = 0usize;
    let mut harmonic_partial_frames = 0_u64;
    let mut formant_frames = 0_u64;
    for (id, definition) in &graph.nodes {
        let NodeDefinition::Primitive(node) = definition else {
            return Err(format!("Node `{id}` is not a supported Primitive"));
        };
        let (operation, mut inputs) = lower_primitive_mode(node, rate, true, limits)?;
        assign_control_ids(&mut inputs, &mut next_runtime_id)?;
        if let AudioOp::HarmonicStack(spec) = &operation {
            harmonic_partial_frames = harmonic_partial_frames
                .checked_add(
                    spec.frames
                        .get()
                        .checked_mul(spec.partials as u64)
                        .ok_or("HarmonicStack partial-frame estimate overflow")?,
                )
                .ok_or("HarmonicStack partial-frame estimate overflow")?;
            if harmonic_partial_frames > limits.harmonic_stack_partial_frames {
                return Err(format!(
                    "Resource limit exceeded: harmonic_stack_partial_frames requires {harmonic_partial_frames} (limit {})",
                    limits.harmonic_stack_partial_frames
                ));
            }
        }
        if let AudioOp::FormantSynth(spec) = &operation {
            let count = u64::try_from(spec.keyframes[0].formants.len())
                .map_err(|_| "FormantSynth Formant count exceeds u64")?;
            formant_frames = formant_frames
                .checked_add(
                    spec.frames
                        .get()
                        .checked_mul(count)
                        .ok_or("FormantSynth work estimate overflow")?,
                )
                .ok_or("FormantSynth work estimate overflow")?;
            if formant_frames > limits.formant_frames {
                return Err(format!(
                    "Resource limit exceeded: formant_frames requires {formant_frames} (limit {})",
                    limits.formant_frames
                ));
            }
        }
        for input in &inputs {
            match input {
                LoweredInput::Audio(reference) => {
                    validate_node_output(graph.nodes.get(&reference.node), reference)?
                }
                LoweredInput::ControlOutput(reference) => {
                    validate_control_node_output(graph.nodes.get(&reference.node), reference)?
                }
                LoweredInput::Control { .. } => {}
            }
        }
        connections = connections
            .checked_add(inputs.len())
            .ok_or("Graph connection count overflow")?;
        if connections > MAX_EARLY_GRAPH_CONNECTIONS {
            return Err(format!(
                "Resource limit exceeded: graph_connections requires {connections} (limit {MAX_EARLY_GRAPH_CONNECTIONS})"
            ));
        }
        lowered.push(LoweredNode {
            project_id: id.clone(),
            runtime_id: ids[id],
            input_count: inputs.len(),
            operation,
            inputs,
        });
    }
    let mut runtime = AudioGraph::default();
    add_control_nodes(&mut runtime, &lowered)?;
    for node in &lowered {
        runtime
            .add_node(node.runtime_id, node.operation.clone(), node.input_count, 1)
            .map_err(|error| {
                format!(
                    "could not construct Runtime Node `{}`: {error:?}",
                    node.project_id
                )
            })?;
    }
    for node in &lowered {
        for (index, input) in node.inputs.iter().enumerate() {
            let source_id = match input {
                LoweredInput::Audio(reference) => ids[&reference.node],
                LoweredInput::Control { runtime_id, .. } => *runtime_id,
                LoweredInput::ControlOutput(reference) => ids[&reference.node],
            };
            runtime
                .connect(
                    source_id,
                    0,
                    node.runtime_id,
                    u32::try_from(index).map_err(|_| "Node input count exceeds u32")?,
                )
                .map_err(|error| {
                    format!(
                        "invalid Graph connection at `{}`: {error:?}",
                        node.project_id
                    )
                })?;
        }
    }
    let dimensions = resolve_dimensions(&lowered, limits)?;
    let mut intermediate = 0u64;
    for node in &lowered {
        let (frames, channels) = dimensions[&node.project_id];
        let samples = frames
            .checked_mul(channels as u64)
            .ok_or("Graph channel-frame estimate overflow")?;
        intermediate = intermediate
            .checked_add(samples)
            .ok_or("Graph channel-frame estimate overflow")?;
        if intermediate > limits.intermediate_channel_frames {
            return Err(format!(
                "Resource limit exceeded: intermediate_channel_frames requires {intermediate} (limit {})",
                limits.intermediate_channel_frames
            ));
        }
    }
    let (frames, channels) = *dimensions
        .get(&target_node)
        .ok_or("selected Graph Output source is unresolved")?;
    if frames > limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: output_frames requires {frames} (limit {})",
            limits.output_frames
        ));
    }
    Ok(crate::sequence_render::PreflightSummary {
        expanded_notes: None,
        expanded_sample_placements: None,
        maximum_gate_polyphony: None,
        renderer_count: None,
        voice_graph_count: None,
        output_frames: Some(frames),
        output_channels: Some(channels),
        renderer_output_frames: None,
        voice_graph_node_frames: None,
        harmonic_stack_partial_frames: Some(harmonic_partial_frames),
        formant_frames: Some(formant_frames),
        intermediate_channel_frames: Some(intermediate),
        sample_rate: rate.get(),
        node_audio_dimensions: None,
    })
}

pub(crate) fn render_file(request: RenderFileRequest<'_>) -> Result<(), String> {
    let _render_phase = crate::profile::scope("render_and_wav_write_inclusive");
    let (audio, rate) = render_audio_with_prepared(
        request.input,
        request.input_path,
        request.graph_name,
        request.output_name,
        request.limits,
        RenderSettings {
            format: request.format,
            prepared_samples: request.prepared_samples,
            range: request.range,
            preview: request.preview,
            cache_dir: request.cache_dir,
            cache_max_bytes: request.cache_max_bytes,
            plugin_authorization: request.plugin_authorization,
        },
    )?;
    let start = if request.preview {
        0
    } else {
        request.range.map_or(0, |range| range.start)
    };
    let end = if request.preview {
        audio.buffer().frame_count() as u64
    } else {
        request
            .range
            .map_or(audio.buffer().frame_count() as u64, |range| range.end)
    };
    let start = usize::try_from(start).map_err(|_| "range start exceeds host address space")?;
    let end = usize::try_from(end).map_err(|_| "range end exceeds host address space")?;
    let result = crate::output::write_atomic_with(std::path::Path::new(request.wav_path), |file| {
        functone_core::write_wav_range(file, audio.buffer(), rate, request.format, start..end)
            .map_err(|error| format!("WAV encoding failed: {error:?}"))
    });
    drop(_render_phase);
    result
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_node_output(
    input: &[u8],
    input_path: &str,
    graph_name: &str,
    output_name: &str,
    selection: NodeOutputSelection<'_>,
    limits: &ResourceLimits,
    format: PcmFormat,
    range: Option<crate::sequence_render::FrameRange>,
    cache_dir: Option<std::path::PathBuf>,
    cache_max_bytes: Option<u64>,
    plugin_authorization: crate::plugin::PluginAuthorization,
) -> Result<(Vec<u8>, NodeOutputSummary), String> {
    let NodeOutputSelection {
        node_name,
        port_name,
    } = selection;
    if port_name != "audio" {
        return Err(format!(
            "Node Output Port `{port_name}` is unavailable or not Audio"
        ));
    }
    let sequence_preflight = if project_has_sequence_renderer(input)? {
        crate::sequence_render::validate_node_output_and_samples(
            input,
            input_path,
            graph_name,
            output_name,
            node_name,
            port_name,
            limits,
        )
    } else {
        Err("Project has no Sequence Renderer".to_owned())
    };
    let (plan, audio, rate, node_kind, operation_id) = match sequence_preflight {
        Ok((plan, prepared_samples)) => {
            let project = read_early_sequence_composition_project(
                input,
                JsonLimits::default(),
                graph_name,
                output_name,
            )
            .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
            let node_id: NodeId = node_name
                .parse()
                .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
            let definition = project
                .graph
                .nodes
                .get(&node_id)
                .ok_or_else(|| format!("Graph `{graph_name}` has no Node `{node_name}`"))?;
            let (node_kind, operation_id) = node_operation_id(definition);
            let (audio, rate) = crate::sequence_render::render_project(
                input,
                input_path,
                graph_name,
                output_name,
                limits,
                crate::sequence_render::SequenceRenderOptions {
                    format,
                    prepared_samples: Some(prepared_samples),
                    preview_range: None,
                    node_output: Some((node_name.to_owned(), port_name.to_owned())),
                    cache_dir: cache_dir.clone(),
                    cache_max_bytes,
                    plugin_authorization: plugin_authorization.clone(),
                },
            )?;
            (plan, audio, rate, node_kind, operation_id)
        }
        Err(sequence_error) => {
            let plan =
                validate_node_output_project(input, graph_name, node_name, port_name, limits)
                    .map_err(|graph_error| {
                        format!("{graph_error}; Sequence subset: {sequence_error}")
                    })?;
            let project = read_early_graph_project(input, JsonLimits::default())
                .map_err(|error| format!("cannot read Project: {error}"))?;
            let graph_id: GraphId = graph_name
                .parse()
                .map_err(|error| format!("invalid Graph ID `{graph_name}`: {error}"))?;
            let graph = project
                .graphs
                .get(&graph_id)
                .ok_or_else(|| format!("Graph `{graph_name}` does not exist"))?;
            let node_id: NodeId = node_name
                .parse()
                .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
            let definition = graph
                .nodes
                .get(&node_id)
                .ok_or_else(|| format!("Graph `{graph_name}` has no Node `{node_name}`"))?;
            let (node_kind, operation_id) = node_operation_id(definition);
            let (audio, rate) = render_project(
                &project,
                &graph_id,
                output_name,
                limits,
                Some((node_name, port_name)),
            )?;
            (plan, audio, rate, node_kind, operation_id)
        }
    };
    let native_frames = audio.buffer().frame_count() as u64;
    let native_channels = audio.buffer().channel_count();
    if audio.start().get() != 0 {
        return Err(format!(
            "selected Node Output has nonzero time origin {}; this output path requires frame-zero origin",
            audio.start().get()
        ));
    }
    let (start, end) = range.map_or((0_u64, native_frames), |range| (range.start, range.end));
    if start >= end || end > native_frames {
        return Err(format!(
            "render range [{start}, {end}) is outside selected Node Output of {native_frames} frames"
        ));
    }
    let start_index =
        usize::try_from(start).map_err(|_| "range start exceeds host address space")?;
    let end_index = usize::try_from(end).map_err(|_| "range end exceeds host address space")?;
    let mut peak_raw = 0_u64;
    let mut pcm_out_of_range_count = 0_u64;
    let divisor = match format {
        PcmFormat::Pcm16 => 1_i128 << 13,
        PcmFormat::Pcm24 => 1_i128 << 5,
    };
    let (minimum, maximum) = match format {
        PcmFormat::Pcm16 => (i16::MIN as i128, i16::MAX as i128),
        PcmFormat::Pcm24 => (-8_388_608_i128, 8_388_607_i128),
    };
    for channel in 0..native_channels {
        let samples = audio
            .buffer()
            .channel(channel)
            .ok_or("selected Node Output has an invalid channel")?;
        for sample in &samples[start_index..end_index] {
            peak_raw = peak_raw.max(u64::from(sample.raw().unsigned_abs()));
            let encoded_rounded = round_div_even(sample.raw() as i128, divisor);
            if encoded_rounded < minimum || encoded_rounded > maximum {
                pcm_out_of_range_count = pcm_out_of_range_count
                    .checked_add(1)
                    .ok_or("PCM out-of-range count overflow")?;
            }
        }
    }
    let internal_sample_peak = peak_raw as f64 / functone_core::Q28_SCALE as f64;
    let _phase = crate::profile::scope_units(
        "pcm_encode_node_output",
        (end - start).saturating_mul(native_channels as u64),
    );
    let wav = functone_core::encode_wav_range(audio.buffer(), rate, format, start_index..end_index)
        .map_err(|error| format!("WAV encoding failed: {error:?}"))?;
    Ok((
        wav,
        NodeOutputSummary {
            operation_id,
            node_kind,
            sample_rate: rate.get(),
            channels: native_channels,
            native_frames,
            start_frame: start,
            end_frame: end,
            internal_sample_peak,
            pcm_out_of_range_count,
            resource_usage_json: crate::resource_usage_summary_json(&plan, limits),
        },
    ))
}

/// Resolve, prepare and lower a set of top-level Audio outputs once, then
/// evaluate every root in the same Runtime graph and cache context.
pub(crate) fn render_node_outputs<F>(
    request: NodeOutputsRequest<'_>,
    mut emit: F,
) -> Result<
    (
        crate::sequence_render::PreflightSummary,
        functone_dsp::CacheStats,
    ),
    String,
>
where
    F: FnMut(Vec<u8>, NodeOutputSummary, &functone_core::AudioBuffer) -> Result<(), String>,
{
    let NodeOutputsRequest {
        input,
        input_path,
        graph_name,
        output_name,
        selections,
        limits,
        format,
        range,
        cache_dir,
        cache_max_bytes,
        plugin_authorization,
    } = request;
    let (first_node, first_port) = selections
        .first()
        .ok_or("multi-output render requires at least one Node Output")?;
    if selections.iter().any(|(_, port)| port != "audio") {
        let port = selections
            .iter()
            .find(|(_, port)| port != "audio")
            .unwrap()
            .1
            .as_str();
        return Err(format!(
            "Node Output Port `{port}` is unavailable or not Audio"
        ));
    }
    let path = input_path;
    let sequence_preflight = if project_has_sequence_renderer(input)? {
        crate::sequence_render::validate_node_output_and_samples(
            input,
            path,
            graph_name,
            output_name,
            first_node,
            first_port,
            limits,
        )
    } else {
        Err("Project has no Sequence Renderer".to_owned())
    };
    let (plan, audio_outputs, rate, definitions, cache_stats, preflight_root_extents) =
        match sequence_preflight {
            Ok((plan, prepared_samples)) => {
                let project = read_early_sequence_composition_project(
                    input,
                    JsonLimits::default(),
                    graph_name,
                    output_name,
                )
                .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
                let definitions = selections
                    .iter()
                    .map(|(node_name, _)| {
                        let node_id: NodeId = node_name
                            .parse()
                            .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
                        let definition = project.graph.nodes.get(&node_id).ok_or_else(|| {
                            format!("Graph `{graph_name}` has no Node `{node_name}`")
                        })?;
                        Ok(node_operation_id(definition))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                // Composition Preflight has exact full-output dimensions for
                // its supported node subset. Use them only for non-range
                // multi-root requests; all other paths retain the Runtime
                // extent check below.
                let preflight_root_extents = if range.is_none() {
                    plan.node_audio_dimensions
                        .as_ref()
                        .and_then(|dimensions| exact_preflight_root_extents(selections, dimensions))
                } else {
                    None
                };
                if let Some(extents) = &preflight_root_extents {
                    preflight_selected_root_channel_frames(
                        extents,
                        MAX_STEM_OUTPUT_CHANNEL_FRAMES,
                    )?;
                }
                let (audio, rate, cache_stats) = crate::sequence_render::render_project_multi(
                    input,
                    path,
                    graph_name,
                    output_name,
                    limits,
                    crate::sequence_render::SequenceRenderOptions {
                        format,
                        prepared_samples: Some(prepared_samples),
                        preview_range: None,
                        node_output: None,
                        cache_dir: cache_dir.clone(),
                        cache_max_bytes,
                        plugin_authorization: plugin_authorization.clone(),
                    },
                    selections,
                )?;
                (
                    plan,
                    audio,
                    rate,
                    definitions,
                    cache_stats,
                    preflight_root_extents,
                )
            }
            Err(sequence_error) => {
                let plan =
                    validate_node_output_project(input, graph_name, first_node, first_port, limits)
                        .map_err(|graph_error| {
                            format!("{graph_error}; Sequence subset: {sequence_error}")
                        })?;
                let project = read_early_graph_project(input, JsonLimits::default())
                    .map_err(|error| format!("cannot read Project: {error}"))?;
                let graph_id: GraphId = graph_name
                    .parse()
                    .map_err(|error| format!("invalid Graph ID `{graph_name}`: {error}"))?;
                let graph = project
                    .graphs
                    .get(&graph_id)
                    .ok_or_else(|| format!("Graph `{graph_name}` does not exist"))?;
                let definitions = selections
                .iter()
                .map(|(node_name, _)| {
                    let node_id: NodeId = node_name
                        .parse()
                        .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
                    let definition = graph.nodes.get(&node_id).ok_or_else(|| {
                        format!("Graph `{graph_name}` has no Node `{node_name}`")
                    })?;
                    if !matches!(definition, NodeDefinition::Primitive(_)) {
                        return Err(format!(
                            "Node `{node_name}` is not supported by the primitive Graph renderer"
                        ));
                    }
                    Ok(node_operation_id(definition))
                })
                .collect::<Result<Vec<_>, String>>()?;
                let (audio, rate, cache_stats) =
                    render_project_multi(&project, &graph_id, limits, selections)?;
                (plan, audio, rate, definitions, cache_stats, None)
            }
        };
    if audio_outputs.len() != selections.len() || definitions.len() != selections.len() {
        return Err("multi-output Runtime returned a mismatched result count".into());
    }
    for (index, (((node_name, _), audio), (node_kind, operation_id))) in selections
        .iter()
        .zip(audio_outputs)
        .zip(definitions)
        .enumerate()
    {
        if let Some(expected) = preflight_root_extents
            .as_ref()
            .and_then(|extents| extents.get(index))
        {
            let actual = (
                audio.buffer().frame_count() as u64,
                audio.buffer().channel_count(),
            );
            if actual != *expected {
                return Err(format!(
                    "selected Node Output `{node_name}` Runtime dimensions {:?} differ from exact Preflight dimensions {:?}",
                    actual, expected
                ));
            }
        }
        if audio.start().get() != 0 {
            return Err(format!(
                "selected Node Output `{node_name}` has nonzero time origin {}; this output path requires frame-zero origin",
                audio.start().get()
            ));
        }
        let native_frames = audio.buffer().frame_count() as u64;
        let channels = audio.buffer().channel_count();
        let (start, end) = range.map_or((0, native_frames), |range| (range.start, range.end));
        if start >= end || end > native_frames {
            return Err(format!(
                "render range [{start}, {end}) is outside selected Node Output `{node_name}` of {native_frames} frames"
            ));
        }
        let start_index =
            usize::try_from(start).map_err(|_| "range start exceeds host address space")?;
        let end_index = usize::try_from(end).map_err(|_| "range end exceeds host address space")?;
        let mut peak_raw = 0_u64;
        let mut pcm_out_of_range_count = 0_u64;
        let divisor = match format {
            PcmFormat::Pcm16 => 1_i128 << 13,
            PcmFormat::Pcm24 => 1_i128 << 5,
        };
        let (minimum, maximum) = match format {
            PcmFormat::Pcm16 => (i16::MIN as i128, i16::MAX as i128),
            PcmFormat::Pcm24 => (-8_388_608_i128, 8_388_607_i128),
        };
        for channel in 0..channels {
            let samples = audio
                .buffer()
                .channel(channel)
                .ok_or("selected Node Output has an invalid channel")?;
            for sample in &samples[start_index..end_index] {
                peak_raw = peak_raw.max(u64::from(sample.raw().unsigned_abs()));
                let rounded = round_div_even(sample.raw() as i128, divisor);
                if rounded < minimum || rounded > maximum {
                    pcm_out_of_range_count = pcm_out_of_range_count
                        .checked_add(1)
                        .ok_or("PCM out-of-range count overflow")?;
                }
            }
        }
        let _phase = crate::profile::scope_units(
            "pcm_encode",
            (end - start).saturating_mul(channels as u64),
        );
        let wav =
            functone_core::encode_wav_range(audio.buffer(), rate, format, start_index..end_index)
                .map_err(|error| format!("WAV encoding failed: {error:?}"))?;
        emit(
            wav,
            NodeOutputSummary {
                operation_id,
                node_kind,
                sample_rate: rate.get(),
                channels,
                native_frames,
                start_frame: start,
                end_frame: end,
                internal_sample_peak: peak_raw as f64 / functone_core::Q28_SCALE as f64,
                pcm_out_of_range_count,
                resource_usage_json: crate::resource_usage_summary_json(&plan, limits),
            },
            audio.buffer(),
        )?;
    }
    Ok((plan, cache_stats))
}

fn exact_preflight_root_extents(
    selections: &[(String, String)],
    dimensions: &std::collections::BTreeMap<NodeId, (i64, i64, usize)>,
) -> Option<Vec<(u64, usize)>> {
    if selections.len() <= 1 {
        return None;
    }
    selections
        .iter()
        .map(|(node_name, port_name)| {
            if port_name != "audio" {
                return None;
            }
            let node_id = node_name.parse::<NodeId>().ok()?;
            let &(start, end, channels) = dimensions.get(&node_id)?;
            if start != 0 || end < start {
                return None;
            }
            let frames = u64::try_from(end as i128 - start as i128).ok()?;
            u64::try_from(channels).ok()?;
            Some((frames, channels))
        })
        .collect()
}

fn preflight_selected_root_channel_frames(
    extents: &[(u64, usize)],
    limit: u64,
) -> Result<(), String> {
    let mut selected_root_channel_frames = 0_u64;
    for &(frames, channels) in extents {
        let channels = u64::try_from(channels)
            .map_err(|_| "Resource limit exceeded: selected_root_channel_frames overflows u64")?;
        let root_channel_frames = frames
            .checked_mul(channels)
            .ok_or("Resource limit exceeded: selected_root_channel_frames overflows u64")?;
        selected_root_channel_frames = selected_root_channel_frames
            .checked_add(root_channel_frames)
            .ok_or("Resource limit exceeded: selected_root_channel_frames overflows u64")?;
        if selected_root_channel_frames > limit {
            return Err(format!(
                "Resource limit exceeded: selected_root_channel_frames requires {selected_root_channel_frames} (limit {limit})"
            ));
        }
    }
    Ok(())
}

fn node_operation_id(definition: &NodeDefinition) -> (&'static str, Option<String>) {
    match definition {
        NodeDefinition::Primitive(node) => ("primitive", Some(node.operation.to_string())),
        NodeDefinition::GraphInstance(_) => ("graph_instance", None),
        NodeDefinition::SequenceRenderer(_) => ("sequence_renderer", None),
        NodeDefinition::SampleRenderer(_) => ("sample_renderer", None),
    }
}

fn round_div_even(n: i128, d: i128) -> i128 {
    let q = n / d;
    let r = n % d;
    let twice = r.abs() * 2;
    if twice > d || (twice == d && q & 1 != 0) {
        q + if n < 0 { -1 } else { 1 }
    } else {
        q
    }
}

pub(crate) fn render_bytes(
    input: &[u8],
    input_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
    format: PcmFormat,
) -> Result<Vec<u8>, String> {
    render_bytes_with_prepared(
        input,
        input_path,
        graph_name,
        output_name,
        limits,
        RenderSettings {
            format,
            prepared_samples: None,
            range: None,
            preview: false,
            cache_dir: None,
            cache_max_bytes: None,
            plugin_authorization: crate::plugin::PluginAuthorization::default(),
        },
    )
}

fn render_bytes_with_prepared(
    input: &[u8],
    input_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
    settings: RenderSettings,
) -> Result<Vec<u8>, String> {
    let RenderSettings {
        format,
        prepared_samples,
        range,
        preview,
        cache_dir,
        cache_max_bytes,
        plugin_authorization,
    } = settings;
    let (audio, rate) = render_audio_with_prepared(
        input,
        input_path,
        graph_name,
        output_name,
        limits,
        RenderSettings {
            format,
            prepared_samples,
            range,
            preview,
            cache_dir,
            cache_max_bytes,
            plugin_authorization,
        },
    )?;
    let start = if preview {
        0
    } else {
        range.map_or(0, |range| range.start)
    };
    let end = if preview {
        audio.buffer().frame_count() as u64
    } else {
        range.map_or(audio.buffer().frame_count() as u64, |range| range.end)
    };
    let start = usize::try_from(start).map_err(|_| "range start exceeds host address space")?;
    let end = usize::try_from(end).map_err(|_| "range end exceeds host address space")?;
    let _phase = crate::profile::scope_units(
        "pcm_encode",
        (end.saturating_sub(start) as u64).saturating_mul(audio.buffer().channel_count() as u64),
    );
    let mut wav = Vec::new();
    functone_core::write_wav_range(&mut wav, audio.buffer(), rate, format, start..end)
        .map_err(|error| format!("WAV encoding failed: {error:?}"))?;
    Ok(wav)
}

fn render_audio_with_prepared(
    input: &[u8],
    input_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
    settings: RenderSettings,
) -> Result<(std::sync::Arc<PositionedAudio>, SampleRate), String> {
    let RenderSettings {
        format,
        prepared_samples,
        range,
        preview,
        cache_dir,
        cache_max_bytes,
        plugin_authorization,
    } = settings;
    let json_limits = JsonLimits::default();
    if input.len() > json_limits.max_input_bytes {
        return Err(format!(
            "Project input exceeds {} byte limit",
            json_limits.max_input_bytes
        ));
    }
    let sequence_error = match crate::sequence_render::render_project(
        input,
        input_path,
        graph_name,
        output_name,
        limits,
        crate::sequence_render::SequenceRenderOptions {
            format,
            prepared_samples,
            preview_range: if preview { range } else { None },
            node_output: None,
            cache_dir: cache_dir.clone(),
            cache_max_bytes,
            plugin_authorization,
        },
    ) {
        Ok(rendered) => return Ok(rendered),
        Err(error) if preview => return Err(format!("Preview Range is unavailable: {error}")),
        Err(error) => error,
    };
    let project = read_early_graph_project(input, json_limits).map_err(|error| {
        let sequence_detail = format!("; Sequence subset: {sequence_error}");
        format!("cannot read Project `{input_path}`: {error}{sequence_detail}")
    })?;
    if cache_dir.is_some() {
        return Err(format!(
            "--cache-dir currently supports Sequence Renderer Projects only; Graph-only Project was not cached (Sequence subset: {})",
            sequence_error
        ));
    }
    let graph_id: GraphId = graph_name
        .parse()
        .map_err(|error| format!("invalid Graph ID `{graph_name}`: {error}"))?;
    render_project(&project, &graph_id, output_name, limits, None)
}

pub(crate) fn read_bounded_project(
    reader: impl Read,
    max_input_bytes: usize,
    input_path: &str,
) -> Result<Vec<u8>, String> {
    let mut input = Vec::new();
    let read_limit = u64::try_from(max_input_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    reader
        .take(read_limit)
        .read_to_end(&mut input)
        .map_err(|error| format!("cannot read Project `{input_path}`: {error}"))?;
    if input.len() > max_input_bytes {
        return Err(format!(
            "cannot read Project `{input_path}`: input exceeds the {max_input_bytes} byte JSON limit"
        ));
    }
    Ok(input)
}

fn render_project(
    project: &functone_project::reader::EarlyGraphProject,
    graph_id: &GraphId,
    output_name: &str,
    limits: &ResourceLimits,
    node_selection: Option<(&str, &str)>,
) -> Result<(std::sync::Arc<PositionedAudio>, SampleRate), String> {
    let selections = node_selection.map(|(node, port)| vec![(node.to_owned(), port.to_owned())]);
    let (mut outputs, rate, _) = render_project_outputs(
        project,
        graph_id,
        output_name,
        limits,
        selections.as_deref(),
    )?;
    Ok((outputs.remove(0), rate))
}

pub(crate) fn render_project_multi(
    project: &functone_project::reader::EarlyGraphProject,
    graph_id: &GraphId,
    limits: &ResourceLimits,
    selections: &[(String, String)],
) -> Result<
    (
        Vec<std::sync::Arc<PositionedAudio>>,
        SampleRate,
        functone_dsp::CacheStats,
    ),
    String,
> {
    render_project_outputs(project, graph_id, "audio", limits, Some(selections))
}

fn render_project_outputs(
    project: &functone_project::reader::EarlyGraphProject,
    graph_id: &GraphId,
    output_name: &str,
    limits: &ResourceLimits,
    selections: Option<&[(String, String)]>,
) -> Result<
    (
        Vec<std::sync::Arc<PositionedAudio>>,
        SampleRate,
        functone_dsp::CacheStats,
    ),
    String,
> {
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let graph = project
        .graphs
        .get(graph_id)
        .ok_or_else(|| format!("Graph `{graph_id}` does not exist"))?;
    let targets = if let Some(selections) = selections {
        selections
            .iter()
            .map(|(node_name, port_name)| {
                let node: NodeId = node_name
                    .parse()
                    .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
                let port: OutputPortId = port_name
                    .parse()
                    .map_err(|error| format!("invalid Output Port ID `{port_name}`: {error}"))?;
                if !graph.nodes.contains_key(&node) {
                    return Err(format!("Graph `{graph_id}` has no Node `{node_name}`"));
                }
                if port.as_str() != "audio" {
                    return Err(format!(
                        "Node Output Port `{port_name}` is unavailable or not Audio"
                    ));
                }
                Ok((node, port))
            })
            .collect::<Result<Vec<_>, String>>()?
    } else {
        let output_id: OutputPortId = output_name
            .parse()
            .map_err(|error| format!("invalid Output ID `{output_name}`: {error}"))?;
        let output = graph
            .outputs
            .get(&output_id)
            .ok_or_else(|| format!("Graph `{graph_id}` has no Output `{output_name}`"))?;
        if output.port_type != PortType::Audio {
            return Err("selected Graph Output is not Audio".into());
        }
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err("selected Graph Output has no supported node_output source".into());
        };
        if source.port.as_str() != "audio" {
            return Err(format!(
                "Graph Output Port `{}` is unsupported",
                source.port
            ));
        }
        vec![(source.node.clone(), source.port.clone())]
    };
    if targets.is_empty() {
        return Err("multi-output render requires at least one Node Output".into());
    }
    if graph.nodes.len() > MAX_EARLY_GRAPH_NODES {
        return Err(format!(
            "Graph exceeds the E2 limit of {MAX_EARLY_GRAPH_NODES} Nodes"
        ));
    }

    let ids: BTreeMap<NodeId, u32> = graph
        .nodes
        .keys()
        .enumerate()
        .map(|(index, id)| {
            u32::try_from(index)
                .map(|runtime_id| (id.clone(), runtime_id))
                .map_err(|_| "Graph contains too many Nodes for Runtime IDs".to_owned())
        })
        .collect::<Result<_, _>>()?;
    let mut lowered = Vec::with_capacity(graph.nodes.len());
    let mut next_runtime_id =
        u32::try_from(graph.nodes.len()).map_err(|_| "Graph contains too many Nodes")?;
    let mut connection_count = 0_usize;
    for (id, definition) in &graph.nodes {
        let NodeDefinition::Primitive(primitive) = definition else {
            return Err(format!("Node `{id}` is not a supported Primitive"));
        };
        let (operation, mut inputs) = lower_primitive_with_limits(primitive, rate, limits)?;
        assign_control_ids(&mut inputs, &mut next_runtime_id)?;
        for input in &inputs {
            match input {
                LoweredInput::Audio(reference) => {
                    validate_node_output(graph.nodes.get(&reference.node), reference)?
                }
                LoweredInput::ControlOutput(reference) => {
                    validate_control_node_output(graph.nodes.get(&reference.node), reference)?
                }
                LoweredInput::Control { .. } => {}
            }
        }
        let input_count = inputs.len();
        connection_count = connection_count
            .checked_add(input_count)
            .ok_or_else(|| "Graph connection count overflows the supported range".to_owned())?;
        if connection_count > MAX_EARLY_GRAPH_CONNECTIONS {
            return Err(format!(
                "Graph exceeds the E2 limit of {MAX_EARLY_GRAPH_CONNECTIONS} Node connections"
            ));
        }
        let runtime_id = ids[id];
        lowered.push(LoweredNode {
            project_id: id.clone(),
            runtime_id,
            operation,
            inputs,
            input_count,
        });
    }

    let mut runtime = AudioGraph::default();
    add_control_nodes(&mut runtime, &lowered)?;
    for node in &lowered {
        runtime
            .add_node(node.runtime_id, node.operation.clone(), node.input_count, 1)
            .map_err(|error| {
                format!(
                    "could not construct Runtime Node `{}`: {error:?}",
                    node.project_id
                )
            })?;
    }
    for node in &lowered {
        for (input_index, source) in node.inputs.iter().enumerate() {
            let source_id = match source {
                LoweredInput::Audio(reference) => ids[&reference.node],
                LoweredInput::Control { runtime_id, .. } => *runtime_id,
                LoweredInput::ControlOutput(reference) => ids[&reference.node],
            };
            let input_index = u32::try_from(input_index)
                .map_err(|_| "Node has too many input bindings".to_owned())?;
            runtime
                .connect(source_id, 0, node.runtime_id, input_index)
                .map_err(|error| match error {
                    GraphError::Cycle => {
                        format!("Graph contains a cycle at Node `{}`", node.project_id)
                    }
                    GraphError::TypeMismatch => {
                        format!("Audio Port type mismatch at Node `{}`", node.project_id)
                    }
                    GraphError::UnknownNode => {
                        format!("Node `{}` references a missing Node", node.project_id)
                    }
                    other => format!(
                        "invalid connection to Node `{}`: {other:?}",
                        node.project_id
                    ),
                })?;
        }
    }
    let dimensions = resolve_dimensions(&lowered, limits)?;
    let mut total_samples = 0_u64;
    for node in &lowered {
        let (frames, channels) = dimensions[&node.project_id];
        let node_samples = frames
            .checked_mul(channels as u64)
            .ok_or_else(|| "Graph render size overflows the supported range".to_owned())?;
        total_samples = total_samples
            .checked_add(node_samples)
            .ok_or_else(|| "Graph render size overflows the supported range".to_owned())?;
        if total_samples > limits.intermediate_channel_frames {
            return Err(format!(
                "Resource limit exceeded: intermediate_channel_frames requires {total_samples} (limit {})",
                limits.intermediate_channel_frames
            ));
        }
    }
    let mut rendered = Vec::with_capacity(targets.len());
    let mut cache = functone_dsp::MemoryRenderCache::default();
    let target_count = targets.len();
    let mut selected_root_channel_frames = 0_u64;
    for (node, _) in targets {
        let audio = if target_count == 1 {
            runtime.render((ids[&node], 0))
        } else {
            runtime.render_cached(
                (ids[&node], 0),
                rate,
                "functone-multi-node-output-v1",
                &mut cache,
            )
        }
        .map_err(|error| format!("Runtime render failed: {error:?}"))?;
        let root_channel_frames = (audio.buffer().frame_count() as u64)
            .checked_mul(audio.buffer().channel_count() as u64)
            .ok_or_else(|| {
                "Resource limit exceeded: selected_root_channel_frames overflows u64".to_owned()
            })?;
        selected_root_channel_frames = selected_root_channel_frames
            .checked_add(root_channel_frames)
            .ok_or_else(|| {
                "Resource limit exceeded: selected_root_channel_frames overflows u64".to_owned()
            })?;
        if target_count > 1 && selected_root_channel_frames > MAX_STEM_OUTPUT_CHANNEL_FRAMES {
            return Err(format!(
                "Resource limit exceeded: selected_root_channel_frames requires {selected_root_channel_frames} (limit {MAX_STEM_OUTPUT_CHANNEL_FRAMES})"
            ));
        }
        rendered.push(audio);
    }
    Ok((rendered, rate, cache.stats()))
}

struct LoweredNode {
    project_id: NodeId,
    runtime_id: u32,
    operation: AudioOp,
    inputs: Vec<LoweredInput>,
    input_count: usize,
}

#[derive(Clone)]
pub(crate) enum LoweredInput {
    Audio(NodeOutputRef),
    Control { value: f64, runtime_id: u32 },
    ControlOutput(NodeOutputRef),
}

pub(crate) fn assign_control_ids(
    inputs: &mut [LoweredInput],
    next: &mut u32,
) -> Result<(), String> {
    for input in inputs {
        if let LoweredInput::Control { runtime_id, .. } = input {
            *runtime_id = *next;
            *next = next
                .checked_add(1)
                .ok_or("too many lowered control inputs")?;
        }
    }
    Ok(())
}

pub(crate) fn audio_reference(input: &LoweredInput) -> Result<&NodeOutputRef, String> {
    match input {
        LoweredInput::Audio(reference) => Ok(reference),
        LoweredInput::Control { .. } | LoweredInput::ControlOutput(_) => {
            Err("Control input has no audio dimensions".into())
        }
    }
}

fn add_control_nodes(runtime: &mut AudioGraph, nodes: &[LoweredNode]) -> Result<(), String> {
    for node in nodes {
        for input in &node.inputs {
            if let LoweredInput::Control { value, runtime_id } = input {
                let signal = ControlSignal::constant(*value)
                    .map_err(|e| format!("invalid constant Control: {e:?}"))?;
                runtime
                    .add_node(*runtime_id, AudioOp::ControlSource(signal), 0, 1)
                    .map_err(|e| format!("could not add Control source: {e:?}"))?;
            }
        }
    }
    Ok(())
}

pub(crate) fn lower_primitive_for_preflight_with_limits(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<(AudioOp, Vec<LoweredInput>), String> {
    lower_primitive_mode(node, rate, true, limits)
}

pub(crate) fn check_stereo_fdn_internal_buffers(
    spec: StereoFdnReverbSpec,
    input_frames: u64,
    limits: &ResourceLimits,
) -> Result<(), String> {
    check_stereo_fdn_internal_buffers_with_early_reflections(spec, 0.0, input_frames, limits)
}

pub(crate) fn check_stereo_fdn_internal_buffers_with_early_reflections(
    spec: StereoFdnReverbSpec,
    early_reflections_mix: f64,
    input_frames: u64,
    limits: &ResourceLimits,
) -> Result<(), String> {
    let input_frames = usize::try_from(input_frames)
        .map_err(|_| "Stereo FDN input frame count exceeds platform usize".to_owned())?;
    let plan = functone_dsp::stereo_fdn_reverb_early_reflections_plan(
        StereoFdnReverbEarlyReflectionsSpec {
            reverb: spec,
            early_reflections_mix,
        },
        input_frames,
    )
    .map_err(|error| format!("Stereo FDN Reverb parameters are invalid: {error}"))?;
    if plan.fdn.internal_f64_frames > limits.intermediate_channel_frames {
        return Err(format!(
            "Resource limit exceeded: stereo_fdn_internal_f64_frames requires {} f64 elements (limit {})",
            plan.fdn.internal_f64_frames, limits.intermediate_channel_frames
        ));
    }
    let bytes = usize::try_from(plan.fdn.internal_f64_frames)
        .ok()
        .and_then(|elements| elements.checked_mul(std::mem::size_of::<f64>()))
        .ok_or_else(|| "Stereo FDN internal buffer byte size exceeds platform usize".to_owned())?;
    if bytes > isize::MAX as usize {
        return Err("Stereo FDN internal buffer exceeds platform allocation capacity".into());
    }
    Ok(())
}

pub(crate) fn lower_primitive_with_limits(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<(AudioOp, Vec<LoweredInput>), String> {
    lower_primitive_mode(node, rate, false, limits)
}

fn lower_primitive_mode(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
    validation_only: bool,
    limits: &ResourceLimits,
) -> Result<(AudioOp, Vec<LoweredInput>), String> {
    match node.operation.as_str() {
        "noise" => {
            if !node.inputs.is_empty() {
                return Err("Noise does not accept input bindings".into());
            }
            if node
                .parameters
                .keys()
                .any(|key| !matches!(key.as_str(), "seed" | "frames"))
            {
                return Err("Noise accepts only `seed` and `frames`".into());
            }
            let seed = match literal(node, "seed")? {
                Some(TypedLiteral::U64(value)) => *value,
                Some(_) => return Err("noise.seed must be a u64 decimal string".into()),
                None => return Err("noise.seed is required".into()),
            };
            let frames =
                frame_count_parameter(node, "frames")?.ok_or("noise.frames is required")?;
            if frames > limits.output_frames {
                return Err(format!(
                    "Resource limit exceeded: output_frames requires {frames} (limit {})",
                    limits.output_frames
                ));
            }
            Ok((
                AudioOp::Noise {
                    seed,
                    frames: FrameCount::new(frames),
                },
                Vec::new(),
            ))
        }
        "sine" => {
            if !node.inputs.is_empty() {
                return Err("Sine does not accept input bindings".into());
            }
            Ok((
                AudioOp::Sine(lower_sine_with_limits(node, rate, limits)?),
                Vec::new(),
            ))
        }
        "oscillator" => {
            if !node.inputs.is_empty() {
                return Err("Oscillator does not accept input bindings".into());
            }
            Ok((
                AudioOp::Oscillator(lower_oscillator_node(node, rate, limits)?),
                Vec::new(),
            ))
        }
        "harmonic_stack" => {
            if !node.inputs.is_empty() {
                return Err("HarmonicStack does not accept input bindings".into());
            }
            Ok((
                AudioOp::HarmonicStack(lower_harmonic_stack_with_limits(node, rate, limits)?),
                Vec::new(),
            ))
        }
        "formant_synth" => {
            if !node.inputs.is_empty() {
                return Err("FormantSynth does not accept input bindings".into());
            }
            reject_unknown_parameters(
                node,
                &[
                    "frequency_hz",
                    "amplitude",
                    "open_quotient",
                    "skew",
                    "frames",
                    "keyframes",
                    "vibrato_rate_hz",
                    "vibrato_depth",
                ],
                "FormantSynth",
            )?;
            let spec = lower_formant_synth(node, rate)?;
            let work = spec
                .frames
                .get()
                .checked_mul(spec.keyframes[0].formants.len() as u64)
                .ok_or("FormantSynth work estimate overflow")?;
            if work > limits.formant_frames {
                return Err(format!(
                    "Resource limit exceeded: formant_frames requires {work} (limit {})",
                    limits.formant_frames
                ));
            }
            Ok((AudioOp::FormantSynth(spec), Vec::new()))
        }
        "source_preset" => {
            if !node.inputs.is_empty() {
                return Err("Source Preset does not accept input bindings".into());
            }
            for key in node.parameters.keys() {
                if !matches!(key.as_str(), "preset_id" | "frequency_hz" | "frames") {
                    return Err(format!("unsupported Source Preset Parameter `{key}`"));
                }
            }
            let id = string_parameter(node, "preset_id")?
                .ok_or("required Source Preset Parameter `preset_id` is missing")?;
            let preset = ALL_SOURCE_PRESETS
                .iter()
                .copied()
                .find(|preset| preset.name() == id)
                .ok_or_else(|| format!("unknown Source Preset `{id}`"))?;
            let frequency = f64_parameter(node, "frequency_hz")?
                .ok_or("required Source Preset Parameter `frequency_hz` is missing")?;
            let frames = frame_count_parameter(node, "frames")?
                .ok_or("required Source Preset Parameter `frames` is missing")?;
            if frames > limits.output_frames {
                return Err(format!(
                    "Resource limit exceeded: output_frames requires {frames} frames (limit {})",
                    limits.output_frames
                ));
            }
            Ok((
                preset.to_audio_op(frequency, FrameCount::new(frames), rate),
                Vec::new(),
            ))
        }
        "effect_preset" => {
            if node
                .parameters
                .keys()
                .any(|key| key.as_str() != "preset_id")
            {
                return Err("Effect Preset accepts only `preset_id` in this CLI subset".into());
            }
            let id = string_parameter(node, "preset_id")?
                .ok_or("required Effect Preset Parameter `preset_id` is missing")?;
            let preset = ALL_EFFECT_PRESETS
                .iter()
                .copied()
                .find(|preset| preset.name() == id)
                .ok_or_else(|| format!("unknown Effect Preset `{id}`"))?;
            let operation = preset.to_audio_op(rate);
            let inputs = if matches!(operation, AudioOp::Vocoder(_)) {
                let values = multiple_audio_input(node, "Vocoder")?;
                if values.len() != 2 {
                    return Err(
                        "Vocoder Effect Preset requires exactly two ordered audio inputs".into(),
                    );
                }
                values
            } else {
                one_audio_input(node, "Effect Preset")?
            };
            Ok((operation, inputs))
        }
        "gm_instrument" => {
            if !node.inputs.is_empty() {
                return Err("GM Instrument does not accept input bindings".into());
            }
            if node.parameters.keys().any(|key| {
                !matches!(
                    key.as_str(),
                    "program_number" | "model_version" | "frequency_hz" | "velocity" | "frames"
                )
            }) {
                return Err("GM Instrument has an unsupported Parameter".into());
            }
            let program = gm_program_number(node)?;
            let model_version = gm_model_version(node)?;
            let preset = ALL_GM_PRESETS
                .iter()
                .copied()
                .find(|preset| u32::from(preset.program_number()) == program)
                .ok_or_else(|| format!("GM program_number must be in 1..=128, got {program}"))?;
            if !preset.supports_model_version(model_version) {
                return Err(format!(
                    "GM Program {program} (`{}`) does not support model_version {model_version}",
                    preset.name()
                ));
            }
            let frequency = f64_parameter(node, "frequency_hz")?
                .ok_or("GM Instrument requires frequency_hz")?;
            let velocity =
                f64_parameter(node, "velocity")?.ok_or("GM Instrument requires velocity")?;
            let frames =
                frame_count_parameter(node, "frames")?.ok_or("GM Instrument requires frames")?;
            let operation = if validation_only {
                if !frequency.is_finite()
                    || frequency <= 0.0
                    || frequency >= f64::from(rate.get()) / 2.0
                {
                    return Err("GM Instrument frequency is outside (0, Nyquist)".into());
                }
                if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
                    return Err("GM Instrument velocity must be in [0, 1]".into());
                }
                if frames == 0 || frames > limits.output_frames {
                    return Err(format!(
                        "Resource limit exceeded: output_frames requires {frames} frames (limit {})",
                        limits.output_frames
                    ));
                }
                AudioOp::Sine(SineSpec {
                    frequency_hz: frequency,
                    amplitude: Sample::from_raw(0),
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                    phase_cycles: 0.0,
                })
            } else {
                lower_gm_source_version_with_limits(
                    program,
                    model_version,
                    frequency,
                    velocity,
                    frames,
                    rate,
                    limits,
                )?
            };
            Ok((operation, Vec::new()))
        }
        "gm_percussion" => {
            if !node.inputs.is_empty() {
                return Err("GM Percussion does not accept input bindings".into());
            }
            if node
                .parameters
                .keys()
                .any(|key| !matches!(key.as_str(), "note_number" | "velocity" | "frames"))
            {
                return Err("GM Percussion has an unsupported Parameter".into());
            }
            let note = percussion_note_number(node)?;
            let velocity =
                f64_parameter(node, "velocity")?.ok_or("GM Percussion requires velocity")?;
            let frames =
                frame_count_parameter(node, "frames")?.ok_or("GM Percussion requires frames")?;
            let operation = if validation_only {
                if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
                    return Err("GM Percussion velocity must be in [0, 1]".into());
                }
                if frames == 0 || frames > limits.output_frames {
                    return Err(format!(
                        "Resource limit exceeded: output_frames requires {frames} frames (limit {})",
                        limits.output_frames
                    ));
                }
                let _ = note;
                AudioOp::Sine(SineSpec {
                    frequency_hz: 440.0,
                    amplitude: Sample::from_raw(0),
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                    phase_cycles: 0.0,
                })
            } else {
                lower_gm_percussion_source_with_limits(note, velocity, frames, rate, limits)?
            };
            Ok((operation, Vec::new()))
        }
        "gain" => {
            reject_unknown_parameters(node, &["gain", "gain_db"], "Gain")?;
            if node.parameters.contains_key("gain") && node.parameters.contains_key("gain_db") {
                return Err("Gain accepts either `gain` or `gain_db`, not both".into());
            }
            let gain = if node.parameters.contains_key("gain_db") {
                let db = f64_parameter(node, "gain_db")?.expect("parameter exists");
                gain_db_sample(db, "gain.gain_db")?
            } else {
                checked_sample(f64_parameter(node, "gain")?.unwrap_or(1.0), "gain.gain")?
            };
            let inputs = one_audio_input(node, "Gain")?;
            Ok((AudioOp::Gain(gain), inputs))
        }
        "pan_mono" => {
            reject_unknown_parameters(node, &["pan"], "Mono Pan")?;
            let pan = f64_parameter(node, "pan")?.unwrap_or(0.0);
            if !(-1.0..=1.0).contains(&pan) {
                return Err("pan_mono.pan must be in [-1, 1]".into());
            }
            let matrix = mono_pan_matrix(pan)?;
            Ok((AudioOp::Mix { matrix }, one_audio_input(node, "Mono Pan")?))
        }
        "stereo_balance" => {
            reject_unknown_parameters(node, &["balance"], "Stereo Balance")?;
            let balance = f64_parameter(node, "balance")?.unwrap_or(0.0);
            if !(-1.0..=1.0).contains(&balance) {
                return Err("stereo_balance.balance must be in [-1, 1]".into());
            }
            let matrix = stereo_balance_matrix(balance)?;
            Ok((
                AudioOp::Mix { matrix },
                one_audio_input(node, "Stereo Balance")?,
            ))
        }
        "mix_matrix" => {
            let matrix = matrix_parameter(node)?;
            let inputs = multiple_audio_input(node, "Mix")?;
            Ok((AudioOp::Mix { matrix }, inputs))
        }
        "biquad" => {
            let kind = match string_parameter(node, "kind")? {
                Some("low_pass") => BiquadKind::LowPass,
                Some("high_pass") => BiquadKind::HighPass,
                Some("band_pass") => BiquadKind::BandPass,
                Some("notch") => BiquadKind::Notch,
                Some("peaking") => BiquadKind::Peaking,
                Some("low_shelf") => BiquadKind::LowShelf,
                Some("high_shelf") => BiquadKind::HighShelf,
                Some("all_pass") => BiquadKind::AllPass,
                Some(other) => return Err(format!("unsupported Biquad kind `{other}`")),
                None => return Err("required Biquad Parameter `kind` is missing".into()),
            };
            let mut inputs = vec![audio_input(node, "audio", "Biquad")?];
            let mut values = Vec::with_capacity(4);
            for (name, default) in [
                ("frequency_hz", None),
                ("q", Some(std::f64::consts::FRAC_1_SQRT_2)),
                ("gain_db", Some(0.0)),
                ("slope", Some(1.0)),
            ] {
                let value = control_value(node, name, default)?;
                values.push(value);
                inputs.push(control_input(node, name, default)?);
            }
            let [frequency, q, _gain, slope] = values.as_slice() else {
                unreachable!()
            };
            if *frequency <= 0.0 || *frequency >= f64::from(rate.get()) / 2.0 {
                return Err("Biquad frequency_hz must be in (0, Nyquist)".into());
            }
            let is_shelf = matches!(kind, BiquadKind::LowShelf | BiquadKind::HighShelf);
            if !is_shelf && *q <= 0.0 {
                return Err("Biquad q must be positive for this filter kind".into());
            }
            if is_shelf && !(*slope > 0.0 && *slope <= 1.0) {
                return Err("Biquad shelf slope must be in (0, 1]".into());
            }
            Ok((
                AudioOp::Biquad(BiquadSpec {
                    kind,
                    sample_rate: rate,
                }),
                inputs,
            ))
        }
        "compressor" => {
            let ratio = f64_parameter(node, "ratio")?.ok_or("Compressor requires `ratio`")?;
            let attack =
                frame_count_parameter(node, "attack")?.ok_or("Compressor requires `attack`")?;
            let release =
                frame_count_parameter(node, "release")?.ok_or("Compressor requires `release`")?;
            if !ratio.is_finite() || ratio < 1.0 {
                return Err("Compressor ratio must be finite and >= 1".into());
            }
            let knee = match node.parameters.get("knee") {
                None => Knee::Hard,
                Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
                    BuiltinValue::CompressorKnee(CompressorKnee::Hard),
                )))) => Knee::Hard,
                Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
                    BuiltinValue::CompressorKnee(CompressorKnee::Soft { width_db }),
                )))) if width_db.get() > 0.0 => Knee::Soft {
                    width_db: width_db.get(),
                },
                Some(_) => {
                    return Err(
                        "Compressor `knee` must be hard or a compressor_knee literal".into(),
                    );
                }
            };
            let lookahead = frame_count_parameter(node, "lookahead")?.unwrap_or(0);
            let external_sidechain = bool_parameter(node, "external_sidechain")?.unwrap_or(false);
            let mut inputs = vec![audio_input(node, "audio", "Compressor")?];
            if external_sidechain {
                inputs.push(audio_input(node, "sidechain", "Compressor")?);
            } else if node.inputs.contains_key("sidechain") {
                return Err("Compressor `sidechain` input requires external_sidechain=true".into());
            }
            inputs.push(required_control_input(
                node,
                "threshold_dbfs",
                "Compressor",
            )?);
            inputs.push(control_input(node, "makeup_db", Some(0.0))?);
            let makeup_db = control_value(node, "makeup_db", Some(0.0))?;
            if !(10.0_f64.powf(makeup_db / 20.0)).is_finite() {
                return Err("Compressor makeup_db is outside the finite linear-gain range".into());
            }
            Ok((
                AudioOp::Compressor(CompressorSpec {
                    ratio,
                    attack: FrameCount::new(attack),
                    release: FrameCount::new(release),
                    knee,
                    lookahead: FrameCount::new(lookahead),
                    external_sidechain,
                }),
                inputs,
            ))
        }
        "limiter" => {
            let ceiling_dbfs =
                f64_parameter(node, "ceiling_dbfs")?.ok_or("Limiter requires `ceiling_dbfs`")?;
            let release =
                frame_count_parameter(node, "release")?.ok_or("Limiter requires `release`")?;
            let lookahead = frame_count_parameter(node, "lookahead")?.unwrap_or(0);
            if !ceiling_dbfs.is_finite() || !(10.0_f64.powf(ceiling_dbfs / 20.0)).is_finite() {
                return Err("Limiter ceiling_dbfs is outside the finite linear-gain range".into());
            }
            let inputs = vec![audio_input(node, "audio", "Limiter")?];
            Ok((
                AudioOp::Limiter(LimiterSpec {
                    ceiling_dbfs,
                    lookahead: FrameCount::new(lookahead),
                    release: FrameCount::new(release),
                }),
                inputs,
            ))
        }
        "delay" => {
            let delay_seconds =
                f64_parameter(node, "delay_seconds")?.ok_or("Delay requires `delay_seconds`")?;
            let feedback = f64_parameter(node, "feedback")?.ok_or("Delay requires `feedback`")?;
            let mix = f64_parameter(node, "mix")?.ok_or("Delay requires `mix`")?;
            if !delay_seconds.is_finite() || delay_seconds <= 0.0 {
                return Err("Delay `delay_seconds` must be finite and positive".into());
            }
            if !feedback.is_finite() || !(0.0..1.0).contains(&feedback) {
                return Err("Delay `feedback` must be in [0, 1)".into());
            }
            if !mix.is_finite() || !(0.0..=1.0).contains(&mix) {
                return Err("Delay `mix` must be in [0, 1]".into());
            }
            let delay_frames = delay_seconds * f64::from(rate.get());
            if !delay_frames.is_finite() || delay_frames < 1.0 {
                return Err(
                    "Delay time must be at least one sample frame at the Project sample rate"
                        .into(),
                );
            }
            let delay_line_frames = delay_frames.floor() as u64;
            if delay_line_frames.saturating_add(2) > limits.intermediate_channel_frames {
                return Err(format!(
                    "Resource limit exceeded: delay_line_frames requires {} (limit {})",
                    delay_line_frames.saturating_add(2),
                    limits.intermediate_channel_frames
                ));
            }
            Ok((
                AudioOp::Delay(DelaySpec {
                    delay_seconds,
                    feedback,
                    mix,
                    sample_rate: rate,
                }),
                one_audio_input(node, "Delay")?,
            ))
        }
        "modulated_delay" => {
            let spec = ModulatedDelaySpec {
                base_delay_seconds: f64_parameter(node, "base_delay_seconds")?
                    .ok_or("Modulated Delay requires `base_delay_seconds`")?,
                depth_seconds: f64_parameter(node, "depth_seconds")?
                    .ok_or("Modulated Delay requires `depth_seconds`")?,
                rate_hz: f64_parameter(node, "rate_hz")?
                    .ok_or("Modulated Delay requires `rate_hz`")?,
                phase_cycles: f64_parameter(node, "phase_cycles")?
                    .ok_or("Modulated Delay requires `phase_cycles`")?,
                feedback: f64_parameter(node, "feedback")?
                    .ok_or("Modulated Delay requires `feedback`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Modulated Delay requires `mix`")?,
                sample_rate: rate,
            };
            functone_dsp::modulated_delay_buffer_plan(spec).map_err(|error| {
                format!(
                    "Modulated Delay parameters are invalid or exceed the finite ring-buffer allocation bound ({} f64 frames): {error}",
                    functone_dsp::MAX_MODULATED_DELAY_RING_FRAMES
                )
            })?;
            Ok((
                AudioOp::ModulatedDelay(spec),
                one_audio_input(node, "Modulated Delay")?,
            ))
        }
        "stereo_chorus" => {
            let spec = StereoChorusSpec {
                base_delay_seconds: f64_parameter(node, "base_delay_seconds")?
                    .ok_or("Stereo Chorus requires `base_delay_seconds`")?,
                depth_seconds: f64_parameter(node, "depth_seconds")?
                    .ok_or("Stereo Chorus requires `depth_seconds`")?,
                rate_hz: f64_parameter(node, "rate_hz")?
                    .ok_or("Stereo Chorus requires `rate_hz`")?,
                phase_cycles: f64_parameter(node, "phase_cycles")?
                    .ok_or("Stereo Chorus requires `phase_cycles`")?,
                phase_offset_cycles: f64_parameter(node, "phase_offset_cycles")?
                    .ok_or("Stereo Chorus requires `phase_offset_cycles`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Stereo Chorus requires `mix`")?,
                sample_rate: rate,
            };
            functone_dsp::stereo_chorus_buffer_plan(spec).map_err(|error| {
                format!(
                    "Stereo Chorus parameters are invalid or exceed the finite ring-buffer allocation bound ({} f64 frames): {error}",
                    functone_dsp::MAX_MODULATED_DELAY_RING_FRAMES
                )
            })?;
            Ok((
                AudioOp::StereoChorus(spec),
                one_audio_input(node, "Stereo Chorus")?,
            ))
        }
        "tremolo" => {
            let spec = TremoloSpec {
                rate_hz: f64_parameter(node, "rate_hz")?.ok_or("Tremolo requires `rate_hz`")?,
                depth: f64_parameter(node, "depth")?.ok_or("Tremolo requires `depth`")?,
                phase_cycles: f64_parameter(node, "phase_cycles")?
                    .ok_or("Tremolo requires `phase_cycles`")?,
                sample_rate: rate,
            };
            functone_dsp::validate_modulation_parameters(
                spec.rate_hz,
                spec.depth,
                spec.phase_cycles,
                spec.sample_rate,
            )
            .map_err(|error| format!("Tremolo parameters are invalid: {error}"))?;
            Ok((AudioOp::Tremolo(spec), one_audio_input(node, "Tremolo")?))
        }
        "auto_pan" => {
            let spec = AutoPanSpec {
                rate_hz: f64_parameter(node, "rate_hz")?.ok_or("Auto Pan requires `rate_hz`")?,
                depth: f64_parameter(node, "depth")?.ok_or("Auto Pan requires `depth`")?,
                phase_cycles: f64_parameter(node, "phase_cycles")?
                    .ok_or("Auto Pan requires `phase_cycles`")?,
                sample_rate: rate,
            };
            functone_dsp::validate_modulation_parameters(
                spec.rate_hz,
                spec.depth,
                spec.phase_cycles,
                spec.sample_rate,
            )
            .map_err(|error| format!("Auto Pan parameters are invalid: {error}"))?;
            Ok((AudioOp::AutoPan(spec), one_audio_input(node, "Auto Pan")?))
        }
        "control_source" => {
            reject_unknown_parameters(node, &["definition"], "Control Source")?;
            if !node.inputs.is_empty() {
                return Err("Control Source does not accept inputs".into());
            }
            let definition = match literal(node, "definition")? {
                Some(TypedLiteral::Builtin(BuiltinValue::ControlDefinition(definition))) => {
                    definition
                }
                _ => return Err("Control Source requires a Control Definition".into()),
            };
            let signal = lower_control_definition(definition)?;
            Ok((AudioOp::ControlSource(signal), Vec::new()))
        }
        "wah" => {
            reject_unknown_parameters(
                node,
                &["min_frequency_hz", "max_frequency_hz", "q", "mix"],
                "Wah",
            )?;
            let spec = WahSpec {
                min_frequency_hz: f64_parameter(node, "min_frequency_hz")?
                    .ok_or("Wah requires `min_frequency_hz`")?,
                max_frequency_hz: f64_parameter(node, "max_frequency_hz")?
                    .ok_or("Wah requires `max_frequency_hz`")?,
                q: f64_parameter(node, "q")?.ok_or("Wah requires `q`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Wah requires `mix`")?,
                sample_rate: rate,
            };
            functone_dsp::validate_wah_spec(spec)
                .map_err(|error| format!("Wah parameters are invalid: {error}"))?;
            if node.inputs.len() != 2 {
                return Err("Wah requires exactly `audio` and `position` inputs".into());
            }
            let position = control_input(node, "position", None)?;
            if matches!(&position, LoweredInput::Control { value, .. } if !value.is_finite() || !(0.0..=1.0).contains(value))
            {
                return Err("Wah position Control must be finite and in [0, 1]".into());
            }
            Ok((
                AudioOp::Wah(spec),
                vec![audio_input(node, "audio", "Wah")?, position],
            ))
        }
        "auto_wah" => {
            reject_unknown_parameters(
                node,
                &[
                    "min_frequency_hz",
                    "max_frequency_hz",
                    "q",
                    "mix",
                    "attack_seconds",
                    "release_seconds",
                    "envelope_low_dbfs",
                    "envelope_high_dbfs",
                    "sweep_direction",
                ],
                "Auto Wah",
            )?;
            let direction = match string_parameter(node, "sweep_direction")? {
                Some("up") => WahSweepDirection::Up,
                Some("down") => WahSweepDirection::Down,
                Some(other) => {
                    return Err(format!("unsupported Auto Wah sweep_direction `{other}`"));
                }
                None => return Err("Auto Wah requires `sweep_direction`".into()),
            };
            let spec = AutoWahSpec {
                min_frequency_hz: f64_parameter(node, "min_frequency_hz")?
                    .ok_or("Auto Wah requires `min_frequency_hz`")?,
                max_frequency_hz: f64_parameter(node, "max_frequency_hz")?
                    .ok_or("Auto Wah requires `max_frequency_hz`")?,
                q: f64_parameter(node, "q")?.ok_or("Auto Wah requires `q`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Auto Wah requires `mix`")?,
                attack_seconds: f64_parameter(node, "attack_seconds")?
                    .ok_or("Auto Wah requires `attack_seconds`")?,
                release_seconds: f64_parameter(node, "release_seconds")?
                    .ok_or("Auto Wah requires `release_seconds`")?,
                envelope_low_dbfs: f64_parameter(node, "envelope_low_dbfs")?
                    .ok_or("Auto Wah requires `envelope_low_dbfs`")?,
                envelope_high_dbfs: f64_parameter(node, "envelope_high_dbfs")?
                    .ok_or("Auto Wah requires `envelope_high_dbfs`")?,
                sweep_direction: direction,
                sample_rate: rate,
            };
            functone_dsp::validate_auto_wah_spec(spec)
                .map_err(|error| format!("Auto Wah parameters are invalid: {error}"))?;
            Ok((AudioOp::AutoWah(spec), one_audio_input(node, "Auto Wah")?))
        }
        "lfo_wah" => {
            reject_unknown_parameters(
                node,
                &[
                    "min_frequency_hz",
                    "max_frequency_hz",
                    "q",
                    "mix",
                    "rate_hz",
                    "phase_cycles",
                ],
                "LFO Wah",
            )?;
            let spec = LfoWahSpec {
                min_frequency_hz: f64_parameter(node, "min_frequency_hz")?
                    .ok_or("LFO Wah requires `min_frequency_hz`")?,
                max_frequency_hz: f64_parameter(node, "max_frequency_hz")?
                    .ok_or("LFO Wah requires `max_frequency_hz`")?,
                q: f64_parameter(node, "q")?.ok_or("LFO Wah requires `q`")?,
                mix: f64_parameter(node, "mix")?.ok_or("LFO Wah requires `mix`")?,
                rate_hz: f64_parameter(node, "rate_hz")?.ok_or("LFO Wah requires `rate_hz`")?,
                phase_cycles: f64_parameter(node, "phase_cycles")?
                    .ok_or("LFO Wah requires `phase_cycles`")?,
                sample_rate: rate,
            };
            functone_dsp::validate_lfo_wah_spec(spec)
                .map_err(|error| format!("LFO Wah parameters are invalid: {error}"))?;
            Ok((AudioOp::LfoWah(spec), one_audio_input(node, "LFO Wah")?))
        }
        "waveshaper" => {
            reject_unknown_parameters(node, &["kind", "drive", "mix"], "Waveshaper")?;
            let kind = match string_parameter(node, "kind")? {
                Some("tanh") => WaveshaperKind::Tanh,
                Some("cubic") => WaveshaperKind::Cubic,
                Some("hard_clip") => WaveshaperKind::HardClip,
                Some(other) => return Err(format!("unsupported Waveshaper kind `{other}`")),
                None => return Err("Waveshaper requires `kind`".into()),
            };
            let spec = WaveshaperSpec {
                kind,
                drive: f64_parameter(node, "drive")?.ok_or("Waveshaper requires `drive`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Waveshaper requires `mix`")?,
            };
            functone_dsp::validate_waveshaper_spec(spec)
                .map_err(|error| format!("Waveshaper parameters are invalid: {error}"))?;
            Ok((
                AudioOp::Waveshaper(spec),
                one_audio_input(node, "Waveshaper")?,
            ))
        }
        "distortion" => {
            reject_unknown_parameters(
                node,
                &["kind", "drive", "tone", "mix", "oversample_factor"],
                "Distortion",
            )?;
            let kind = match string_parameter(node, "kind")? {
                Some("tanh") => WaveshaperKind::Tanh,
                Some("cubic") => WaveshaperKind::Cubic,
                Some("hard_clip") => WaveshaperKind::HardClip,
                Some(other) => return Err(format!("unsupported Distortion kind `{other}`")),
                None => return Err("Distortion requires `kind`".into()),
            };
            let oversample_factor = u32_parameter(node, "oversample_factor")?
                .ok_or("Distortion requires `oversample_factor`")?;
            let spec = DistortionSpec {
                kind,
                drive: f64_parameter(node, "drive")?.ok_or("Distortion requires `drive`")?,
                tone: f64_parameter(node, "tone")?.ok_or("Distortion requires `tone`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Distortion requires `mix`")?,
                oversample_factor: usize::try_from(oversample_factor)
                    .map_err(|_| "Distortion oversample_factor does not fit platform usize")?,
                sample_rate: rate,
            };
            functone_dsp::distortion_buffer_plan(spec, 0, 1)
                .map_err(|error| format!("Distortion parameters are invalid: {error}"))?;
            Ok((
                AudioOp::Distortion(spec),
                one_audio_input(node, "Distortion")?,
            ))
        }
        "guitar_amp" => {
            reject_unknown_parameters(
                node,
                &[
                    "kind",
                    "drive",
                    "bass_db",
                    "mid_db",
                    "treble_db",
                    "master_db",
                    "oversample_factor",
                ],
                "Guitar Amp",
            )?;
            let kind = match string_parameter(node, "kind")? {
                Some("clean") => GuitarAmpKind::Clean,
                Some("tanh") => GuitarAmpKind::Tanh,
                Some("cubic") => GuitarAmpKind::Cubic,
                Some("hard_clip") => GuitarAmpKind::HardClip,
                Some(other) => return Err(format!("unsupported Guitar Amp kind `{other}`")),
                None => return Err("Guitar Amp requires `kind`".into()),
            };
            let factor = u32_parameter(node, "oversample_factor")?
                .ok_or("Guitar Amp requires `oversample_factor`")?;
            let spec = GuitarAmpSpec {
                kind,
                drive: f64_parameter(node, "drive")?.ok_or("Guitar Amp requires `drive`")?,
                bass_db: f64_parameter(node, "bass_db")?.ok_or("Guitar Amp requires `bass_db`")?,
                mid_db: f64_parameter(node, "mid_db")?.ok_or("Guitar Amp requires `mid_db`")?,
                treble_db: f64_parameter(node, "treble_db")?
                    .ok_or("Guitar Amp requires `treble_db`")?,
                master_db: f64_parameter(node, "master_db")?
                    .ok_or("Guitar Amp requires `master_db`")?,
                oversample_factor: usize::try_from(factor)
                    .map_err(|_| "Guitar Amp oversample_factor does not fit platform usize")?,
                sample_rate: rate,
            };
            functone_dsp::guitar_amp_buffer_plan(spec, 0, 0)
                .map_err(|error| format!("Guitar Amp parameters are invalid: {error}"))?;
            Ok((
                AudioOp::GuitarAmp(spec),
                one_audio_input(node, "Guitar Amp")?,
            ))
        }
        "guitar_cabinet" => {
            reject_unknown_parameters(
                node,
                &[
                    "low_cut_hz",
                    "resonance_hz",
                    "resonance_gain_db",
                    "mid_hz",
                    "mid_gain_db",
                    "high_cut_hz",
                ],
                "Guitar Cabinet",
            )?;
            let spec = GuitarCabinetSpec {
                low_cut_hz: f64_parameter(node, "low_cut_hz")?
                    .ok_or("Guitar Cabinet requires `low_cut_hz`")?,
                resonance_hz: f64_parameter(node, "resonance_hz")?
                    .ok_or("Guitar Cabinet requires `resonance_hz`")?,
                resonance_gain_db: f64_parameter(node, "resonance_gain_db")?
                    .ok_or("Guitar Cabinet requires `resonance_gain_db`")?,
                mid_hz: f64_parameter(node, "mid_hz")?.ok_or("Guitar Cabinet requires `mid_hz`")?,
                mid_gain_db: f64_parameter(node, "mid_gain_db")?
                    .ok_or("Guitar Cabinet requires `mid_gain_db`")?,
                high_cut_hz: f64_parameter(node, "high_cut_hz")?
                    .ok_or("Guitar Cabinet requires `high_cut_hz`")?,
                sample_rate: rate,
            };
            functone_dsp::guitar_cabinet_buffer_plan(spec, 0, 0)
                .map_err(|error| format!("Guitar Cabinet parameters are invalid: {error}"))?;
            Ok((
                AudioOp::GuitarCabinet(spec),
                one_audio_input(node, "Guitar Cabinet")?,
            ))
        }
        "reverb" => {
            let room_size =
                f64_parameter(node, "room_size")?.ok_or("Reverb requires `room_size`")?;
            let damping = f64_parameter(node, "damping")?.ok_or("Reverb requires `damping`")?;
            let mix = f64_parameter(node, "mix")?.ok_or("Reverb requires `mix`")?;
            if !room_size.is_finite() || !(0.0..=1.0).contains(&room_size) {
                return Err("Reverb `room_size` must be in [0, 1]".into());
            }
            if !damping.is_finite() || !(0.0..=1.0).contains(&damping) {
                return Err("Reverb `damping` must be in [0, 1]".into());
            }
            if !mix.is_finite() || !(0.0..=1.0).contains(&mix) {
                return Err("Reverb `mix` must be in [0, 1]".into());
            }
            Ok((
                AudioOp::Reverb(ReverbSpec {
                    room_size,
                    damping,
                    mix,
                    sample_rate: rate,
                }),
                one_audio_input(node, "Reverb")?,
            ))
        }
        "fdn_reverb" => {
            let decay_seconds = f64_parameter(node, "decay_seconds")?
                .ok_or("FDN Reverb requires `decay_seconds`")?;
            let damping = f64_parameter(node, "damping")?.ok_or("FDN Reverb requires `damping`")?;
            let size = f64_parameter(node, "size")?.ok_or("FDN Reverb requires `size`")?;
            let mix = f64_parameter(node, "mix")?.ok_or("FDN Reverb requires `mix`")?;
            if !decay_seconds.is_finite() || decay_seconds <= 0.0 {
                return Err("FDN Reverb `decay_seconds` must be finite and positive".into());
            }
            if !damping.is_finite() || !(0.0..1.0).contains(&damping) {
                return Err("FDN Reverb `damping` must be in [0, 1)".into());
            }
            if !size.is_finite() || !(0.0..=1.0).contains(&size) {
                return Err("FDN Reverb `size` must be in [0, 1]".into());
            }
            if !mix.is_finite() || !(0.0..=1.0).contains(&mix) {
                return Err("FDN Reverb `mix` must be in [0, 1]".into());
            }
            Ok((
                AudioOp::FdnReverb(FdnReverbSpec {
                    decay_seconds,
                    damping,
                    size,
                    mix,
                    sample_rate: rate,
                }),
                one_audio_input(node, "FDN Reverb")?,
            ))
        }
        "stereo_fdn_reverb" => {
            let spec = StereoFdnReverbSpec {
                decay_seconds: f64_parameter(node, "decay_seconds")?
                    .ok_or("Stereo FDN Reverb requires `decay_seconds`")?,
                damping: f64_parameter(node, "damping")?
                    .ok_or("Stereo FDN Reverb requires `damping`")?,
                size: f64_parameter(node, "size")?.ok_or("Stereo FDN Reverb requires `size`")?,
                mix: f64_parameter(node, "mix")?.ok_or("Stereo FDN Reverb requires `mix`")?,
                width: f64_parameter(node, "width")?.ok_or("Stereo FDN Reverb requires `width`")?,
                predelay_seconds: f64_parameter(node, "predelay_seconds")?
                    .ok_or("Stereo FDN Reverb requires `predelay_seconds`")?,
                sample_rate: rate,
            };
            let early_mix = f64_parameter(node, "early_reflections_mix")?.unwrap_or(0.0);
            functone_dsp::stereo_fdn_reverb_early_reflections_plan(
                StereoFdnReverbEarlyReflectionsSpec {
                    reverb: spec,
                    early_reflections_mix: early_mix,
                },
                0,
            )
            .map_err(|error| format!("Stereo FDN Reverb parameters are invalid: {error}"))?;
            Ok((
                if early_mix == 0.0 {
                    AudioOp::StereoFdnReverb(spec)
                } else {
                    AudioOp::StereoFdnReverbEarlyReflections(StereoFdnReverbEarlyReflectionsSpec {
                        reverb: spec,
                        early_reflections_mix: early_mix,
                    })
                },
                one_audio_input(node, "Stereo FDN Reverb")?,
            ))
        }
        "audio_pad" => {
            let tail_frames = frame_count_parameter(node, "tail_frames")?
                .ok_or("Audio Pad requires `tail_frames`")?;
            Ok((
                AudioOp::AudioPad {
                    tail_frames: FrameCount::new(tail_frames),
                },
                one_audio_input(node, "Audio Pad")?,
            ))
        }
        operation => Err(format!("unsupported Operation `{operation}`")),
    }
}

pub(crate) fn gain_db_sample(db: f64, path: &str) -> Result<Sample, String> {
    if !db.is_finite() {
        return Err(format!("{path} must be finite"));
    }
    let linear = 10.0_f64.powf(db / 20.0);
    if !linear.is_finite() || linear == 0.0 {
        return Err(format!("{path} is outside the representable Q4.28 range"));
    }
    let sample = checked_sample(linear, path)?;
    if sample.raw() == 0 {
        return Err(format!("{path} underflows the Q4.28 coefficient"));
    }
    Ok(sample)
}

fn reject_unknown_parameters(
    node: &PrimitiveNodeDefinition,
    accepted: &[&str],
    operation: &str,
) -> Result<(), String> {
    if let Some(key) = node
        .parameters
        .keys()
        .find(|key| !accepted.contains(&key.as_str()))
    {
        return Err(format!("{operation} has unsupported Parameter `{key}`"));
    }
    Ok(())
}

/// Shared equal-power mono pan coefficients for Graph and Sequence Note use.
pub(crate) fn mono_pan_matrix(pan: f64) -> Result<Vec<Vec<Sample>>, String> {
    if !pan.is_finite() || !(-1.0..=1.0).contains(&pan) {
        return Err("pan_mono.pan must be finite and in [-1, 1]".into());
    }
    let left = ((1.0 - pan) * 0.5).sqrt();
    let right = ((1.0 + pan) * 0.5).sqrt();
    Ok(vec![
        vec![checked_sample(left, "pan_mono.left")?],
        vec![checked_sample(right, "pan_mono.right")?],
    ])
}

/// Stereo balance attenuates one side without cross-mixing.
pub(crate) fn stereo_balance_matrix(balance: f64) -> Result<Vec<Vec<Sample>>, String> {
    if !balance.is_finite() || !(-1.0..=1.0).contains(&balance) {
        return Err("stereo_balance.balance must be finite and in [-1, 1]".into());
    }
    let left = if balance > 0.0 { 1.0 - balance } else { 1.0 };
    let right = if balance < 0.0 { 1.0 + balance } else { 1.0 };
    let left = checked_sample(left, "stereo_balance.left")?;
    let right = checked_sample(right, "stereo_balance.right")?;
    Ok(vec![
        vec![left, Sample::from_raw(0)],
        vec![Sample::from_raw(0), right],
    ])
}

fn one_audio_input(
    node: &PrimitiveNodeDefinition,
    operation: &str,
) -> Result<Vec<LoweredInput>, String> {
    if node.inputs.len() != 1 || !node.inputs.contains_key("audio") {
        return Err(format!("{operation} requires exactly one `audio` input"));
    }
    match &node.inputs["audio"] {
        PrimitiveInputBinding::Single(SignalBinding::NodeOutput(reference)) => {
            Ok(vec![LoweredInput::Audio(reference.clone())])
        }
        _ => Err(format!(
            "{operation} `audio` input must be a single node_output binding"
        )),
    }
}

fn multiple_audio_input(
    node: &PrimitiveNodeDefinition,
    operation: &str,
) -> Result<Vec<LoweredInput>, String> {
    if node.inputs.is_empty() {
        // The Catalog permits Mix with no input buffers; the empty matrix
        // columns must then match the zero resolved input channels.
        return Ok(Vec::new());
    }
    if node.inputs.len() != 1 || !node.inputs.contains_key("audio") {
        return Err(format!("{operation} requires an `audio` Multiple input"));
    }
    match &node.inputs["audio"] {
        PrimitiveInputBinding::Multiple(values) => values
            .iter()
            .map(|value| match value {
                SignalBinding::NodeOutput(reference) => Ok(LoweredInput::Audio(reference.clone())),
                _ => Err(format!(
                    "{operation} `audio` inputs must be node_output bindings"
                )),
            })
            .collect(),
        _ => Err(format!(
            "{operation} `audio` input must use Multiple binding form"
        )),
    }
}

fn audio_input(
    node: &PrimitiveNodeDefinition,
    name: &str,
    operation: &str,
) -> Result<LoweredInput, String> {
    match node.inputs.get(name) {
        Some(PrimitiveInputBinding::Single(SignalBinding::NodeOutput(reference))) => {
            Ok(LoweredInput::Audio(reference.clone()))
        }
        _ => Err(format!(
            "{operation} requires a single `{name}` node_output input"
        )),
    }
}

fn control_input(
    node: &PrimitiveNodeDefinition,
    name: &str,
    default: Option<f64>,
) -> Result<LoweredInput, String> {
    match node.inputs.get(name) {
        Some(PrimitiveInputBinding::Single(SignalBinding::Constant(StaticBinding::Literal(
            LiteralValue::Typed(TypedLiteral::F64(value)),
        )))) => Ok(LoweredInput::Control {
            value: value.get(),
            runtime_id: u32::MAX,
        }),
        Some(PrimitiveInputBinding::Single(SignalBinding::NodeOutput(reference))) => {
            Ok(LoweredInput::ControlOutput(reference.clone()))
        }
        Some(_) => Err(format!(
            "Control input `{name}` must be a constant f64 literal in this CLI subset"
        )),
        None => default
            .map(|value| LoweredInput::Control {
                value,
                runtime_id: u32::MAX,
            })
            .ok_or_else(|| format!("required Control input `{name}` is missing")),
    }
}

fn lower_control_definition(definition: &ControlDefinition) -> Result<ControlSignal, String> {
    match definition {
        ControlDefinition::Constant { value } => ControlSignal::constant(value.get())
            .map_err(|error| format!("invalid Control constant: {error:?}")),
        ControlDefinition::Samples { start, values } => ControlSignal::samples(
            FramePosition::new(*start),
            values.iter().map(|value| value.get()).collect(),
        )
        .map_err(|error| format!("invalid Control samples: {error:?}")),
        ControlDefinition::Curve(ControlCurve::Frame { points }) => {
            let points = points
                .iter()
                .map(|point| functone_dsp::ControlPoint {
                    position: FramePosition::new(point.at),
                    value: point.value.get(),
                    interpolation: match point.interpolation {
                        functone_project::model::ControlInterpolation::Step => {
                            functone_dsp::Interpolation::Step
                        }
                        functone_project::model::ControlInterpolation::Linear => {
                            functone_dsp::Interpolation::Linear
                        }
                    },
                })
                .collect();
            let envelope = functone_dsp::Envelope::new(points)
                .map_err(|error| format!("invalid Control Curve: {error:?}"))?;
            Ok(ControlSignal::curve(envelope))
        }
        ControlDefinition::Curve(ControlCurve::Seconds { .. }) => {
            Err("Early CLI Control Source currently supports frame-domain curves only".into())
        }
        ControlDefinition::Curve(ControlCurve::Beat { .. }) => {
            Err("Early CLI Control Source currently supports frame-domain curves only".into())
        }
    }
}

fn control_value(
    node: &PrimitiveNodeDefinition,
    name: &str,
    default: Option<f64>,
) -> Result<f64, String> {
    match node.inputs.get(name) {
        Some(PrimitiveInputBinding::Single(SignalBinding::Constant(StaticBinding::Literal(
            LiteralValue::Typed(TypedLiteral::F64(value)),
        )))) => Ok(value.get()),
        Some(_) => Err(format!(
            "Control input `{name}` must be a constant f64 literal in this CLI subset"
        )),
        None => default.ok_or_else(|| format!("required Control input `{name}` is missing")),
    }
}

fn required_control_input(
    node: &PrimitiveNodeDefinition,
    name: &str,
    operation: &str,
) -> Result<LoweredInput, String> {
    control_input(node, name, None)
        .map_err(|_| format!("{operation} requires constant Control input `{name}`"))
}

fn validate_node_output(
    definition: Option<&NodeDefinition>,
    reference: &NodeOutputRef,
) -> Result<(), String> {
    let Some(NodeDefinition::Primitive(primitive)) = definition else {
        return Err(format!(
            "binding references missing or unsupported Node `{}`",
            reference.node
        ));
    };
    if reference.port.as_str() != "audio" {
        return Err(format!(
            "Node `{}` has no supported Output Port `{}`",
            reference.node, reference.port
        ));
    }
    if !matches!(
        primitive.operation.as_str(),
        "noise"
            | "oscillator"
            | "sine"
            | "harmonic_stack"
            | "formant_synth"
            | "source_preset"
            | "gm_instrument"
            | "gm_percussion"
            | "effect_preset"
            | "gain"
            | "mix_matrix"
            | "biquad"
            | "compressor"
            | "limiter"
            | "delay"
            | "modulated_delay"
            | "stereo_chorus"
            | "tremolo"
            | "auto_pan"
            | "reverb"
            | "fdn_reverb"
            | "stereo_fdn_reverb"
            | "audio_pad"
    ) {
        return Err(format!(
            "unsupported source Operation `{}`",
            primitive.operation
        ));
    }
    Ok(())
}

pub(crate) fn validate_control_node_output(
    definition: Option<&NodeDefinition>,
    reference: &NodeOutputRef,
) -> Result<(), String> {
    let Some(NodeDefinition::Primitive(primitive)) = definition else {
        return Err(format!(
            "Control binding references missing or unsupported Node `{}`",
            reference.node
        ));
    };
    if primitive.operation.as_str() != "control_source" || reference.port.as_str() != "control" {
        return Err(format!(
            "Node `{}` does not expose Control Output Port `{}`",
            reference.node, reference.port
        ));
    }
    let Some(TypedLiteral::Builtin(BuiltinValue::ControlDefinition(definition))) =
        literal(primitive, "definition")?
    else {
        return Err(format!(
            "Control Source `{}` has no supported definition",
            reference.node
        ));
    };
    let valid = match definition.as_ref() {
        ControlDefinition::Constant { value } => (0.0..=1.0).contains(&value.get()),
        ControlDefinition::Samples { values, .. } => values
            .iter()
            .all(|value| (0.0..=1.0).contains(&value.get())),
        ControlDefinition::Curve(ControlCurve::Frame { points }) => points
            .iter()
            .all(|point| (0.0..=1.0).contains(&point.value.get())),
        ControlDefinition::Curve(ControlCurve::Seconds { points }) => points
            .iter()
            .all(|point| (0.0..=1.0).contains(&point.value.get())),
        ControlDefinition::Curve(ControlCurve::Beat { points, .. }) => points
            .iter()
            .all(|point| (0.0..=1.0).contains(&point.value.get())),
    };
    if !valid {
        return Err(format!(
            "Wah position Control Source `{}` values must be finite and in [0, 1]",
            reference.node
        ));
    }
    Ok(())
}

fn string_parameter<'a>(
    node: &'a PrimitiveNodeDefinition,
    name: &str,
) -> Result<Option<&'a str>, String> {
    match node.parameters.get(name) {
        None => Ok(None),
        Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::String(value)))) => {
            Ok(Some(value))
        }
        Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Enum(value)))) => {
            Ok(Some(value))
        }
        _ => Err(format!(
            "Parameter `{name}` must be a string or enum literal"
        )),
    }
}

#[cfg(test)]
pub(crate) fn lower_gm_source(
    program_number: u32,
    frequency_hz: f64,
    velocity: f64,
    frames: u64,
    rate: SampleRate,
) -> Result<AudioOp, String> {
    lower_gm_source_version(program_number, 1, frequency_hz, velocity, frames, rate)
}

pub(crate) fn lower_gm_source_version(
    program_number: u32,
    model_version: u32,
    frequency_hz: f64,
    velocity: f64,
    frames: u64,
    rate: SampleRate,
) -> Result<AudioOp, String> {
    lower_gm_source_version_with_limits(
        program_number,
        model_version,
        frequency_hz,
        velocity,
        frames,
        rate,
        &ResourceLimits::standard(),
    )
}

fn lower_gm_source_version_with_limits(
    program_number: u32,
    model_version: u32,
    frequency_hz: f64,
    velocity: f64,
    frames: u64,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<AudioOp, String> {
    if frames > limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: output_frames requires {frames} frames (limit {})",
            limits.output_frames
        ));
    }
    let preset = ALL_GM_PRESETS
        .iter()
        .copied()
        .find(|preset| u32::from(preset.program_number()) == program_number)
        .ok_or_else(|| format!("GM program_number must be in 1..=128, got {program_number}"))?;
    if !preset.supports_model_version(model_version) {
        return Err(format!(
            "GM Program {program_number} (`{}`) does not support model_version {model_version}",
            preset.name()
        ));
    }
    let buffer = preset
        .render_with_model_version(
            model_version,
            frequency_hz,
            velocity,
            FrameCount::new(frames),
            rate,
        )
        .map_err(|error| {
            format!(
                "GM instrument {} model version {model_version} failed: {error}",
                preset.name()
            )
        })?;
    let positioned = PositionedAudio::new(FramePosition::new(0), buffer)
        .ok_or("GM Instrument output exceeds supported frame range")?;
    Ok(AudioOp::Source(std::sync::Arc::new(positioned)))
}

pub(crate) fn lower_gm_percussion_source(
    note_number: u32,
    velocity: f64,
    frames: u64,
    rate: SampleRate,
) -> Result<AudioOp, String> {
    lower_gm_percussion_source_with_limits(
        note_number,
        velocity,
        frames,
        rate,
        &ResourceLimits::standard(),
    )
}

fn lower_gm_percussion_source_with_limits(
    note_number: u32,
    velocity: f64,
    frames: u64,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<AudioOp, String> {
    if frames > limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: output_frames requires {frames} frames (limit {})",
            limits.output_frames
        ));
    }
    let note = u8::try_from(note_number)
        .ok()
        .and_then(GmPercussionId::from_note_number)
        .ok_or_else(|| {
            format!("GM percussion note_number must be in 35..=81, got {note_number}")
        })?;
    let buffer = note
        .render(velocity, FrameCount::new(frames), rate)
        .map_err(|error| format!("GM percussion {} failed: {error}", note.name()))?;
    let positioned = PositionedAudio::new(FramePosition::new(0), buffer)
        .ok_or("GM Percussion output exceeds supported frame range")?;
    Ok(AudioOp::Source(std::sync::Arc::new(positioned)))
}

pub(crate) fn source_operation_dimensions(operation: &AudioOp) -> Option<(u64, usize)> {
    let frames = match operation {
        AudioOp::Sine(spec) => spec.frames.get(),
        AudioOp::Oscillator(spec) => spec.frames.get(),
        AudioOp::Noise { frames, .. } => frames.get(),
        AudioOp::DampedSine(spec) => spec.frames.get(),
        AudioOp::HarmonicStack(spec) => spec.frames.get(),
        AudioOp::KarplusStrong(spec) => spec.frames.get(),
        AudioOp::BowedString(spec) => spec.frames.get(),
        AudioOp::FormantSynth(spec) => spec.frames.get(),
        AudioOp::GlottalPulseLfRd(spec) => spec.frames.get(),
        AudioOp::Source(source) | AudioOp::SourceWithReproducibility(source, _) => {
            return Some((
                source.buffer().frame_count() as u64,
                source.buffer().channel_count(),
            ));
        }
        _ => return None,
    };
    Some((frames, 1))
}

pub(crate) fn lower_formant_synth(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
) -> Result<FormantSynthSpec, String> {
    let frequency_hz =
        f64_parameter(node, "frequency_hz")?.ok_or("FormantSynth requires frequency_hz")?;
    let amplitude = f64_parameter(node, "amplitude")?.ok_or("FormantSynth requires amplitude")?;
    let open_quotient =
        f64_parameter(node, "open_quotient")?.ok_or("FormantSynth requires open_quotient")?;
    let skew = f64_parameter(node, "skew")?.ok_or("FormantSynth requires skew")?;
    let vibrato_rate_hz =
        f64_parameter(node, "vibrato_rate_hz")?.ok_or("FormantSynth requires vibrato_rate_hz")?;
    let vibrato_depth =
        f64_parameter(node, "vibrato_depth")?.ok_or("FormantSynth requires vibrato_depth")?;
    let frames = frame_count_parameter(node, "frames")?.ok_or("FormantSynth requires frames")?;
    let keyframes = match literal(node, "keyframes")? {
        Some(TypedLiteral::Array(values)) => values
            .iter()
            .map(|value| match value {
                TypedLiteral::Builtin(BuiltinValue::FormantSynthKeyframe(k)) => {
                    Ok(FormantKeyframe {
                        at_frame: k.at_frame,
                        formants: k
                            .formants
                            .iter()
                            .map(|f| Formant {
                                frequency_hz: f.frequency_hz.get(),
                                bandwidth_hz: f.bandwidth_hz.get(),
                                amplitude: f.amplitude.get(),
                            })
                            .collect(),
                    })
                }
                _ => Err(
                    "FormantSynth keyframes must be typed FormantSynthKeyframe literals".to_owned(),
                ),
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err("FormantSynth requires typed keyframes array".into()),
    };
    let spec = FormantSynthSpec {
        frequency_hz,
        amplitude: checked_sample(amplitude, "formant_synth.amplitude")?,
        open_quotient,
        skew,
        frames: FrameCount::new(frames),
        keyframes,
        vibrato_rate_hz,
        vibrato_depth,
        sample_rate: rate,
    };
    functone_dsp::validate_formant_synth_spec(&spec)
        .map_err(|error| format!("FormantSynth validation failed: {error:?}"))?;
    Ok(spec)
}

fn gm_program_number(node: &PrimitiveNodeDefinition) -> Result<u32, String> {
    match literal(node, "program_number")? {
        Some(TypedLiteral::U32(number)) if (1..=128).contains(number) => Ok(*number),
        Some(TypedLiteral::U32(number)) => Err(format!(
            "GM program_number must be in 1..=128, got {number}"
        )),
        _ => Err("GM Instrument requires u32 program_number".into()),
    }
}

fn gm_model_version(node: &PrimitiveNodeDefinition) -> Result<u32, String> {
    match literal(node, "model_version")? {
        None => Ok(1),
        Some(TypedLiteral::U32(version)) => Ok(*version),
        _ => Err("GM model_version must be a u32 literal".into()),
    }
}

fn percussion_note_number(node: &PrimitiveNodeDefinition) -> Result<u32, String> {
    match literal(node, "note_number")? {
        Some(TypedLiteral::U32(number)) if (35..=81).contains(number) => Ok(*number),
        Some(TypedLiteral::U32(number)) => {
            Err(format!("GM note_number must be in 35..=81, got {number}"))
        }
        _ => Err("GM Percussion requires u32 note_number".into()),
    }
}

fn matrix_parameter(node: &PrimitiveNodeDefinition) -> Result<Vec<Vec<Sample>>, String> {
    let binding = node
        .parameters
        .get("matrix")
        .ok_or("required Mix Parameter `matrix` is missing")?;
    let StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Array(rows))) = binding else {
        return Err("Mix Parameter `matrix` must be an array literal".into());
    };
    if rows.is_empty() || rows.len() > 16 {
        return Err("Mix matrix must have between 1 and 16 output rows".into());
    }
    rows.iter()
        .enumerate()
        .map(|(row_index, row)| {
            let TypedLiteral::Array(columns) = row else {
                return Err(format!("Mix matrix row {row_index} must be an array"));
            };
            if columns.len() > 256 {
                return Err(format!(
                    "Mix matrix row {row_index} exceeds 256 coefficients"
                ));
            }
            columns
                .iter()
                .enumerate()
                .map(|(column_index, value)| match value {
                    TypedLiteral::F64(value) => {
                        checked_sample(value.get(), &format!("matrix[{row_index}][{column_index}]"))
                    }
                    _ => Err(format!(
                        "Mix matrix coefficient [{row_index}][{column_index}] must be f64"
                    )),
                })
                .collect()
        })
        .collect()
}

pub(crate) fn checked_sample(value: f64, path: &str) -> Result<Sample, String> {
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

fn resolve_dimensions(
    nodes: &[LoweredNode],
    limits: &ResourceLimits,
) -> Result<BTreeMap<NodeId, (u64, usize)>, String> {
    let mut dimensions = BTreeMap::new();
    let mut harmonic_work = 0_u64;
    while dimensions.len() < nodes.len() {
        let before = dimensions.len();
        for node in nodes {
            if dimensions.contains_key(&node.project_id)
                || node
                    .inputs
                    .iter()
                    .filter_map(|input| match input {
                        LoweredInput::Audio(reference) => Some(reference),
                        LoweredInput::Control { .. } | LoweredInput::ControlOutput(_) => None,
                    })
                    .any(|input| !dimensions.contains_key(&input.node))
            {
                continue;
            }
            let (frames, channels) = match &node.operation {
                AudioOp::Sine(spec) => (spec.frames.get(), 1),
                AudioOp::ControlSource(_) => (0, 0),
                AudioOp::Oscillator(spec) => (spec.frames.get(), 1),
                AudioOp::HarmonicStack(spec) => {
                    harmonic_work = harmonic_work
                        .checked_add(
                            spec.frames
                                .get()
                                .checked_mul(spec.partials as u64)
                                .ok_or("HarmonicStack work estimate overflow")?,
                        )
                        .ok_or("HarmonicStack work estimate overflow")?;
                    if harmonic_work > limits.harmonic_stack_partial_frames {
                        return Err(format!(
                            "Resource limit exceeded: harmonic_stack_partial_frames requires {harmonic_work} (limit {})",
                            limits.harmonic_stack_partial_frames
                        ));
                    }
                    (spec.frames.get(), 1)
                }
                operation @ (AudioOp::DampedSine(_)
                | AudioOp::Noise { .. }
                | AudioOp::KarplusStrong(_)
                | AudioOp::BowedString(_)
                | AudioOp::FormantSynth(_)
                | AudioOp::GlottalPulseLfRd(_)
                | AudioOp::Source(_)
                | AudioOp::SourceWithReproducibility(_, _)) => {
                    source_operation_dimensions(operation).ok_or_else(|| {
                        format!("unsupported source Operation at `{}`", node.project_id)
                    })?
                }
                AudioOp::Gain(_) => dimensions[&audio_reference(&node.inputs[0])?.node],
                AudioOp::Biquad(_)
                | AudioOp::Wah(_)
                | AudioOp::Compressor(_)
                | AudioOp::Limiter(_)
                | AudioOp::Waveshaper(_) => {
                    let input = node
                        .inputs
                        .iter()
                        .find_map(|value| match value {
                            LoweredInput::Audio(reference) => Some(reference),
                            _ => None,
                        })
                        .ok_or("effect requires main audio input")?;
                    dimensions[&input.node]
                }
                AudioOp::GuitarAmp(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Guitar Amp `{}` requires one input",
                            node.project_id
                        ));
                    }
                    let input = dimensions[&audio_reference(&node.inputs[0])?.node];
                    let frames = usize::try_from(input.0)
                        .map_err(|_| "Guitar Amp input frame count does not fit platform usize")?;
                    functone_dsp::guitar_amp_buffer_plan(*spec, frames, input.1).map_err(
                        |error| {
                            format!(
                                "Guitar Amp `{}` buffer plan failed: {error}",
                                node.project_id
                            )
                        },
                    )?;
                    input
                }
                AudioOp::GuitarCabinet(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Guitar Cabinet `{}` requires one input",
                            node.project_id
                        ));
                    }
                    let input = dimensions[&audio_reference(&node.inputs[0])?.node];
                    let frames = usize::try_from(input.0).map_err(
                        |_| "Guitar Cabinet input frame count does not fit platform usize",
                    )?;
                    functone_dsp::guitar_cabinet_buffer_plan(*spec, frames, input.1).map_err(
                        |error| {
                            format!(
                                "Guitar Cabinet `{}` buffer plan failed: {error}",
                                node.project_id
                            )
                        },
                    )?;
                    input
                }
                AudioOp::Reverb(_)
                | AudioOp::FdnReverb(_)
                | AudioOp::Delay(_)
                | AudioOp::TapeSim(_)
                | AudioOp::RotarySpeaker(_) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Effect Preset `{}` requires one input",
                            node.project_id
                        ));
                    }
                    dimensions[&audio_reference(&node.inputs[0])?.node]
                }
                AudioOp::Distortion(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Distortion `{}` requires one input",
                            node.project_id
                        ));
                    }
                    let input = dimensions[&audio_reference(&node.inputs[0])?.node];
                    let frames = usize::try_from(input.0)
                        .map_err(|_| "Distortion input frame count does not fit platform usize")?;
                    functone_dsp::distortion_buffer_plan(*spec, frames, input.1).map_err(|error| {
                        format!(
                            "Distortion `{}` auxiliary buffer plan failed (limit {} bytes): {error}",
                            node.project_id,
                            functone_dsp::MAX_DISTORTION_AUXILIARY_BYTES
                        )
                    })?;
                    input
                }
                AudioOp::ModulatedDelay(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Modulated Delay `{}` requires one input",
                            node.project_id
                        ));
                    }
                    functone_dsp::modulated_delay_buffer_plan(*spec).map_err(|error| {
                        format!(
                            "Modulated Delay `{}` buffer plan failed: {error}",
                            node.project_id
                        )
                    })?;
                    dimensions[&audio_reference(&node.inputs[0])?.node]
                }
                AudioOp::StereoChorus(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Stereo Chorus `{}` requires one input",
                            node.project_id
                        ));
                    }
                    let input = dimensions[&audio_reference(&node.inputs[0])?.node];
                    if !(1..=2).contains(&input.1) {
                        return Err(format!(
                            "Stereo Chorus `{}` accepts Mono or Stereo input",
                            node.project_id
                        ));
                    }
                    functone_dsp::stereo_chorus_buffer_plan(*spec).map_err(|error| {
                        format!(
                            "Stereo Chorus `{}` buffer plan failed: {error}",
                            node.project_id
                        )
                    })?;
                    (input.0, 2)
                }
                AudioOp::Tremolo(_) => {
                    if node.inputs.len() != 1 {
                        return Err(format!("Tremolo `{}` requires one input", node.project_id));
                    }
                    dimensions[&audio_reference(&node.inputs[0])?.node]
                }
                AudioOp::AutoWah(_) | AudioOp::LfoWah(_) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Wah effect `{}` requires one Audio input",
                            node.project_id
                        ));
                    }
                    dimensions[&audio_reference(&node.inputs[0])?.node]
                }
                AudioOp::AutoPan(_) => {
                    if node.inputs.len() != 1 {
                        return Err(format!("Auto Pan `{}` requires one input", node.project_id));
                    }
                    let input = dimensions[&audio_reference(&node.inputs[0])?.node];
                    if !(1..=2).contains(&input.1) {
                        return Err(format!(
                            "Auto Pan `{}` accepts Mono or Stereo input",
                            node.project_id
                        ));
                    }
                    (input.0, 2)
                }
                AudioOp::StereoFdnReverb(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Stereo FDN Reverb `{}` requires one input",
                            node.project_id
                        ));
                    }
                    let (frames, channels) = dimensions[&audio_reference(&node.inputs[0])?.node];
                    if !(1..=2).contains(&channels) {
                        return Err(format!(
                            "Stereo FDN Reverb `{}` accepts Mono or Stereo input",
                            node.project_id
                        ));
                    }
                    check_stereo_fdn_internal_buffers(*spec, frames, limits)?;
                    (frames, 2)
                }
                AudioOp::StereoFdnReverbEarlyReflections(spec) => {
                    if node.inputs.len() != 1 {
                        return Err(format!(
                            "Stereo FDN Reverb `{}` requires one input",
                            node.project_id
                        ));
                    }
                    let (frames, channels) = dimensions[&audio_reference(&node.inputs[0])?.node];
                    if !(1..=2).contains(&channels) {
                        return Err(format!(
                            "Stereo FDN Reverb `{}` accepts Mono or Stereo input",
                            node.project_id
                        ));
                    }
                    check_stereo_fdn_internal_buffers_with_early_reflections(
                        spec.reverb,
                        spec.early_reflections_mix,
                        frames,
                        limits,
                    )?;
                    (frames, 2)
                }
                AudioOp::AudioPad { tail_frames } => {
                    if node.inputs.len() != 1 {
                        return Err("Audio Pad requires one input".into());
                    }
                    let (frames, channels) = dimensions[&audio_reference(&node.inputs[0])?.node];
                    let output_frames = frames
                        .checked_add(tail_frames.get())
                        .ok_or("Audio Pad frame count overflow")?;
                    if output_frames > limits.output_frames {
                        return Err(format!(
                            "Resource limit exceeded: output_frames requires {output_frames} frames (limit {})",
                            limits.output_frames
                        ));
                    }
                    (output_frames, channels)
                }
                AudioOp::Vocoder(_) => {
                    if node.inputs.len() != 2 {
                        return Err(format!(
                            "Vocoder Effect Preset `{}` requires two inputs",
                            node.project_id
                        ));
                    }
                    let left = dimensions[&audio_reference(&node.inputs[0])?.node];
                    let right = dimensions[&audio_reference(&node.inputs[1])?.node];
                    if left.0 != right.0 || left.1 != right.1 {
                        return Err(
                            "Vocoder inputs must have matching frame and channel counts".into()
                        );
                    }
                    left
                }
                AudioOp::Mix { matrix } => {
                    let frames = node
                        .inputs
                        .iter()
                        .filter_map(|input| match input {
                            LoweredInput::Audio(reference) => Some(dimensions[&reference.node].0),
                            _ => None,
                        })
                        .max()
                        .unwrap_or(0);
                    let input_channels: usize = node
                        .inputs
                        .iter()
                        .filter_map(|input| match input {
                            LoweredInput::Audio(reference) => Some(dimensions[&reference.node].1),
                            _ => None,
                        })
                        .sum();
                    if matrix.iter().any(|row| row.len() != input_channels) {
                        return Err(format!(
                            "Mix matrix at Node `{}` has {} columns but its bindings provide {input_channels} channel(s)",
                            node.project_id,
                            matrix.first().map_or(0, Vec::len)
                        ));
                    }
                    (frames, matrix.len())
                }
                _ => return Err("unsupported Runtime operation in early Graph".into()),
            };
            dimensions.insert(node.project_id.clone(), (frames, channels));
        }
        if dimensions.len() == before {
            return Err("Graph contains a cycle or unresolved Node reference".into());
        }
    }
    Ok(dimensions)
}

#[cfg(test)]
fn lower_sine(node: &PrimitiveNodeDefinition, rate: SampleRate) -> Result<SineSpec, String> {
    lower_sine_with_limits(node, rate, &ResourceLimits::standard())
}

fn lower_sine_with_limits(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<SineSpec, String> {
    if !node.inputs.is_empty() {
        return Err("Sine inputs are unsupported and must be empty".into());
    }
    for key in node.parameters.keys() {
        if !matches!(
            key.as_str(),
            "frequency_hz" | "amplitude" | "frames" | "phase_cycles"
        ) {
            return Err(format!("unsupported Sine Parameter `{key}`"));
        }
    }
    let frequency_hz = f64_parameter(node, "frequency_hz")?
        .ok_or_else(|| "required Sine Parameter `frequency_hz` is missing".to_owned())?;
    if !frequency_hz.is_finite() || frequency_hz < 0.0 || frequency_hz >= rate.get() as f64 / 2.0 {
        return Err("sine.frequency_hz must be finite and in [0, sample_rate / 2)".into());
    }
    let frames = frame_count_parameter(node, "frames")?
        .ok_or_else(|| "required Sine Parameter `frames` is missing".to_owned())?;
    if frames > limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: output_frames requires {frames} (limit {})",
            limits.output_frames
        ));
    }
    let amplitude = f64_parameter(node, "amplitude")?.unwrap_or(1.0);
    if !amplitude.is_finite() {
        return Err("sine.amplitude must be finite".into());
    }
    let scaled = amplitude * functone_core::Q28_SCALE as f64;
    let quantized = scaled.round_ties_even();
    if !scaled.is_finite() || quantized < i32::MIN as f64 || quantized > i32::MAX as f64 {
        return Err("sine.amplitude is outside the representable Q4.28 range".into());
    }
    let amplitude =
        Sample::from_f64(amplitude).ok_or_else(|| "sine.amplitude must be finite".to_owned())?;
    let phase_cycles = f64_parameter(node, "phase_cycles")?.unwrap_or(0.0);
    if !phase_cycles.is_finite() {
        return Err("sine.phase_cycles must be finite".into());
    }
    Ok(SineSpec {
        frequency_hz,
        amplitude,
        frames: functone_core::FrameCount::new(frames),
        sample_rate: rate,
        phase_cycles,
    })
}

fn lower_oscillator_node(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<OscillatorSpec, String> {
    for key in node.parameters.keys() {
        if !matches!(
            key.as_str(),
            "waveform" | "frequency_hz" | "amplitude" | "frames" | "phase_cycles" | "duty_cycle"
        ) {
            return Err(format!("unsupported Oscillator Parameter `{key}`"));
        }
    }
    let waveform = string_parameter(node, "waveform")?
        .ok_or("required Oscillator Parameter `waveform` is missing")?;
    let frequency_hz = f64_parameter(node, "frequency_hz")?
        .ok_or("required Oscillator Parameter `frequency_hz` is missing")?;
    let amplitude = f64_parameter(node, "amplitude")?.unwrap_or(1.0);
    let frames = frame_count_parameter(node, "frames")?
        .ok_or("required Oscillator Parameter `frames` is missing")?;
    let phase_cycles = f64_parameter(node, "phase_cycles")?.unwrap_or(0.0);
    let duty_cycle = f64_parameter(node, "duty_cycle")?;
    lower_oscillator_values(
        waveform,
        frequency_hz,
        amplitude,
        frames,
        phase_cycles,
        duty_cycle,
        rate,
        limits,
        "oscillator",
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn lower_oscillator_values(
    waveform: &str,
    frequency_hz: f64,
    amplitude: f64,
    frames: u64,
    phase_cycles: f64,
    duty_cycle: Option<f64>,
    rate: SampleRate,
    limits: &ResourceLimits,
    label: &str,
) -> Result<OscillatorSpec, String> {
    let waveform = match waveform {
        "triangle" => OscillatorWaveform::Triangle,
        "square" => OscillatorWaveform::Square,
        "sawtooth" => OscillatorWaveform::Sawtooth,
        "pulse" => OscillatorWaveform::Pulse,
        other => return Err(format!("{label}.waveform `{other}` is unsupported")),
    };
    if !frequency_hz.is_finite() || frequency_hz <= 0.0 || frequency_hz >= rate.get() as f64 / 2.0 {
        return Err(format!(
            "{label}.frequency_hz must be finite and in (0, sample_rate / 2)"
        ));
    }
    if oscillator_phase_increment(frequency_hz, rate).is_none() {
        return Err(format!(
            "{label}.frequency_hz is below the phase accumulator resolution"
        ));
    }
    let amplitude = checked_sample(amplitude, &format!("{label}.amplitude"))?;
    if !phase_cycles.is_finite() {
        return Err(format!("{label}.phase_cycles must be finite"));
    }
    let duty_cycle = match (waveform, duty_cycle) {
        (OscillatorWaveform::Pulse, Some(duty)) if oscillator_duty_threshold(duty).is_some() => {
            Some(duty)
        }
        (OscillatorWaveform::Pulse, None) => Some(0.5),
        (OscillatorWaveform::Pulse, _) => {
            return Err(format!(
                "{label}.duty_cycle must be finite and quantize to a phase threshold in (0, 1)"
            ));
        }
        (_, None) => None,
        (_, Some(_)) => return Err(format!("{label}.duty_cycle is only valid for pulse")),
    };
    if frames > limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: output_frames requires {frames} (limit {})",
            limits.output_frames
        ));
    }
    Ok(OscillatorSpec {
        waveform,
        frequency_hz,
        amplitude,
        frames: FrameCount::new(frames),
        sample_rate: rate,
        phase_cycles,
        duty_cycle,
    })
}

fn lower_harmonic_stack_with_limits(
    node: &PrimitiveNodeDefinition,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<HarmonicStackSpec, String> {
    const PARAMS: [&str; 7] = [
        "frequency_hz",
        "partials",
        "rolloff",
        "decay_rate_per_second",
        "amplitude",
        "phase_cycles",
        "frames",
    ];
    for key in node.parameters.keys() {
        if !PARAMS.contains(&key.as_str()) {
            return Err(format!("unsupported HarmonicStack Parameter `{key}`"));
        }
    }
    let frequency_hz = f64_parameter(node, "frequency_hz")?
        .ok_or("required HarmonicStack Parameter `frequency_hz` is missing")?;
    if !frequency_hz.is_finite() || frequency_hz <= 0.0 || frequency_hz >= rate.get() as f64 / 2.0 {
        return Err("harmonic_stack.frequency_hz must be finite and in (0, Nyquist)".into());
    }
    let partials = match literal(node, "partials")? {
        Some(TypedLiteral::U32(value)) if (1..=64).contains(value) => *value,
        Some(TypedLiteral::U32(_)) => {
            return Err("harmonic_stack.partials must be in 1..=64".into());
        }
        Some(_) => return Err("harmonic_stack.partials must be a u32 literal".into()),
        None => return Err("required HarmonicStack Parameter `partials` is missing".into()),
    };
    let rolloff = f64_parameter(node, "rolloff")?
        .ok_or("required HarmonicStack Parameter `rolloff` is missing")?;
    if !rolloff.is_finite() || rolloff < 0.0 {
        return Err("harmonic_stack.rolloff must be finite and nonnegative".into());
    }
    let decay_rate_per_second = f64_parameter(node, "decay_rate_per_second")?
        .ok_or("required HarmonicStack Parameter `decay_rate_per_second` is missing")?;
    if !decay_rate_per_second.is_finite() || decay_rate_per_second < 0.0 {
        return Err("harmonic_stack.decay_rate_per_second must be finite and nonnegative".into());
    }
    let amplitude = f64_parameter(node, "amplitude")?
        .ok_or("required HarmonicStack Parameter `amplitude` is missing")?;
    let amplitude = checked_sample(amplitude, "harmonic_stack.amplitude")?;
    let phase_cycles = f64_parameter(node, "phase_cycles")?
        .ok_or("required HarmonicStack Parameter `phase_cycles` is missing")?;
    if !phase_cycles.is_finite() {
        return Err("harmonic_stack.phase_cycles must be finite".into());
    }
    let frames = frame_count_parameter(node, "frames")?
        .ok_or("required HarmonicStack Parameter `frames` is missing")?;
    if frames > limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: output_frames requires {frames} (limit {})",
            limits.output_frames
        ));
    }
    let work = frames
        .checked_mul(u64::from(partials))
        .ok_or("HarmonicStack work estimate overflow")?;
    if work > limits.harmonic_stack_partial_frames {
        return Err(format!(
            "Resource limit exceeded: harmonic_stack_partial_frames requires {work} (limit {})",
            limits.harmonic_stack_partial_frames
        ));
    }
    let partials = usize::try_from(partials).map_err(|_| "HarmonicStack partial count overflow")?;
    Ok(HarmonicStackSpec {
        frequency_hz,
        partials,
        rolloff,
        decay_rate_per_second,
        amplitude,
        phase_cycles,
        frames: functone_core::FrameCount::new(frames),
        sample_rate: rate,
    })
}

fn literal<'a>(
    node: &'a PrimitiveNodeDefinition,
    name: &str,
) -> Result<Option<&'a TypedLiteral>, String> {
    let Some(binding) = node.parameters.get(name) else {
        return Ok(None);
    };
    let StaticBinding::Literal(LiteralValue::Typed(value)) = binding else {
        return Err(format!("Sine Parameter `{name}` must be a typed literal"));
    };
    Ok(Some(value))
}

fn f64_parameter(node: &PrimitiveNodeDefinition, name: &str) -> Result<Option<f64>, String> {
    match literal(node, name)? {
        Some(TypedLiteral::F64(value)) => Ok(Some(value.get())),
        Some(_) => Err(format!("Sine Parameter `{name}` must be an f64 literal")),
        None => Ok(None),
    }
}

fn u32_parameter(node: &PrimitiveNodeDefinition, name: &str) -> Result<Option<u32>, String> {
    match literal(node, name)? {
        Some(TypedLiteral::U32(value)) => Ok(Some(*value)),
        Some(_) => Err(format!(
            "Operation Parameter `{name}` must be a u32 literal"
        )),
        None => Ok(None),
    }
}

fn frame_count_parameter(
    node: &PrimitiveNodeDefinition,
    name: &str,
) -> Result<Option<u64>, String> {
    match literal(node, name)? {
        Some(TypedLiteral::FrameCount(value)) => Ok(Some(*value)),
        Some(_) => Err(format!(
            "Sine Parameter `{name}` must be a frame_count literal"
        )),
        None => Ok(None),
    }
}

fn bool_parameter(node: &PrimitiveNodeDefinition, name: &str) -> Result<Option<bool>, String> {
    match literal(node, name)? {
        Some(TypedLiteral::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(format!(
            "Operation Parameter `{name}` must be a bool literal"
        )),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_dsp::presets::gm::{ALL_GM_PERCUSSION_PRESETS, ALL_GM_PRESETS};
    use functone_dsp::{formant_synth, presets::sources};
    use functone_project::FiniteF64;
    use std::io::Cursor;

    #[test]
    fn stereo_fdn_auxiliary_buffers_are_checked_without_counting_pcm_output() {
        let spec = StereoFdnReverbSpec {
            decay_seconds: 1.8,
            damping: 0.45,
            size: 0.7,
            mix: 0.38,
            width: 0.8,
            predelay_seconds: 0.018,
            sample_rate: SampleRate::new(48_000).unwrap(),
        };
        let plan = functone_dsp::stereo_fdn_reverb_buffer_plan(spec, 72_000).unwrap();
        assert!(plan.internal_f64_frames > 1);
        let mut limits = ResourceLimits::standard();
        limits.intermediate_channel_frames = plan.internal_f64_frames - 1;
        let error = check_stereo_fdn_internal_buffers(spec, 72_000, &limits).unwrap_err();
        assert!(error.contains("stereo_fdn_internal_f64_frames"));
        assert!(error.contains(&plan.internal_f64_frames.to_string()));
        assert!(error.contains(&limits.intermediate_channel_frames.to_string()));

        let dry = StereoFdnReverbSpec { mix: 0.0, ..spec };
        assert!(check_stereo_fdn_internal_buffers(dry, 72_000, &limits).is_ok());
        assert!(check_stereo_fdn_internal_buffers(spec, 0, &limits).is_ok());
    }

    #[test]
    fn selected_root_preflight_reports_first_crossing_in_request_order() {
        let extents = [(5, 2), (6, 2), (100, 1)];
        let error = preflight_selected_root_channel_frames(&extents, 15).unwrap_err();
        assert_eq!(
            error,
            "Resource limit exceeded: selected_root_channel_frames requires 22 (limit 15)"
        );
    }

    #[test]
    fn selected_root_preflight_counts_repeated_roots_and_checks_overflow() {
        let repeated = [(10, 1), (10, 1)];
        let error = preflight_selected_root_channel_frames(&repeated, 15).unwrap_err();
        assert!(error.contains("requires 20 (limit 15)"));

        let overflow = [(u64::MAX, 2)];
        let error = preflight_selected_root_channel_frames(&overflow, u64::MAX).unwrap_err();
        assert!(error.contains("selected_root_channel_frames overflows u64"));
    }

    #[test]
    fn root_extent_is_only_early_checked_when_every_output_is_exact_and_frame_zero() {
        let mut dimensions = std::collections::BTreeMap::new();
        dimensions.insert("first".parse::<NodeId>().unwrap(), (0, 10, 2));
        dimensions.insert("second".parse::<NodeId>().unwrap(), (0, 20, 1));
        let selections = vec![
            ("first".to_owned(), "audio".to_owned()),
            ("second".to_owned(), "audio".to_owned()),
        ];
        assert_eq!(
            exact_preflight_root_extents(&selections, &dimensions),
            Some(vec![(10, 2), (20, 1)])
        );

        dimensions.insert("second".parse::<NodeId>().unwrap(), (1, 21, 1));
        assert_eq!(exact_preflight_root_extents(&selections, &dimensions), None);
        dimensions.remove(&"second".parse::<NodeId>().unwrap());
        assert_eq!(exact_preflight_root_extents(&selections, &dimensions), None);
    }

    #[test]
    fn file_input_limit_is_applied_before_full_read() {
        let error = read_bounded_project(Cursor::new(b"12345"), 4, "test.json").unwrap_err();
        assert!(error.contains("4 byte JSON limit"));
        let input = read_bounded_project(Cursor::new(b"1234"), 4, "test.json").unwrap();
        assert_eq!(input, b"1234");
    }

    #[test]
    fn rejects_invalid_rate_frequency_amplitude_and_excessive_frames() {
        let mut node = PrimitiveNodeDefinition::new("sine".parse().unwrap());
        assert!(lower_sine(&node, SampleRate::new(48_000).unwrap()).is_err());
        put(
            &mut node,
            "frequency_hz",
            TypedLiteral::F64(FiniteF64::new(24_000.0).unwrap()),
        );
        put(&mut node, "frames", TypedLiteral::FrameCount(1));
        assert!(lower_sine(&node, SampleRate::new(48_000).unwrap()).is_err());
        put(
            &mut node,
            "frequency_hz",
            TypedLiteral::F64(FiniteF64::new(440.0).unwrap()),
        );
        put(
            &mut node,
            "amplitude",
            TypedLiteral::F64(FiniteF64::new(8.0).unwrap()),
        );
        assert!(lower_sine(&node, SampleRate::new(48_000).unwrap()).is_err());
        put(&mut node, "amplitude", TypedLiteral::F64(FiniteF64::ONE));
        put(
            &mut node,
            "frames",
            TypedLiteral::FrameCount(MAX_EARLY_SINE_FRAMES + 1),
        );
        assert!(lower_sine(&node, SampleRate::new(48_000).unwrap()).is_err());
    }

    #[test]
    fn uses_catalog_fixed_defaults_for_omitted_sine_parameters() {
        let mut node = PrimitiveNodeDefinition::new("sine".parse().unwrap());
        put(
            &mut node,
            "frequency_hz",
            TypedLiteral::F64(FiniteF64::new(440.0).unwrap()),
        );
        put(&mut node, "frames", TypedLiteral::FrameCount(48_000));

        let spec = lower_sine(&node, SampleRate::new(48_000).unwrap()).unwrap();
        assert_eq!(spec.amplitude, Sample::ONE);
        assert_eq!(spec.phase_cycles, 0.0);
    }

    #[test]
    fn every_gm_program_and_drum_dispatches_through_the_project_source_path() {
        let rate = SampleRate::new(48_000).unwrap();
        for preset in ALL_GM_PRESETS {
            let operation =
                lower_gm_source(u32::from(preset.program_number()), 440.0, 0.8, 480, rate)
                    .unwrap_or_else(|error| panic!("{}: {error}", preset.name()));
            assert_eq!(source_operation_dimensions(&operation), Some((480, 1)));
        }
        for preset in ALL_GM_PERCUSSION_PRESETS {
            let operation =
                lower_gm_percussion_source(u32::from(preset.note_number()), 0.8, 480, rate)
                    .unwrap_or_else(|error| panic!("{}: {error}", preset.name()));
            assert_eq!(source_operation_dimensions(&operation), Some((480, 1)));
        }
        assert!(lower_gm_source(0, 440.0, 0.8, 480, rate).is_err());
        assert!(lower_gm_percussion_source(34, 0.8, 480, rate).is_err());
        assert!(lower_gm_source(25, 440.0, 1.01, 480, rate).is_err());
    }

    #[test]
    fn gm_model_versions_lower_explicitly_and_reject_unsupported_pairs() {
        let rate = SampleRate::new(48_000).unwrap();
        let legacy = lower_gm_source(27, 440.0, 0.6, 2_400, rate).unwrap();
        let version_one = lower_gm_source_version(27, 1, 440.0, 0.6, 2_400, rate).unwrap();
        match (&legacy, &version_one) {
            (AudioOp::Source(left), AudioOp::Source(right)) => assert_eq!(left, right),
            _ => panic!("GM source lowering must produce source nodes"),
        }
        let version_two = lower_gm_source_version(27, 2, 440.0, 0.6, 2_400, rate).unwrap();
        match (&legacy, &version_two) {
            (AudioOp::Source(left), AudioOp::Source(right)) => assert_ne!(left, right),
            _ => panic!("GM source lowering must produce source nodes"),
        }
        assert!(lower_gm_source_version(5, 2, 440.0, 0.6, 2_400, rate).is_err());
        for program in [25, 26, 29, 33, 34, 35] {
            assert!(lower_gm_source_version(program, 2, 110.0, 0.6, 2_400, rate).is_ok());
        }
        for program in [30, 32, 36] {
            assert!(lower_gm_source_version(program, 2, 110.0, 0.6, 2_400, rate).is_err());
        }
        assert!(lower_gm_source_version(27, 3, 440.0, 0.6, 2_400, rate).is_err());
    }

    #[test]
    fn selected_instrument_v2_models_render_through_the_project_voice_path() {
        let source = include_str!("../../../examples/authoring/gm_guitar_model_versions.json");
        for program in [25_u32, 26, 29, 33, 34, 35] {
            let project = source
                .replace("\"value\": 27", &format!("\"value\": {program}"))
                .replace("\"value\": 28", &format!("\"value\": {program}"));
            let rendered = render_bytes(
                project.as_bytes(),
                "<selected-instrument-v2>",
                "main",
                "audio",
                &ResourceLimits::standard(),
                PcmFormat::Pcm24,
            )
            .unwrap_or_else(|error| panic!("Program {program} failed: {error}"));
            let info = functone_core::inspect_wav(&rendered).unwrap();
            assert_eq!(info.channels, 2);
            assert_eq!(info.frames, 384_000);
            assert!(rendered.iter().any(|byte| *byte != 0));
        }
    }

    #[test]
    fn public_selected_instrument_models_project_validates_and_renders() {
        let project =
            include_str!("../../../examples/authoring/gm_selected_instrument_models.json");
        let rendered = render_bytes(
            project.as_bytes(),
            "<selected-instrument-models>",
            "main",
            "audio",
            &ResourceLimits::standard(),
            PcmFormat::Pcm24,
        )
        .expect("selected instrument comparison project should render");
        let info = functone_core::inspect_wav(&rendered).unwrap();
        assert_eq!(info.channels, 2);
        assert_eq!(info.frames, 576_000);
        assert!(rendered.iter().any(|byte| *byte != 0));
    }

    #[test]
    fn public_guitar_model_comparison_project_validates_and_renders() {
        let project = include_str!("../../../examples/authoring/gm_guitar_model_versions.json");
        let rendered = render_bytes(
            project.as_bytes(),
            "<guitar-model-comparison>",
            "main",
            "audio",
            &ResourceLimits::standard(),
            PcmFormat::Pcm24,
        )
        .unwrap();
        let info = functone_core::inspect_wav(&rendered).unwrap();
        assert_eq!(info.channels, 2);
        assert_eq!(info.frames, 384_000);
        let unsupported = project.replace(
            "\"model_version\": { \"kind\": \"literal\", \"value\": 2 }",
            "\"model_version\": { \"kind\": \"literal\", \"value\": 3 }",
        );
        assert!(unsupported.contains("\"value\": 3"));
        assert!(
            render_bytes(
                unsupported.as_bytes(),
                "<unsupported-guitar-model>",
                "main",
                "audio",
                &ResourceLimits::standard(),
                PcmFormat::Pcm24,
            )
            .is_err()
        );
    }

    fn put(node: &mut PrimitiveNodeDefinition, key: &str, value: TypedLiteral) {
        node.parameters.insert(
            key.parse().unwrap(),
            StaticBinding::Literal(LiteralValue::Typed(value)),
        );
    }

    #[test]
    fn configurable_formant_synth_matches_all_five_existing_vowel_specs() {
        let rate = SampleRate::new(48_000).unwrap();
        let expected = [
            sources::formant_vowel_a(220.0, FrameCount::new(4_800), rate),
            sources::formant_vowel_i(220.0, FrameCount::new(4_800), rate),
            sources::formant_vowel_u(220.0, FrameCount::new(4_800), rate),
            sources::formant_vowel_e(220.0, FrameCount::new(4_800), rate),
            sources::formant_vowel_o(220.0, FrameCount::new(4_800), rate),
        ];
        for spec in expected {
            let mut node = PrimitiveNodeDefinition::new("formant_synth".parse().unwrap());
            put(
                &mut node,
                "frequency_hz",
                TypedLiteral::F64(FiniteF64::new(spec.frequency_hz).unwrap()),
            );
            put(
                &mut node,
                "amplitude",
                TypedLiteral::F64(FiniteF64::new(spec.amplitude.to_f64()).unwrap()),
            );
            put(
                &mut node,
                "open_quotient",
                TypedLiteral::F64(FiniteF64::new(spec.open_quotient).unwrap()),
            );
            put(
                &mut node,
                "skew",
                TypedLiteral::F64(FiniteF64::new(spec.skew).unwrap()),
            );
            put(
                &mut node,
                "frames",
                TypedLiteral::FrameCount(spec.frames.get()),
            );
            put(
                &mut node,
                "vibrato_rate_hz",
                TypedLiteral::F64(FiniteF64::new(spec.vibrato_rate_hz).unwrap()),
            );
            put(
                &mut node,
                "vibrato_depth",
                TypedLiteral::F64(FiniteF64::new(spec.vibrato_depth).unwrap()),
            );
            put(
                &mut node,
                "keyframes",
                TypedLiteral::Array(
                    spec.keyframes
                        .iter()
                        .map(|keyframe| {
                            TypedLiteral::Builtin(BuiltinValue::FormantSynthKeyframe(
                                functone_project::model::FormantSynthKeyframe {
                                    at_frame: keyframe.at_frame,
                                    formants: keyframe
                                        .formants
                                        .iter()
                                        .map(|formant| {
                                            functone_project::model::FormantSynthFormant {
                                                frequency_hz: FiniteF64::new(formant.frequency_hz)
                                                    .unwrap(),
                                                bandwidth_hz: FiniteF64::new(formant.bandwidth_hz)
                                                    .unwrap(),
                                                amplitude: FiniteF64::new(formant.amplitude)
                                                    .unwrap(),
                                            }
                                        })
                                        .collect(),
                                },
                            ))
                        })
                        .collect(),
                ),
            );
            let lowered = lower_formant_synth(&node, rate).unwrap();
            assert_eq!(lowered, spec);
            assert_eq!(
                formant_synth(&lowered).unwrap(),
                formant_synth(&spec).unwrap()
            );
        }
    }

    #[test]
    fn authoring_mix_coefficients_follow_equal_power_pan_and_stereo_balance() {
        let left = mono_pan_matrix(-1.0).unwrap();
        assert_eq!(left[0][0], Sample::ONE);
        assert_eq!(left[1][0].raw(), 0);
        let center = mono_pan_matrix(0.0).unwrap();
        assert_eq!(center[0][0], center[1][0]);
        assert!((center[0][0].to_f64() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-8);
        let right = mono_pan_matrix(1.0).unwrap();
        assert_eq!(right[0][0].raw(), 0);
        assert_eq!(right[1][0], Sample::ONE);

        let centered = stereo_balance_matrix(0.0).unwrap();
        assert_eq!(
            centered,
            vec![
                vec![Sample::ONE, Sample::from_raw(0)],
                vec![Sample::from_raw(0), Sample::ONE]
            ]
        );
        assert_eq!(stereo_balance_matrix(-1.0).unwrap()[1][1].raw(), 0);
        assert_eq!(stereo_balance_matrix(-1.0).unwrap()[0][0], Sample::ONE);
        assert_eq!(stereo_balance_matrix(1.0).unwrap()[0][0].raw(), 0);
        assert_eq!(stereo_balance_matrix(1.0).unwrap()[1][1], Sample::ONE);
        assert!(mono_pan_matrix(1.01).is_err());
        assert!(stereo_balance_matrix(f64::NAN).is_err());
    }

    #[test]
    fn gain_db_lowers_to_the_same_q4_28_coefficient_as_linear_gain() {
        let mut gain = PrimitiveNodeDefinition::new("gain".parse().unwrap());
        gain.inputs.insert(
            "audio".parse().unwrap(),
            PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef {
                node: "source".parse().unwrap(),
                port: "audio".parse().unwrap(),
            })),
        );
        put(&mut gain, "gain_db", TypedLiteral::F64(FiniteF64::ZERO));
        let operation = lower_primitive_mode(
            &gain,
            SampleRate::new(48_000).unwrap(),
            true,
            &ResourceLimits::standard(),
        )
        .unwrap()
        .0;
        assert!(matches!(operation, AudioOp::Gain(value) if value == Sample::ONE));
        put(&mut gain, "gain", TypedLiteral::F64(FiniteF64::ONE));
        assert!(
            lower_primitive_mode(
                &gain,
                SampleRate::new(48_000).unwrap(),
                true,
                &ResourceLimits::standard(),
            )
            .is_err()
        );
    }
}
