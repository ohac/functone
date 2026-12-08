use functone_core::{PcmFormat, Sample, SampleRate, encode_wav};
use functone_dsp::{AudioGraph, AudioOp, SineSpec};
use functone_project::{
    JsonLimits,
    model::{
        GraphId, LiteralValue, NodeDefinition, OutputPortId, PortType, PrimitiveNodeDefinition,
        SignalBinding, StaticBinding, TypedLiteral,
    },
    reader::read_early_graph_project,
};
use std::{fs, fs::File, io::Read};

/// Temporary E1 safety limit. The first slice bounds render allocation to
/// roughly 56 MiB for its mono Q4.28 buffer plus PCM24 output at 8M frames.
pub(crate) const MAX_EARLY_SINE_FRAMES: u64 = 8_000_000;

pub(crate) fn render_file(
    input_path: &str,
    graph_name: &str,
    output_name: &str,
    wav_path: &str,
) -> Result<(), String> {
    let limits = JsonLimits::default();
    let input_file = File::open(input_path)
        .map_err(|error| format!("cannot read Project `{input_path}`: {error}"))?;
    let input = read_bounded_project(input_file, limits.max_input_bytes, input_path)?;
    let project = read_early_graph_project(&input, limits)
        .map_err(|error| format!("cannot read Project `{input_path}`: {error}"))?;
    let graph_id: GraphId = graph_name
        .parse()
        .map_err(|error| format!("invalid Graph ID `{graph_name}`: {error}"))?;
    let wav = render_project(&project, &graph_id, output_name)?;
    // Do not open or truncate the destination until reading, validation and
    // rendering have all succeeded.
    fs::write(wav_path, wav).map_err(|error| format!("cannot write WAV `{wav_path}`: {error}"))
}

fn read_bounded_project(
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
) -> Result<Vec<u8>, String> {
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let graph = project
        .graphs
        .get(graph_id)
        .ok_or_else(|| format!("Graph `{graph_id}` does not exist"))?;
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
    let node = graph
        .nodes
        .get(&source.node)
        .ok_or_else(|| format!("Graph Output references missing Node `{}`", source.node))?;
    if source.port.as_str() != "audio" {
        return Err(format!("Sine Output Port `{}` is unsupported", source.port));
    }
    let NodeDefinition::Primitive(primitive) = node else {
        return Err("selected Graph Output must reference a Sine Primitive".into());
    };
    if primitive.operation.as_str() != "sine" {
        return Err(format!("unsupported Operation `{}`", primitive.operation));
    }
    let spec = lower_sine(primitive, rate)?;
    let mut runtime = AudioGraph::default();
    runtime
        .add_node(0, AudioOp::Sine(spec), 0, 1)
        .map_err(|error| format!("could not construct Runtime Sine Node: {error:?}"))?;
    let rendered = runtime
        .render((0, 0))
        .map_err(|error| format!("Runtime render failed: {error:?}"))?;
    encode_wav(rendered.buffer(), rate, PcmFormat::Pcm24)
        .map_err(|error| format!("WAV encoding failed: {error:?}"))
}

fn lower_sine(node: &PrimitiveNodeDefinition, rate: SampleRate) -> Result<SineSpec, String> {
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
    if frames > MAX_EARLY_SINE_FRAMES {
        return Err(format!(
            "sine.frames exceeds the E1 render limit of {MAX_EARLY_SINE_FRAMES}"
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

#[cfg(test)]
mod tests {
    use super::*;
    use functone_project::FiniteF64;
    use std::io::Cursor;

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

    fn put(node: &mut PrimitiveNodeDefinition, key: &str, value: TypedLiteral) {
        node.parameters.insert(
            key.parse().unwrap(),
            StaticBinding::Literal(LiteralValue::Typed(value)),
        );
    }
}
