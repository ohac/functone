//! Early piecewise-constant-tempo Sequence rendering through per-Note Voice Graphs.

use crate::resource_limits::ResourceLimits;
use crate::sample_assets::{ResolvedAsset, resolve_assets};
use functone_core::{
    AudioHash, FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate,
};
use functone_dsp::{
    AudioGraph, AudioOp, ControlPoint, ControlSignal, ControlledHarmonicStackSpec,
    ControlledOscillatorSpec, ControlledSineSpec, DistortionSpec, Envelope, Formant,
    FormantKeyframe, FormantSynthSpec, GraphError, GuitarAmpKind, GuitarAmpSpec, GuitarCabinetSpec,
    HarmonicStackSpec, Interpolation, Reproducibility, SamplerInterpolation, SamplerLoop,
    SamplerRange, SamplerSpec, SineSpec, WaveshaperKind, WaveshaperSpec, control_gain,
    controlled_harmonic_stack, controlled_oscillator, formant_synth_with_frequency_control,
    mix_in_range, mix_in_range_refs, oscillator_phase_increment,
    presets::{
        ALL_EFFECT_PRESETS, ALL_SOURCE_PRESETS, SourcePresetId,
        gm::{ALL_GM_PRESETS, GmPresetId},
    },
    sampler,
};
use functone_project::{
    FiniteF64, JsonLimits,
    model::{
        AmplitudeRamp, AssetId, BuiltinValue, ControlInterpolation, GraphDefinition, LiteralValue,
        NodeDefinition, NodeId, NodeOutputRef, NoteEvent as ProjectNoteEvent, NoteField,
        ParameterId, Pitch as ProjectPitch, PrimitiveInputBinding, SequenceId, SignalBinding,
        StaticBinding, Swing, SwingSubdivision, TypedLiteral,
    },
    reader::{
        EarlyAmplitudeCurvePoint, EarlyFormantCurvePoint, EarlyPitchCurvePoint,
        EarlySequenceCompositionProject, EarlySequenceEnvelope,
        read_early_sequence_composition_project,
    },
};
use functone_seq::{
    BeatDuration, BeatPosition, Bpm, NoteEvent as RuntimeNoteEvent, Pitch as RuntimePitch,
    Rational, TempoChange as RuntimeTempoChange, TempoMap, Tuning,
    midi::{MidiNote, MidiSong, MidiTrack},
};
use sha2::{Digest, Sha256};
use std::io::Read;

const GM_SOURCE_CACHE_MAX_ENTRIES: usize = 256;
const GM_SOURCE_CACHE_MAX_PAYLOAD_BYTES: u64 = 16 * 1024 * 1024;
const GM_SOURCE_CACHE_MAX_ENTRY_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum GmSourceKey {
    Melodic {
        program_number: u32,
        model_version: u32,
        frequency_bits: u64,
        frequency_control_hash: Option<AudioHash>,
        velocity_bits: u64,
        frames: u64,
        sample_rate: u32,
    },
    Percussion {
        note_number: u32,
        velocity_bits: u64,
        frames: u64,
        sample_rate: u32,
    },
}

impl GmSourceKey {
    fn frames(self) -> u64 {
        match self {
            Self::Melodic { frames, .. } | Self::Percussion { frames, .. } => frames,
        }
    }

    fn kind(self) -> GmSourceKind {
        match self {
            Self::Melodic { .. } => GmSourceKind::Melodic,
            Self::Percussion { .. } => GmSourceKind::Percussion,
        }
    }
}

#[derive(Clone, Copy)]
enum GmSourceKind {
    Melodic,
    Percussion,
}

#[derive(Default, Clone, Copy)]
struct GmSourceCounters {
    requests: u64,
    hits: u64,
    misses: u64,
    bypasses: u64,
    generated: u64,
    insertions: u64,
    skipped_capacity: u64,
    skipped_oversize: u64,
    generated_channel_frames: u64,
    reused_channel_frames: u64,
}

#[derive(Default)]
struct GmSourceCache {
    entries: std::collections::BTreeMap<GmSourceKey, std::sync::Arc<PositionedAudio>>,
    payload_bytes: u64,
    peak_payload_bytes: u64,
    max_entries: usize,
    max_payload_bytes: u64,
    max_entry_bytes: u64,
    melodic: GmSourceCounters,
    percussion: GmSourceCounters,
}

impl GmSourceCache {
    fn new() -> Self {
        Self::with_limits(
            GM_SOURCE_CACHE_MAX_ENTRIES,
            GM_SOURCE_CACHE_MAX_PAYLOAD_BYTES,
            GM_SOURCE_CACHE_MAX_ENTRY_BYTES,
        )
    }

    fn with_limits(max_entries: usize, max_payload_bytes: u64, max_entry_bytes: u64) -> Self {
        Self {
            max_entries,
            max_payload_bytes,
            max_entry_bytes,
            ..Self::default()
        }
    }

    fn counters_mut(&mut self, kind: GmSourceKind) -> &mut GmSourceCounters {
        match kind {
            GmSourceKind::Melodic => &mut self.melodic,
            GmSourceKind::Percussion => &mut self.percussion,
        }
    }

    fn get_or_generate(
        &mut self,
        key: GmSourceKey,
        generate: impl FnOnce() -> Result<std::sync::Arc<PositionedAudio>, String>,
    ) -> Result<std::sync::Arc<PositionedAudio>, String> {
        let kind = key.kind();
        let counters = self.counters_mut(kind);
        counters.requests = counters.requests.saturating_add(1);
        if let Some(audio) = self.entries.get(&key).cloned() {
            let channel_frames = u64::try_from(audio.buffer().channel_count())
                .ok()
                .and_then(|channels| (audio.buffer().frame_count() as u64).checked_mul(channels))
                .unwrap_or(u64::MAX);
            let counters = self.counters_mut(kind);
            counters.hits = counters.hits.saturating_add(1);
            counters.reused_channel_frames = counters
                .reused_channel_frames
                .saturating_add(channel_frames);
            return Ok(audio);
        }

        let expected_bytes = key
            .frames()
            .checked_mul(std::mem::size_of::<Sample>() as u64);
        let skip = match expected_bytes {
            None => Some(false),
            Some(bytes) if bytes > self.max_entry_bytes => Some(false),
            Some(_) if self.entries.len() >= self.max_entries => Some(true),
            Some(bytes)
                if self
                    .payload_bytes
                    .checked_add(bytes)
                    .is_none_or(|total| total > self.max_payload_bytes) =>
            {
                Some(true)
            }
            Some(_) => None,
        };
        let counters = self.counters_mut(kind);
        if let Some(capacity_limited) = skip {
            counters.bypasses = counters.bypasses.saturating_add(1);
            if capacity_limited {
                counters.skipped_capacity = counters.skipped_capacity.saturating_add(1);
            } else {
                counters.skipped_oversize = counters.skipped_oversize.saturating_add(1);
            }
        } else {
            counters.misses = counters.misses.saturating_add(1);
        }

        let audio = generate()?;
        let channel_frames = u64::try_from(audio.buffer().channel_count())
            .ok()
            .and_then(|channels| (audio.buffer().frame_count() as u64).checked_mul(channels));
        let counters = self.counters_mut(kind);
        counters.generated = counters.generated.saturating_add(1);
        if let Some(channel_frames) = channel_frames {
            counters.generated_channel_frames = counters
                .generated_channel_frames
                .saturating_add(channel_frames);
        }

        if skip.is_none()
            && audio.start() == FramePosition::new(0)
            && audio.buffer().channel_count() == 1
            && audio.buffer().frame_count() as u64 == key.frames()
        {
            let actual_bytes = channel_frames
                .and_then(|samples| samples.checked_mul(std::mem::size_of::<Sample>() as u64));
            if let Some(bytes) = actual_bytes.filter(|bytes| *bytes <= self.max_entry_bytes) {
                if let Some(total) = self.payload_bytes.checked_add(bytes) {
                    if self.entries.len() < self.max_entries && total <= self.max_payload_bytes {
                        self.payload_bytes = total;
                        self.peak_payload_bytes = self.peak_payload_bytes.max(total);
                        self.entries.insert(key, audio.clone());
                        let counters = self.counters_mut(kind);
                        counters.insertions = counters.insertions.saturating_add(1);
                    }
                }
            }
        }
        Ok(audio)
    }

    fn report_profile(&self) {
        macro_rules! report {
            ($name:literal, $value:expr) => {
                crate::profile::count($name, $value)
            };
        }
        report!("gm_source_melodic_requests", self.melodic.requests);
        report!("gm_source_melodic_hits", self.melodic.hits);
        report!("gm_source_melodic_misses", self.melodic.misses);
        report!("gm_source_melodic_bypasses", self.melodic.bypasses);
        report!("gm_source_melodic_generated", self.melodic.generated);
        report!("gm_source_melodic_insertions", self.melodic.insertions);
        report!(
            "gm_source_melodic_skipped_capacity",
            self.melodic.skipped_capacity
        );
        report!(
            "gm_source_melodic_skipped_oversize",
            self.melodic.skipped_oversize
        );
        report!(
            "gm_source_melodic_generated_channel_frames",
            self.melodic.generated_channel_frames
        );
        report!(
            "gm_source_melodic_reused_channel_frames",
            self.melodic.reused_channel_frames
        );
        report!("gm_source_percussion_requests", self.percussion.requests);
        report!("gm_source_percussion_hits", self.percussion.hits);
        report!("gm_source_percussion_misses", self.percussion.misses);
        report!("gm_source_percussion_bypasses", self.percussion.bypasses);
        report!("gm_source_percussion_generated", self.percussion.generated);
        report!(
            "gm_source_percussion_insertions",
            self.percussion.insertions
        );
        report!(
            "gm_source_percussion_skipped_capacity",
            self.percussion.skipped_capacity
        );
        report!(
            "gm_source_percussion_skipped_oversize",
            self.percussion.skipped_oversize
        );
        report!(
            "gm_source_percussion_generated_channel_frames",
            self.percussion.generated_channel_frames
        );
        report!(
            "gm_source_percussion_reused_channel_frames",
            self.percussion.reused_channel_frames
        );
        report!("gm_source_cache_entries", self.entries.len() as u64);
        report!(
            "gm_source_cache_peak_payload_bytes",
            self.peak_payload_bytes
        );
    }
}

enum VoiceAudio {
    Owned(PositionedAudio),
    Shared(std::sync::Arc<PositionedAudio>),
}

impl VoiceAudio {
    fn buffer(&self) -> &functone_core::AudioBuffer {
        match self {
            Self::Owned(audio) => audio.buffer(),
            Self::Shared(audio) => audio.buffer(),
        }
    }
}

struct PositionedVoiceAudio {
    start: FramePosition,
    audio: VoiceAudio,
}

impl PositionedVoiceAudio {
    fn buffer(&self) -> &functone_core::AudioBuffer {
        match &self.audio {
            VoiceAudio::Owned(audio) => audio.buffer(),
            VoiceAudio::Shared(audio) => audio.buffer(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PreflightSummary {
    pub expanded_notes: Option<u64>,
    pub expanded_sample_placements: Option<u64>,
    pub maximum_gate_polyphony: Option<u64>,
    pub renderer_count: Option<u64>,
    pub voice_graph_count: Option<u64>,
    pub output_frames: Option<u64>,
    pub output_channels: Option<usize>,
    pub renderer_output_frames: Option<u64>,
    pub voice_graph_node_frames: Option<u64>,
    pub harmonic_stack_partial_frames: Option<u64>,
    pub formant_frames: Option<u64>,
    pub intermediate_channel_frames: Option<u64>,
    pub sample_rate: u32,
    /// Exact top-level Audio dimensions available only for the supported
    /// Sequence Composition preflight path. Not part of the public report.
    pub node_audio_dimensions: Option<std::collections::BTreeMap<NodeId, (i64, i64, usize)>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FrameRange {
    pub(crate) start: u64,
    pub(crate) end: u64,
}

pub(crate) struct SequenceRenderOptions {
    pub(crate) format: PcmFormat,
    pub(crate) prepared_samples: Option<PreparedSamples>,
    pub(crate) preview_range: Option<FrameRange>,
    pub(crate) node_output: Option<(String, String)>,
    pub(crate) cache_dir: Option<std::path::PathBuf>,
    pub(crate) cache_max_bytes: Option<u64>,
    pub(crate) plugin_authorization: crate::plugin::PluginAuthorization,
}

impl FrameRange {
    fn frame_count(self) -> u64 {
        self.end - self.start
    }
}

struct CompositionEstimate {
    output_frames: u64,
    output_channels: usize,
    intermediate_channel_frames: u64,
    harmonic_partial_frames: u64,
    node_audio_dimensions: std::collections::BTreeMap<NodeId, (i64, i64, usize)>,
}

#[derive(Clone)]
struct ExpandedSample {
    start: FramePosition,
    asset: AssetId,
    amplitude_scale: f64,
}

#[derive(Clone)]
struct SampleTransform {
    offset: Rational,
    scale: Rational,
    amplitude_scale: f64,
    swing: Option<SwingTransform>,
    amplitude_ramps: Vec<AmplitudeRampTransform>,
}

#[derive(Clone, Copy)]
struct SwingTransform {
    origin: Rational,
    scale: Rational,
    subdivision: SwingSubdivision,
    ratio: Rational,
}

#[derive(Clone, Copy)]
struct AmplitudeRampTransform {
    origin: Rational,
    scale: Rational,
    span: Rational,
    start: f64,
    end: f64,
}

enum AmplitudeTransform {
    Scale(f64),
    Ramp(AmplitudeRampTransform),
}

struct SampleRendererPlan {
    placements: Vec<ExpandedSample>,
    end_frame: u64,
    channels: usize,
}

pub(crate) struct PreparedSamples {
    assets: std::collections::BTreeMap<AssetId, ResolvedAsset>,
    renderers: std::collections::BTreeMap<NodeId, SampleRendererPlan>,
    dimensions: std::collections::BTreeMap<NodeId, (i64, i64, usize)>,
    placement_count: u64,
    decoded_channel_frames: u64,
    placement_buffer_channel_frames: u64,
    sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug)]
enum PlannedPitch {
    FrequencyHz(f64),
    GmPercussion(u8),
}

#[derive(Clone, Debug)]
struct ProjectScheduledNote {
    start_frame: FramePosition,
    note_end_frame: FramePosition,
    gate_end_frame: FramePosition,
    pitch: PlannedPitch,
    amplitude: f64,
    pan: Option<f64>,
    envelope: Option<EarlySequenceEnvelope>,
    pitch_curve: Option<Vec<PlannedPitchCurvePoint>>,
    formant_curve: Option<Vec<PlannedFormantCurvePoint>>,
    amplitude_curve: Option<Vec<PlannedAmplitudeCurvePoint>>,
}

#[derive(Clone, Copy, Debug)]
struct PlannedPitchCurvePoint {
    at_gate_fraction: Rational,
    frame_offset: u64,
    ratio: f64,
    interpolation: ControlInterpolation,
}

#[derive(Clone, Debug)]
struct PlannedFormantCurvePoint {
    at_gate_fraction: Rational,
    frame_offset: u64,
    formants: Vec<functone_project::model::FormantSynthFormant>,
}

#[derive(Clone, Copy, Debug)]
struct PlannedAmplitudeCurvePoint {
    at_gate_fraction: Rational,
    frame_offset: u64,
    gain: f64,
    interpolation: ControlInterpolation,
}

#[derive(Clone)]
struct ProjectNoteEnvelopeOverrides {
    attack_frames: Option<u64>,
    release_frames: Option<u64>,
    pitch_curve: Option<Vec<EarlyPitchCurvePoint>>,
    formant_curve: Option<Vec<EarlyFormantCurvePoint>>,
    amplitude_curve: Option<Vec<EarlyAmplitudeCurvePoint>>,
}

#[derive(Clone)]
struct ExpandedProjectNote {
    note: ProjectNoteEvent,
    source_sequence: SequenceId,
    authored_start: Rational,
    instance_path: Vec<SequenceOccurrencePathStep>,
    attack_frames_override: Option<u64>,
    release_frames_override: Option<u64>,
    pitch_curve_override: Option<Vec<EarlyPitchCurvePoint>>,
    formant_curve_override: Option<Vec<EarlyFormantCurvePoint>>,
    amplitude_curve_override: Option<Vec<EarlyAmplitudeCurvePoint>>,
}

#[derive(Clone)]
struct SequenceOccurrencePathStep {
    parent_sequence: SequenceId,
    instance_id: String,
    sequence_id: SequenceId,
    repeat_index: u32,
}

/// MIDI-facing projection of one top-level Sequence Renderer. Audio DSP is
/// deliberately not evaluated while preparing this interchange view.
pub(crate) struct MidiExportPart {
    pub renderer_id: String,
    pub kind: &'static str,
    pub program_number: Option<u8>,
    pub channel: u8,
    pub notes: Vec<MidiNote>,
}

pub(crate) struct PreparedMidiExport {
    pub song: MidiSong,
    pub sample_rate: u32,
    /// One optional MIDI Program Change per `song.tracks` entry.
    pub track_programs: Vec<Option<u8>>,
    pub parts: Vec<MidiExportPart>,
    pub losses: Vec<String>,
}

/// Expand and plan the selected Early CLI Sequence Project using the same
/// transforms and tempo/tuning lowering as the audio preflight, then project
/// renderable note data into the existing MIDI model. This function performs
/// validation/preflight only; it never constructs or renders Audio buffers.
pub(crate) fn prepare_midi_export(
    input: &[u8],
    project_path: &str,
    graph_id: &str,
    output_id: &str,
    limits: &ResourceLimits,
) -> Result<PreparedMidiExport, String> {
    let _ = validate_project_and_samples(input, project_path, graph_id, output_id, limits)?;
    let project =
        read_early_sequence_composition_project(input, JsonLimits::default(), graph_id, output_id)
            .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or("settings.sample_rate must be positive")?;
    let tempo = lower_tempo_map(&project.tempo_map, rate)?;
    let tuning = lower_tuning(&project.tuning)?;
    let reachable = reachable_composition_nodes(&project)?;
    let mut melodic = Vec::<MidiExportPart>::new();
    let mut percussion_notes = Vec::<MidiNote>::new();
    let mut losses = Vec::new();
    let mut expanded_total = 0_u64;

    for (renderer_id, renderer) in &project.renderers {
        if !reachable.contains(renderer_id) {
            continue;
        }
        project.sequences.get(&renderer.sequence).ok_or_else(|| {
            format!("Sequence Renderer `{renderer_id}` references missing Sequence")
        })?;
        let remaining = limits
            .expanded_notes
            .checked_sub(expanded_total)
            .ok_or("expanded Note budget accounting is inconsistent")?;
        let expanded = expand_sequence(
            &project,
            &renderer.sequence,
            remaining,
            expanded_total,
            limits.expanded_notes,
        )?;
        expanded_total = expanded_total
            .checked_add(expanded.len() as u64)
            .ok_or("expanded Note count overflow")?;
        let plans = plan_project_sequence(
            &expanded
                .iter()
                .map(|item| item.note.clone())
                .collect::<Vec<_>>(),
            &expanded
                .iter()
                .map(|item| ProjectNoteEnvelopeOverrides {
                    attack_frames: item.attack_frames_override,
                    release_frames: item.release_frames_override,
                    pitch_curve: item.pitch_curve_override.clone(),
                    formant_curve: item.formant_curve_override.clone(),
                    amplitude_curve: item.amplitude_curve_override.clone(),
                })
                .collect::<Vec<_>>(),
            renderer.envelope,
            renderer.amplitude_scale.get(),
            &tempo,
            &tuning,
            rate,
        )?;
        let voice = project
            .voice_graphs
            .get(&renderer.voice_graph)
            .ok_or_else(|| format!("Voice Graph `{}` is missing", renderer.voice_graph))?;
        let voice_reachable = reachable_voice_nodes(voice, &renderer.voice_output)?;
        let (kind, program_number) =
            identify_midi_voice(voice, &voice_reachable, &renderer.voice_arguments);
        let gm_source_count = voice_reachable
            .iter()
            .filter_map(|node_id| voice.nodes.get(node_id))
            .filter(|node| matches!(node, NodeDefinition::Primitive(primitive) if matches!(primitive.operation.as_str(), "gm_instrument" | "gm_percussion")))
            .count();
        if voice_reachable
            .iter()
            .filter_map(|node_id| voice.nodes.get(node_id))
            .any(|node| matches!(node, NodeDefinition::Primitive(primitive) if primitive.operation.as_str() == "formant_synth"))
        {
            losses.push(format!(
                "renderer `{renderer_id}` FormantSynth source and its Formant keyframes are not represented in MIDI"
            ));
        }
        if gm_source_count == 1 && voice_reachable.len() != 1 {
            losses.push(format!(
                "renderer `{renderer_id}` Voice Graph includes DSP or routing Nodes that are not represented in MIDI"
            ));
        }
        let channel = if kind == "gm_percussion" { 9 } else { 0 };
        let mut notes = Vec::with_capacity(expanded.len());
        for (item, plan) in expanded.iter().zip(plans) {
            if item.note.duration != item.note.gate {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` has Duration {} and Gate {}; MIDI Note Off can represent Gate only",
                    item.note.id, item.note.duration, item.note.gate
                ));
            }
            if item.note.pan.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` Pan is not represented in MIDI",
                    item.note.id
                ));
            }
            if renderer.envelope.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Voice Envelope is not represented in MIDI"
                ));
            }
            if item.release_frames_override.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` release_frames override is not represented in MIDI",
                    item.note.id
                ));
            }
            if item.attack_frames_override.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` attack_frames override is not represented in MIDI",
                    item.note.id
                ));
            }
            if item.pitch_curve_override.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` Pitch Curve is not represented in MIDI",
                    item.note.id
                ));
            }
            if item.formant_curve_override.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` Formant Curve is not represented in MIDI",
                    item.note.id
                ));
            }
            if item.amplitude_curve_override.is_some() {
                losses.push(format!(
                    "renderer `{renderer_id}` Note `{}` Amplitude Curve is not represented in MIDI",
                    item.note.id
                ));
            }
            let pitch = match plan.pitch {
                PlannedPitch::FrequencyHz(frequency) => RuntimePitch::Hertz(frequency),
                PlannedPitch::GmPercussion(number) => {
                    RuntimePitch::Hertz(440.0 * 2.0f64.powf((f64::from(number) - 69.0) / 12.0))
                }
            };
            let note_event = RuntimeNoteEvent::new(
                BeatPosition::new(item.note.start),
                BeatDuration::new(item.note.duration)
                    .map_err(|error| format!("MIDI Note Duration is invalid: {error:?}"))?,
                BeatDuration::new(item.note.gate)
                    .map_err(|error| format!("MIDI Note Gate is invalid: {error:?}"))?,
                pitch,
                plan.amplitude,
            )
            .map_err(|error| {
                format!(
                    "cannot represent Note `{}` in MIDI: {error:?}",
                    item.note.id
                )
            })?;
            let (key, velocity) = match plan.pitch {
                PlannedPitch::GmPercussion(number) => {
                    if !(35..=81).contains(&number) {
                        return Err(format!(
                            "renderer `{renderer_id}` has GM percussion Note {number} outside 35..=81"
                        ));
                    }
                    let velocity = (plan.amplitude.clamp(0.0, 1.0) * 127.0).round_ties_even() as u8;
                    (number, velocity)
                }
                PlannedPitch::FrequencyHz(frequency) => {
                    let midi_float = 69.0 + 12.0 * (frequency / 440.0).log2();
                    let nearest = midi_float.round_ties_even();
                    if !(0.0..=127.0).contains(&nearest) {
                        return Err(format!(
                            "renderer `{renderer_id}` Note pitch is outside MIDI range"
                        ));
                    }
                    let velocity = (plan.amplitude.clamp(0.0, 1.0) * 127.0).round_ties_even() as u8;
                    (nearest as u8, velocity)
                }
            };
            if velocity == 0 {
                return Err(format!(
                    "renderer `{renderer_id}` Note `{}` maps to MIDI velocity 0, which MIDI interprets as Note Off; no MIDI was written",
                    item.note.id
                ));
            }
            let midi_note = MidiNote {
                event: note_event,
                track: 0,
                channel,
                note_number: key,
                velocity,
                note_off_velocity: 0,
            };
            if kind == "gm_percussion" {
                percussion_notes.push(midi_note);
            } else {
                notes.push(midi_note);
            }
        }
        if !notes.is_empty() {
            if kind == "unknown" {
                losses.push(format!(
                    "renderer `{renderer_id}` Voice Graph has no single identifiable GM Instrument; MIDI playback defaults to Program 0"
                ));
            }
            melodic.push(MidiExportPart {
                renderer_id: renderer_id.to_string(),
                kind,
                program_number,
                channel: 0,
                notes,
            });
        }
    }
    for node_id in &reachable {
        let node = &project.graph.nodes[node_id];
        if let NodeDefinition::Primitive(primitive) = node {
            if primitive.operation.as_str() == "mix_matrix" {
                if !mix_matrix_is_unity(primitive.parameters.get("matrix")) {
                    losses
                        .push("composition Mix Matrix gain/pan is not represented in MIDI".into());
                }
            } else if !matches!(
                primitive.operation.as_str(),
                "sequence_renderer" | "sample_renderer"
            ) {
                losses.push(format!(
                    "composition operation `{}` is not represented in MIDI",
                    primitive.operation
                ));
            }
        }
    }
    for (renderer_id, renderer) in &project.sample_renderers {
        if !reachable.contains(renderer_id) {
            continue;
        }
        if project
            .sample_placements
            .get(&renderer.sequence)
            .is_some_and(|placements| !placements.is_empty())
        {
            losses.push(format!(
                "Sample Renderer `{renderer_id}` uses external Audio Assets and is omitted from MIDI"
            ));
        }
    }

    let channels = [0_u8, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15];
    if melodic.len() > channels.len() {
        return Err(format!(
            "MIDI export requires {} melodic channels, but only 15 are available outside Channel 10",
            melodic.len()
        ));
    }
    let mut tracks = Vec::with_capacity(melodic.len() + usize::from(!percussion_notes.is_empty()));
    let mut track_programs = Vec::with_capacity(tracks.capacity());
    for (index, part) in melodic.iter_mut().enumerate() {
        part.channel = channels[index];
        for note in &mut part.notes {
            note.channel = part.channel;
            note.track = index;
        }
        tracks.push(MidiTrack {
            name: Some(part.renderer_id.clone()),
            notes: part.notes.clone(),
        });
        track_programs.push(part.program_number);
    }
    let mut parts = melodic;
    if !percussion_notes.is_empty() {
        let track_index = tracks.len();
        for note in &mut percussion_notes {
            note.channel = 9;
            note.track = track_index;
        }
        tracks.push(MidiTrack {
            name: Some("gm_percussion".to_owned()),
            notes: percussion_notes.clone(),
        });
        track_programs.push(None);
        parts.push(MidiExportPart {
            renderer_id: "gm_percussion".to_owned(),
            kind: "gm_percussion",
            program_number: None,
            channel: 9,
            notes: percussion_notes,
        });
    }
    let song = MidiSong {
        ppq: 480,
        tracks,
        tempo,
        diagnostics: Vec::new(),
    };
    Ok(PreparedMidiExport {
        song,
        sample_rate: rate.get(),
        track_programs,
        parts,
        losses,
    })
}

fn reachable_composition_nodes(
    project: &EarlySequenceCompositionProject,
) -> Result<std::collections::BTreeSet<NodeId>, String> {
    fn visit(
        project: &EarlySequenceCompositionProject,
        node_id: &NodeId,
        visited: &mut std::collections::BTreeSet<NodeId>,
    ) -> Result<(), String> {
        if !visited.insert(node_id.clone()) {
            return Ok(());
        }
        let node = project
            .graph
            .nodes
            .get(node_id)
            .ok_or_else(|| format!("Graph references missing Node `{node_id}`"))?;
        let mut sources = Vec::new();
        let mut push_signal = |signal: &SignalBinding| {
            if let SignalBinding::NodeOutput(reference) = signal {
                sources.push(reference.node.clone());
            }
        };
        match node {
            NodeDefinition::Primitive(primitive) => {
                for binding in primitive.inputs.values() {
                    match binding {
                        PrimitiveInputBinding::Single(signal) => push_signal(signal),
                        PrimitiveInputBinding::Multiple(signals) => {
                            for signal in signals {
                                push_signal(signal);
                            }
                        }
                    }
                }
            }
            NodeDefinition::GraphInstance(instance) => {
                for signal in instance.inputs.values() {
                    push_signal(signal);
                }
            }
            NodeDefinition::SequenceRenderer(_) | NodeDefinition::SampleRenderer(_) => {}
        }
        for source in sources {
            visit(project, &source, visited)?;
        }
        Ok(())
    }
    let output = project
        .graph
        .outputs
        .get(&project.output_id)
        .ok_or_else(|| format!("Graph Output `{}` is missing", project.output_id))?;
    let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
        return Err("selected Graph Output is not a Node Output".into());
    };
    let mut visited = std::collections::BTreeSet::new();
    visit(project, &source.node, &mut visited)?;
    Ok(visited)
}

fn mix_matrix_is_unity(binding: Option<&StaticBinding>) -> bool {
    fn all_ones(value: &TypedLiteral) -> bool {
        match value {
            TypedLiteral::F64(value) => value.get() == 1.0,
            TypedLiteral::I32(value) => *value == 1,
            TypedLiteral::U32(value) => *value == 1,
            TypedLiteral::I64(value) => *value == 1,
            TypedLiteral::U64(value) => *value == 1,
            TypedLiteral::Rational(value) => value.numerator() == 1 && value.denominator() == 1,
            TypedLiteral::Array(values) => !values.is_empty() && values.iter().all(all_ones),
            _ => false,
        }
    }
    matches!(binding, Some(StaticBinding::Literal(LiteralValue::Typed(value))) if all_ones(value))
}

fn reachable_voice_nodes(
    graph: &GraphDefinition,
    output_id: &functone_project::model::OutputPortId,
) -> Result<std::collections::BTreeSet<NodeId>, String> {
    fn visit(
        graph: &GraphDefinition,
        node_id: &NodeId,
        visited: &mut std::collections::BTreeSet<NodeId>,
    ) -> Result<(), String> {
        if !visited.insert(node_id.clone()) {
            return Ok(());
        }
        let node = graph
            .nodes
            .get(node_id)
            .ok_or_else(|| format!("Voice Graph references missing Node `{node_id}`"))?;
        if let NodeDefinition::Primitive(primitive) = node {
            for binding in primitive.inputs.values() {
                match binding {
                    PrimitiveInputBinding::Single(SignalBinding::NodeOutput(reference)) => {
                        visit(graph, &reference.node, visited)?;
                    }
                    PrimitiveInputBinding::Multiple(signals) => {
                        for signal in signals {
                            if let SignalBinding::NodeOutput(reference) = signal {
                                visit(graph, &reference.node, visited)?;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    let output = graph
        .outputs
        .get(output_id)
        .ok_or_else(|| format!("Voice Graph Output `{output_id}` is missing"))?;
    let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
        return Err("Voice Graph Output is not a Node Output".into());
    };
    let mut visited = std::collections::BTreeSet::new();
    visit(graph, &source.node, &mut visited)?;
    Ok(visited)
}

fn identify_midi_voice(
    graph: &GraphDefinition,
    reachable: &std::collections::BTreeSet<NodeId>,
    arguments: &std::collections::BTreeMap<ParameterId, StaticBinding>,
) -> (&'static str, Option<u8>) {
    let mut instruments = Vec::new();
    let mut percussion = 0_u8;
    for node in reachable
        .iter()
        .filter_map(|node_id| graph.nodes.get(node_id))
    {
        let NodeDefinition::Primitive(primitive) = node else {
            continue;
        };
        match primitive.operation.as_str() {
            "gm_instrument" => {
                let Some(binding) = primitive.parameters.get("program_number") else {
                    continue;
                };
                let value = match binding {
                    StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(value))) => {
                        Some(*value)
                    }
                    StaticBinding::Parameter(id) => {
                        arguments.get(id).and_then(|argument| match argument {
                            StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(
                                value,
                            ))) => Some(*value),
                            _ => None,
                        })
                    }
                    _ => None,
                };
                if let Some(value) = value.filter(|value| (1..=128).contains(value)) {
                    instruments.push((value - 1) as u8);
                }
            }
            "gm_percussion" => percussion = percussion.saturating_add(1),
            _ => {}
        }
    }
    match (instruments.as_slice(), percussion) {
        ([program], 0) => ("gm_instrument", Some(*program)),
        ([], 1) => ("gm_percussion", None),
        _ => ("unknown", None),
    }
}

impl ProjectScheduledNote {
    fn note_duration_frames(&self) -> FrameCount {
        FrameCount::new((self.note_end_frame.get() as i128 - self.start_frame.get() as i128) as u64)
    }

    fn gate_duration_frames(&self) -> FrameCount {
        FrameCount::new((self.gate_end_frame.get() as i128 - self.start_frame.get() as i128) as u64)
    }
}

/// Validate the renderable Early CLI subset and compute bounded render-plan
/// estimates without invoking AudioGraph::render or allocating audio buffers.
pub(crate) fn validate_project_and_samples(
    input: &[u8],
    project_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
) -> Result<(PreflightSummary, PreparedSamples), String> {
    validate_project_selection_and_samples(
        input,
        project_path,
        graph_name,
        output_name,
        None,
        limits,
    )
}

pub(crate) fn validate_node_output_and_samples(
    input: &[u8],
    project_path: &str,
    graph_name: &str,
    output_name: &str,
    node_name: &str,
    port_name: &str,
    limits: &ResourceLimits,
) -> Result<(PreflightSummary, PreparedSamples), String> {
    if port_name != "audio" {
        return Err(format!(
            "Node Output Port `{port_name}` is unavailable or not Audio"
        ));
    }
    let node_id: NodeId = node_name
        .parse()
        .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
    validate_project_selection_and_samples(
        input,
        project_path,
        graph_name,
        output_name,
        Some(node_id),
        limits,
    )
}

fn validate_project_selection_and_samples(
    input: &[u8],
    project_path: &str,
    graph_name: &str,
    output_name: &str,
    selected_node: Option<NodeId>,
    limits: &ResourceLimits,
) -> Result<(PreflightSummary, PreparedSamples), String> {
    let _read = crate::profile::scope("preflight_project_reader_parse_and_model");
    let project = read_early_sequence_composition_project(
        input,
        JsonLimits::default(),
        graph_name,
        output_name,
    )
    .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
    drop(_read);
    let _phase = crate::profile::scope("preflight_plan_and_sample_prepare");
    if let Some(node_id) = &selected_node {
        let definition = project
            .graph
            .nodes
            .get(node_id)
            .ok_or_else(|| format!("Graph `{graph_name}` has no Node `{node_id}`"))?;
        if matches!(definition, NodeDefinition::GraphInstance(_)) {
            return Err(format!(
                "Node `{node_id}` is unsupported in the Early CLI composition subset"
            ));
        }
    }
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let tuning = lower_tuning(&project.tuning)?;
    let tempo = lower_tempo_map(&project.tempo_map, rate)?;
    let samples = prepare_sample_renderers(&project, &tempo, project_path, rate, limits)?;

    let mut expanded_notes = 0_u64;
    let mut renderer_output_frames = 0_u64;
    let mut voice_graph_node_frames = 0_u64;
    let mut maximum_gate_polyphony = 0_u64;
    let mut part_dimensions = std::collections::BTreeMap::new();
    let mut total_harmonic_partial_frames = 0_u64;
    let mut total_formant_frames = 0_u64;
    let mut amplitude_curve_channel_frames = 0_u64;
    let mut project_gate_events = Vec::new();
    for (renderer_id, renderer) in &project.renderers {
        let authored = project.sequences.get(&renderer.sequence).ok_or_else(|| {
            format!(
                "Sequence Renderer `{renderer_id}` references missing Sequence `{}`",
                renderer.sequence
            )
        })?;
        let remaining_notes = limits
            .expanded_notes
            .checked_sub(expanded_notes)
            .ok_or_else(|| "expanded Note budget accounting is inconsistent".to_owned())?;
        let expanded = expand_sequence(
            &project,
            &renderer.sequence,
            remaining_notes,
            expanded_notes,
            limits.expanded_notes,
        )?;
        expanded_notes = expanded_notes
            .checked_add(expanded.len() as u64)
            .ok_or_else(|| "expanded Note count overflow".to_owned())?;
        if expanded_notes > limits.expanded_notes {
            return Err(format!(
                "Resource limit exceeded: expanded_notes requires {expanded_notes} Notes (limit {})",
                limits.expanded_notes
            ));
        }
        let plans = plan_project_sequence(
            &expanded
                .iter()
                .map(|item| item.note.clone())
                .collect::<Vec<_>>(),
            &expanded
                .iter()
                .map(|item| ProjectNoteEnvelopeOverrides {
                    attack_frames: item.attack_frames_override,
                    release_frames: item.release_frames_override,
                    pitch_curve: item.pitch_curve_override.clone(),
                    formant_curve: item.formant_curve_override.clone(),
                    amplitude_curve: item.amplitude_curve_override.clone(),
                })
                .collect::<Vec<_>>(),
            renderer.envelope,
            renderer.amplitude_scale.get(),
            &tempo,
            &tuning,
            rate,
        )?;
        if renderer.output_channels == 1 && plans.iter().any(|plan| plan.pan.is_some()) {
            return Err(format!(
                "Sequence Renderer `{renderer_id}` Note Pan requires output_channels=2"
            ));
        }
        let logical_frames = tempo
            .frames_between(BeatPosition::zero(), BeatPosition::new(authored.length))
            .map_err(|error| format!("Sequence length conversion failed: {error:?}"))?
            .get();
        if logical_frames > limits.output_frames {
            return Err(format!(
                "Resource limit exceeded: output_frames requires {logical_frames} frames (limit {})",
                limits.output_frames
            ));
        }
        preflight(
            &plans,
            project
                .voice_graphs
                .get(&renderer.voice_graph)
                .ok_or_else(|| format!("Voice Graph `{}` is missing", renderer.voice_graph))?
                .nodes
                .len(),
            limits,
        )?;
        let voice_graph = &project.voice_graphs[&renderer.voice_graph];
        let harmonic_partials = voice_harmonic_partials(voice_graph)?;
        let mut part_end = logical_frames;
        for plan in &plans {
            validate_pitch_voice_compatibility(plan, voice_graph)?;
            if let PlannedPitch::FrequencyHz(frequency) = plan.pitch {
                if !frequency.is_finite()
                    || frequency <= 0.0
                    || frequency >= f64::from(rate.get()) / 2.0
                {
                    return Err(format!(
                        "resolved Note frequency {frequency} Hz is outside the supported range"
                    ));
                }
            }
            let gate = plan.gate_duration_frames().get();
            if gate == 0 {
                return Err("Note Gate rounds to zero sample frames at this tempo".into());
            }
            let voice_frames = gate
                .checked_add(plan.envelope.map_or(0, |env| env.release_frames))
                .and_then(|frames| frames.checked_add(u64::from(plan.envelope.is_some())))
                .ok_or_else(|| "Voice render length overflow".to_owned())?;
            if plan.amplitude_curve.is_some() {
                amplitude_curve_channel_frames = amplitude_curve_channel_frames
                    .checked_add(
                        voice_frames
                            .checked_mul(u64::from(renderer.output_channels))
                            .ok_or("Amplitude Curve output frame estimate overflow")?,
                    )
                    .ok_or("Amplitude Curve output frame estimate overflow")?;
            }
            let end = u64::try_from(plan.start_frame.get() as i128 + voice_frames as i128)
                .map_err(|_| "Voice end frame exceeds supported range".to_owned())?;
            part_end = part_end.max(end);
            voice_graph_node_frames = voice_graph_node_frames
                .checked_add(
                    voice_frames
                        .checked_mul(voice_graph.nodes.len() as u64)
                        .ok_or_else(|| "Voice Graph node-frame estimate overflow".to_owned())?,
                )
                .ok_or_else(|| "Voice Graph node-frame estimate overflow".to_owned())?;
            if voice_graph_node_frames > limits.cumulative_voice_graph_node_frames {
                return Err(format!(
                    "Resource limit exceeded: cumulative_voice_graph_node_frames requires {voice_graph_node_frames} node-frames (limit {})",
                    limits.cumulative_voice_graph_node_frames
                ));
            }
            let note_harmonic_partials = harmonic_partials
                .checked_add(pitch_curve_gm_partial_count(
                    voice_graph,
                    &renderer.voice_arguments,
                    plan,
                )?)
                .ok_or_else(|| "HarmonicStack partial count overflow".to_owned())?;
            let harmonic_work = voice_frames
                .checked_mul(note_harmonic_partials)
                .ok_or_else(|| "HarmonicStack partial-frame estimate overflow".to_owned())?;
            total_harmonic_partial_frames = total_harmonic_partial_frames
                .checked_add(harmonic_work)
                .ok_or_else(|| "HarmonicStack partial-frame estimate overflow".to_owned())?;
            if total_harmonic_partial_frames > limits.harmonic_stack_partial_frames {
                return Err(format!(
                    "Resource limit exceeded: harmonic_stack_partial_frames requires {total_harmonic_partial_frames} (limit {})",
                    limits.harmonic_stack_partial_frames
                ));
            }
            let formant_work = voice_formant_work(voice_graph, voice_frames, plan)?;
            total_formant_frames = total_formant_frames
                .checked_add(formant_work)
                .ok_or("FormantSynth work estimate overflow")?;
            if total_formant_frames > limits.formant_frames {
                return Err(format!(
                    "Resource limit exceeded: formant_frames requires {total_formant_frames} (limit {})",
                    limits.formant_frames
                ));
            }
            let _ = render_voice_graph(
                voice_graph,
                &renderer.voice_arguments,
                renderer.voice_output.as_str(),
                plan,
                rate,
                gate,
                voice_frames,
                plan.envelope,
                renderer.output_channels as usize,
                true,
                limits,
                None,
                &crate::plugin::PluginAuthorization::default(),
            )?;
        }
        if part_end > limits.output_frames {
            return Err(format!(
                "Resource limit exceeded: output_frames requires {part_end} frames (limit {})",
                limits.output_frames
            ));
        }
        renderer_output_frames = renderer_output_frames
            .checked_add(part_end)
            .ok_or_else(|| "aggregate renderer frame estimate overflow".to_owned())?;
        part_dimensions.insert(
            renderer_id.clone(),
            (
                0_i64,
                i64::try_from(part_end)
                    .map_err(|_| "renderer output extent exceeds frame range")?,
                renderer.output_channels as usize,
            ),
        );
        for plan in &plans {
            project_gate_events.push((plan.start_frame.get(), 1_i64));
            project_gate_events.push((plan.gate_end_frame.get(), -1_i64));
        }
    }
    for (id, dimensions) in &samples.dimensions {
        part_dimensions.insert(id.clone(), *dimensions);
    }
    project_gate_events.sort_unstable();
    let mut active = 0_i64;
    for (_, delta) in project_gate_events {
        active += delta;
        maximum_gate_polyphony = maximum_gate_polyphony.max(active as u64);
    }
    if maximum_gate_polyphony > limits.maximum_gate_polyphony {
        return Err(format!(
            "Resource limit exceeded: maximum_gate_polyphony requires {maximum_gate_polyphony} simultaneous Note Gates (limit {})",
            limits.maximum_gate_polyphony
        ));
    }
    renderer_output_frames = renderer_output_frames
        .checked_add(samples.renderers.values().try_fold(0_u64, |sum, plan| {
            sum.checked_add(plan.end_frame)
                .ok_or("aggregate Sample Renderer frame estimate overflow")
        })?)
        .ok_or("aggregate renderer frame estimate overflow")?;
    if renderer_output_frames > limits.renderer_output_frames_sum {
        return Err(format!(
            "Resource limit exceeded: renderer_output_frames_sum requires {renderer_output_frames} frames (limit {})",
            limits.renderer_output_frames_sum
        ));
    }
    let composition = preflight_composition_graph_dimensions(
        &project,
        &part_dimensions,
        rate,
        limits,
        selected_node.as_ref(),
    )?;
    let total_intermediate = composition
        .intermediate_channel_frames
        .checked_add(samples.decoded_channel_frames)
        .and_then(|count| count.checked_add(samples.placement_buffer_channel_frames))
        .and_then(|count| count.checked_add(amplitude_curve_channel_frames))
        .ok_or("intermediate channel-frame estimate overflow")?;
    if total_intermediate > limits.intermediate_channel_frames {
        return Err(format!(
            "Resource limit exceeded: intermediate_channel_frames requires {total_intermediate} (limit {})",
            limits.intermediate_channel_frames
        ));
    }
    let harmonic_stack_partial_frames = total_harmonic_partial_frames
        .checked_add(composition.harmonic_partial_frames)
        .ok_or_else(|| "HarmonicStack partial-frame estimate overflow".to_owned())?;
    if harmonic_stack_partial_frames > limits.harmonic_stack_partial_frames {
        return Err(format!(
            "Resource limit exceeded: harmonic_stack_partial_frames requires {harmonic_stack_partial_frames} (limit {})",
            limits.harmonic_stack_partial_frames
        ));
    }
    let output_frames = Some(composition.output_frames);
    let summary = PreflightSummary {
        expanded_notes: Some(expanded_notes),
        expanded_sample_placements: Some(samples.placement_count),
        maximum_gate_polyphony: Some(maximum_gate_polyphony),
        renderer_count: Some(
            project.renderers.len() as u64 + project.sample_renderers.len() as u64,
        ),
        voice_graph_count: Some(project.voice_graphs.len() as u64),
        output_frames,
        output_channels: Some(composition.output_channels),
        renderer_output_frames: Some(renderer_output_frames),
        voice_graph_node_frames: Some(voice_graph_node_frames),
        harmonic_stack_partial_frames: Some(harmonic_stack_partial_frames),
        formant_frames: Some(total_formant_frames),
        intermediate_channel_frames: Some(total_intermediate),
        sample_rate: rate.get(),
        node_audio_dimensions: Some(composition.node_audio_dimensions),
    };
    Ok((summary, samples))
}

pub(crate) fn render_project(
    input: &[u8],
    project_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
    options: SequenceRenderOptions,
) -> Result<(std::sync::Arc<PositionedAudio>, SampleRate), String> {
    let (mut outputs, rate, _) = render_project_outputs(
        input,
        project_path,
        graph_name,
        output_name,
        limits,
        options,
        None,
    )?;
    Ok((outputs.remove(0), rate))
}

pub(crate) fn render_project_multi(
    input: &[u8],
    project_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
    options: SequenceRenderOptions,
    selections: &[(String, String)],
) -> Result<
    (
        Vec<std::sync::Arc<PositionedAudio>>,
        SampleRate,
        functone_dsp::CacheStats,
    ),
    String,
> {
    if selections.is_empty() {
        return Err("multi-output render requires at least one Node Output".into());
    }
    render_project_outputs(
        input,
        project_path,
        graph_name,
        output_name,
        limits,
        options,
        Some(selections),
    )
}

fn render_project_outputs(
    input: &[u8],
    project_path: &str,
    graph_name: &str,
    output_name: &str,
    limits: &ResourceLimits,
    options: SequenceRenderOptions,
    selections: Option<&[(String, String)]>,
) -> Result<
    (
        Vec<std::sync::Arc<PositionedAudio>>,
        SampleRate,
        functone_dsp::CacheStats,
    ),
    String,
> {
    let SequenceRenderOptions {
        format,
        prepared_samples,
        preview_range,
        node_output,
        cache_dir,
        cache_max_bytes,
        plugin_authorization,
    } = options;
    let _phase = crate::profile::scope("project_reader_parse_and_model");
    let project = read_early_sequence_composition_project(
        input,
        JsonLimits::default(),
        graph_name,
        output_name,
    )
    .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
    drop(_phase);
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let tuning = lower_tuning(&project.tuning)?;
    let tempo = lower_tempo_map(&project.tempo_map, rate)?;
    let _phase = crate::profile::scope("sample_source_prepare_decode_and_preflight");
    crate::profile::count("sequence_definition_count", project.sequences.len() as u64);
    crate::profile::count(
        "sequence_renderer_instance_count",
        project.renderers.len() as u64,
    );
    let samples = match prepared_samples {
        Some(samples) => samples,
        None => prepare_sample_renderers(&project, &tempo, project_path, rate, limits)?,
    };
    drop(_phase);
    if preview_range.is_some()
        && project.graph.nodes.values().any(|node| {
            matches!(node, NodeDefinition::Primitive(primitive) if primitive.operation.as_str() == "reverse")
        })
    {
        return Err("Preview Range does not support composition Reverse because its output depends on future input frames".into());
    }
    let _sample_mix = crate::profile::scope("sample_source_render_and_mix");
    let mut rendered_parts = render_sample_parts(&samples, limits, preview_range)?;
    drop(_sample_mix);
    let mut total_voice_frames = 0_u64;
    let mut total_part_frames = samples.renderers.values().try_fold(0_u64, |sum, plan| {
        sum.checked_add(plan.end_frame)
            .ok_or("aggregate Sample Renderer frame count overflow")
    })?;
    let mut total_project_notes = 0_usize;
    let mut total_harmonic_work = 0_u64;
    let mut gm_source_cache = GmSourceCache::new();
    let host_identity = native_host_identity();
    let binary_identity =
        if cache_dir.is_some() && host_identity.is_some() && preview_range.is_none() {
            native_binary_identity()
        } else {
            None
        };
    let mut persistent_cache = if preview_range.is_none() && cache_dir.is_some() {
        if host_identity.is_none() {
            eprintln!("persistent_sequence_cache disabled: host_runtime_identity_unavailable");
            None
        } else if binary_identity.is_none() {
            eprintln!("persistent_sequence_cache disabled: native_binary_identity_unavailable");
            None
        } else {
            cache_dir.as_deref().map(|directory| {
                crate::persistent_sequence_cache::PersistentSequenceCache::open(
                    directory,
                    cache_max_bytes
                        .unwrap_or(crate::persistent_sequence_cache::DEFAULT_MAX_CACHE_BYTES),
                )
            })
        }
    } else {
        None
    };
    let persistent_cache_open_error = persistent_cache
        .as_ref()
        .and_then(|cache| cache.as_ref().err())
        .cloned();
    let mut persistent_cache = persistent_cache.take().and_then(Result::ok);
    if let Some(error) = persistent_cache_open_error {
        eprintln!("persistent_sequence_cache disabled: {error}");
    }
    for (renderer_id, renderer) in &project.renderers {
        let authored = project.sequences.get(&renderer.sequence).ok_or_else(|| {
            format!(
                "Sequence Renderer `{renderer_id}` references missing Sequence `{}`",
                renderer.sequence
            )
        })?;
        let remaining_notes = limits
            .expanded_notes
            .checked_sub(total_project_notes as u64)
            .ok_or_else(|| "expanded Note budget accounting is inconsistent".to_owned())?;
        let _phase = crate::profile::scope("sequence_instance_expansion");
        let expanded = expand_sequence(
            &project,
            &renderer.sequence,
            remaining_notes,
            total_project_notes as u64,
            limits.expanded_notes,
        )?;
        drop(_phase);
        total_project_notes = total_project_notes
            .checked_add(expanded.len())
            .ok_or("expanded project Note count overflow")?;
        crate::profile::count("expanded_note_count", expanded.len() as u64);
        crate::profile::count("sequence_instance_render_count", 1);
        if total_project_notes as u64 > limits.expanded_notes {
            return Err(format!(
                "Resource limit exceeded: expanded_notes requires {total_project_notes} Notes (limit {})",
                limits.expanded_notes
            ));
        }
        let plans = plan_project_sequence(
            &expanded
                .iter()
                .map(|item| item.note.clone())
                .collect::<Vec<_>>(),
            &expanded
                .iter()
                .map(|item| ProjectNoteEnvelopeOverrides {
                    attack_frames: item.attack_frames_override,
                    release_frames: item.release_frames_override,
                    pitch_curve: item.pitch_curve_override.clone(),
                    formant_curve: item.formant_curve_override.clone(),
                    amplitude_curve: item.amplitude_curve_override.clone(),
                })
                .collect::<Vec<_>>(),
            renderer.envelope,
            renderer.amplitude_scale.get(),
            &tempo,
            &tuning,
            rate,
        )?;
        if renderer.output_channels == 1 && plans.iter().any(|plan| plan.pan.is_some()) {
            return Err(format!(
                "Sequence Renderer `{renderer_id}` Note Pan requires output_channels=2"
            ));
        }
        let logical_frames = tempo
            .frames_between(BeatPosition::zero(), BeatPosition::new(authored.length))
            .map_err(|error| format!("Sequence length conversion failed: {error:?}"))?
            .get();
        if logical_frames > limits.output_frames {
            return Err(format!(
                "Resource limit exceeded: output_frames requires {logical_frames} frames (limit {}) for Sequence `{}`",
                limits.output_frames, renderer.sequence
            ));
        }
        let part_end = plans.iter().try_fold(logical_frames, |end, plan| {
            let voice_frames = plan
                .gate_duration_frames()
                .get()
                .checked_add(plan.envelope.map_or(0, |env| env.release_frames))
                .and_then(|frames| frames.checked_add(u64::from(plan.envelope.is_some())))
                .ok_or("Sequence Renderer extent overflow")?;
            let note_end = (plan.start_frame.get() as i128) + (voice_frames as i128);
            let note_end = u64::try_from(note_end)
                .map_err(|_| "Sequence Renderer extent exceeds supported range")?;
            Ok::<_, &'static str>(end.max(note_end))
        })?;
        total_part_frames = total_part_frames
            .checked_add(part_end)
            .ok_or("aggregate Sequence Renderer frame count overflow")?;
        if total_part_frames > limits.renderer_output_frames_sum {
            return Err(format!(
                "Resource limit exceeded: renderer_output_frames_sum requires {total_part_frames} frames (limit {})",
                limits.renderer_output_frames_sum
            ));
        }
        let voice_graph = project
            .voice_graphs
            .get(&renderer.voice_graph)
            .ok_or_else(|| format!("Voice Graph `{}` is missing", renderer.voice_graph))?;
        let harmonic_partials = voice_harmonic_partials(voice_graph)?;
        preflight(&plans, voice_graph.nodes.len(), limits)?;
        for plan in &plans {
            validate_pitch_voice_compatibility(plan, voice_graph)?;
        }
        for plan in &plans {
            let frames = plan
                .gate_duration_frames()
                .get()
                .checked_add(plan.envelope.map_or(0, |env| env.release_frames))
                .and_then(|n| n.checked_add(u64::from(plan.envelope.is_some())))
                .ok_or("cumulative Voice render length overflow")?;
            let note_harmonic_partials = harmonic_partials
                .checked_add(pitch_curve_gm_partial_count(
                    voice_graph,
                    &renderer.voice_arguments,
                    plan,
                )?)
                .ok_or("HarmonicStack partial count overflow")?;
            total_harmonic_work = total_harmonic_work
                .checked_add(
                    frames
                        .checked_mul(note_harmonic_partials)
                        .ok_or("HarmonicStack work estimate overflow")?,
                )
                .ok_or("HarmonicStack work estimate overflow")?;
            if total_harmonic_work > limits.harmonic_stack_partial_frames {
                return Err(format!(
                    "Resource limit exceeded: harmonic_stack_partial_frames requires {total_harmonic_work} (limit {})",
                    limits.harmonic_stack_partial_frames
                ));
            }
            total_voice_frames = total_voice_frames
                .checked_add(
                    frames
                        .checked_mul(voice_graph.nodes.len() as u64)
                        .ok_or("cumulative Voice render size overflow")?,
                )
                .ok_or("cumulative Voice render size overflow")?;
            if total_voice_frames > limits.cumulative_voice_graph_node_frames {
                return Err(format!(
                    "Resource limit exceeded: cumulative_voice_graph_node_frames requires {total_voice_frames} (limit {})",
                    limits.cumulative_voice_graph_node_frames
                ));
            }
        }
        if part_end > limits.output_frames {
            return Err(format!(
                "Resource limit exceeded: output_frames requires {part_end} frames (limit {}) for Sequence `{}`",
                limits.output_frames, renderer.sequence
            ));
        }
        let persistent_key = if let Some(cache) = &mut persistent_cache {
            if voice_graph.nodes.values().any(|node| {
                matches!(node, NodeDefinition::Primitive(primitive) if matches!(primitive.operation.as_str(), "sampler" | "plugin_source"))
            }) {
                if voice_graph.nodes.values().any(|node| {
                    matches!(node, NodeDefinition::Primitive(primitive) if primitive.operation.as_str() == "plugin_source")
                }) {
                    cache.skip("plugin_source_impure");
                } else {
                    cache.skip("external_or_sample_voice_dependency");
                }
                None
            } else if let (Some(host_identity), Some(binary_identity)) =
                (host_identity.as_deref(), binary_identity)
            {
                Some(sequence_renderer_cache_key(
                    SequenceRendererCacheKeyInput {
                        renderer,
                        plans: &plans,
                        voice_graph,
                        tempo: &tempo,
                        tuning: &tuning,
                        rate,
                        logical_frames,
                        output_frames: part_end,
                        host_identity,
                        binary_identity,
                    },
                ))
            } else {
                unreachable!("persistent cache opens only with stable host and binary identities")
            }
        } else {
            None
        };
        if let (Some(cache), Some(key)) = (&mut persistent_cache, persistent_key) {
            if let Some(audio) = cache.load(key, rate, renderer.output_channels as usize, part_end)
            {
                rendered_parts.insert(renderer_id.clone(), std::sync::Arc::new(audio));
                continue;
            }
        }
        let mut positioned = Vec::with_capacity(plans.len());
        for plan in &plans {
            if let PlannedPitch::FrequencyHz(frequency) = plan.pitch {
                if !frequency.is_finite()
                    || frequency <= 0.0
                    || frequency >= f64::from(rate.get()) / 2.0
                {
                    return Err(format!(
                        "resolved Note frequency {frequency} Hz is outside the supported range"
                    ));
                }
            }
            let gate_frames = plan.gate_duration_frames().get();
            if gate_frames == 0 {
                return Err("Note Gate rounds to zero sample frames at this tempo".to_owned());
            }
            let voice_frames = gate_frames
                .checked_add(plan.envelope.map_or(0, |value| value.release_frames))
                .and_then(|frames| frames.checked_add(u64::from(plan.envelope.is_some())))
                .ok_or_else(|| "Voice envelope frame count overflow".to_owned())?;
            if let Some(range) = preview_range {
                let voice_start = plan.start_frame.get() as i128;
                let voice_end = voice_start + voice_frames as i128;
                if voice_end <= range.start as i128 || voice_start >= range.end as i128 {
                    continue;
                }
            }
            let voice_units = voice_frames.saturating_mul(renderer.output_channels as u64);
            let voice_kind = if voice_graph.nodes.values().any(|node| matches!(node, NodeDefinition::Primitive(p) if p.operation.as_str() == "gm_percussion")) {
                "voice_source.gm_drum"
            } else if voice_graph.nodes.values().any(|node| matches!(node, NodeDefinition::Primitive(p) if p.operation.as_str() == "gm_instrument")) {
                "voice_source.gm"
            } else if voice_graph.nodes.values().any(|node| matches!(node, NodeDefinition::Primitive(p) if p.operation.as_str() == "source_preset")) {
                "voice_source.preset"
            } else if voice_graph.nodes.values().any(|node| matches!(node, NodeDefinition::Primitive(p) if p.operation.as_str() == "sampler")) {
                "voice_source.pcm_source"
            } else { "voice_source.other" };
            crate::profile::count(voice_kind, voice_units);
            let _phase = crate::profile::scope_units("voice_graph_lower_and_render", voice_units);
            let audio = render_voice_graph(
                voice_graph,
                &renderer.voice_arguments,
                renderer.voice_output.as_str(),
                plan,
                rate,
                gate_frames,
                voice_frames,
                plan.envelope,
                renderer.output_channels as usize,
                false,
                limits,
                Some(&mut gm_source_cache),
                &plugin_authorization,
            )?
            .ok_or_else(|| "Voice Graph produced no rendered audio".to_owned())?;
            drop(_phase);
            let local_start = audio.start();
            let _phase = crate::profile::scope_units("note_envelope_apply", voice_units);
            let audio = if let Some(envelope) = plan.envelope {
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
                let buffer = control_gain(audio.buffer(), local_start, &control)
                    .map_err(|error| format!("Note Envelope application failed: {error:?}"))?;
                VoiceAudio::Owned(PositionedAudio::new(local_start, buffer).ok_or_else(|| {
                    "Voice Envelope exceeds the frame coordinate range".to_owned()
                })?)
            } else {
                match std::sync::Arc::try_unwrap(audio) {
                    Ok(audio) => VoiceAudio::Owned(audio),
                    Err(shared) => VoiceAudio::Shared(shared),
                }
            };
            drop(_phase);
            let audio = if let Some(curve) = &plan.amplitude_curve {
                let mut points = Vec::with_capacity(curve.len());
                for point in curve {
                    let position = i64::try_from(point.frame_offset)
                        .map_err(|_| "Amplitude Curve exceeds the frame coordinate range")?;
                    points.push(ControlPoint {
                        position: FramePosition::new(position),
                        value: point.gain,
                        interpolation: match point.interpolation {
                            ControlInterpolation::Linear => Interpolation::Linear,
                            ControlInterpolation::Step => Interpolation::Step,
                        },
                    });
                }
                let control =
                    ControlSignal::curve(Envelope::new(points).map_err(|error| {
                        format!("could not construct Amplitude Curve: {error:?}")
                    })?);
                let buffer = control_gain(audio.buffer(), local_start, &control)
                    .map_err(|error| format!("Amplitude Curve application failed: {error:?}"))?;
                VoiceAudio::Owned(PositionedAudio::new(local_start, buffer).ok_or_else(|| {
                    "Amplitude Curve exceeds the frame coordinate range".to_owned()
                })?)
            } else {
                audio
            };
            let absolute_start = plan.start_frame.get() as i128 + local_start.get() as i128;
            let absolute_start = i64::try_from(absolute_start)
                .map_err(|_| "Voice Graph exceeds the frame coordinate range".to_owned())?;
            positioned.push(PositionedVoiceAudio {
                start: FramePosition::new(absolute_start),
                audio,
            });
        }
        let input_channels = positioned.iter().try_fold(0_usize, |sum, audio| {
            sum.checked_add(audio.buffer().channel_count())
                .ok_or("Sequence pan Mix channel count overflow")
        })?;
        let output_channels = renderer.output_channels as usize;
        let mut matrix = vec![vec![Sample::SILENCE; input_channels]; output_channels];
        let mut column = 0;
        for (audio, plan) in positioned.iter().zip(&plans) {
            match (output_channels, audio.buffer().channel_count(), plan.pan) {
                (1, 1, None) => matrix[0][column] = Sample::ONE,
                (1, 1, Some(_)) => {
                    return Err("Note Pan requires a stereo Sequence Renderer".into());
                }
                (2, 1, pan) => {
                    let pan = crate::project_render::mono_pan_matrix(pan.unwrap_or(0.0))?;
                    matrix[0][column] = pan[0][0];
                    matrix[1][column] = pan[1][0];
                }
                (2, 2, None) => {
                    matrix[0][column] = Sample::ONE;
                    matrix[1][column + 1] = Sample::ONE;
                }
                (2, 2, Some(_)) => {
                    return Err("Note Pan cannot be applied to a stereo Voice output".into());
                }
                _ => return Err("Sequence Renderer Voice channel count is unsupported".into()),
            }
            column += audio.buffer().channel_count();
        }
        let mix_inputs = positioned
            .iter()
            .map(|audio| (audio.start, audio.buffer()))
            .collect::<Vec<_>>();
        let (mix_start, mix_frames) =
            preview_range.map_or((0, part_end), |range| (range.start, range.frame_count()));
        let _phase = crate::profile::scope_units(
            "sequence_voice_mix",
            mix_frames.saturating_mul(output_channels as u64),
        );
        let padded = mix_in_range_refs(
            &mix_inputs,
            &matrix,
            FramePosition::new(
                i64::try_from(mix_start)
                    .map_err(|_| "Preview start frame exceeds coordinate range")?,
            ),
            FrameCount::new(mix_frames),
        )
        .map_err(|error| format!("Sequence render mix failed: {error:?}"))?;
        drop(_phase);
        let padded = if preview_range.is_some() {
            padded
                .with_start(FramePosition::new(0))
                .ok_or_else(|| "Preview range exceeds the frame coordinate range".to_owned())?
        } else {
            padded
        };
        if padded.start() != FramePosition::new(0)
            || padded.buffer().frame_count() as u64 > limits.output_frames
        {
            return Err(format!(
                "rendered Sequence `{}` exceeds supported output extent",
                renderer.sequence
            ));
        }
        if let (Some(cache), Some(key)) = (&mut persistent_cache, persistent_key) {
            cache.store(key, rate, &padded);
        }
        rendered_parts.insert(renderer_id.clone(), std::sync::Arc::new(padded));
    }
    if let Some(cache) = persistent_cache {
        eprintln!(
            "persistent_sequence_cache hits={} misses={} skips={} bytes_read={} bytes_written={} reasons={:?} evicted_entries={} evicted_bytes={} max_bytes={}",
            cache.stats.hits,
            cache.stats.misses,
            cache.stats.skips,
            cache.stats.bytes_read,
            cache.stats.bytes_written,
            cache.stats.miss_reasons,
            cache.stats.evicted_entries,
            cache.stats.evicted_bytes,
            cache.max_bytes(),
        );
    }
    gm_source_cache.report_profile();
    let _phase = crate::profile::scope("composition_graph_lowering");
    let (runtime, ids) = lower_composition_graph(&project, rendered_parts, rate, limits)?;
    drop(_phase);
    let targets = if let Some(selections) = selections {
        selections.to_vec()
    } else if let Some(selection) = node_output {
        vec![selection]
    } else {
        let output = project
            .graph
            .outputs
            .get(&project.output_id)
            .ok_or("selected Graph Output disappeared")?;
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err("Graph Output must reference a Node Output".into());
        };
        vec![(source.node.to_string(), source.port.to_string())]
    };
    let mut cache = functone_dsp::MemoryRenderCache::default();
    let target_count = targets.len();
    let mut rendered = Vec::with_capacity(targets.len());
    let mut selected_root_channel_frames = 0_u64;
    for (node_name, port_name) in targets {
        if port_name != "audio" {
            return Err(format!(
                "Node Output Port `{port_name}` is unavailable or not Audio"
            ));
        }
        let node: NodeId = node_name
            .parse()
            .map_err(|error| format!("invalid Node ID `{node_name}`: {error}"))?;
        if !project.graph.nodes.contains_key(&node) {
            return Err(format!("Graph `{graph_name}` has no Node `{node_name}`"));
        }
        let _phase = crate::profile::scope("runtime_graph_render");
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
        .map_err(|error| format!("composed Graph render failed: {error:?}"))?;
        drop(_phase);
        if audio.start() != FramePosition::new(0) {
            return Err(format!(
                "selected Node Output `{node_name}` has a nonzero time origin"
            ));
        }
        let sample_count = (audio.buffer().frame_count() as u64)
            .checked_mul(audio.buffer().channel_count() as u64)
            .ok_or("composed output size overflow")?;
        if audio.buffer().frame_count() as u64 > limits.output_frames
            || sample_count > limits.intermediate_channel_frames
        {
            return Err(format!(
                "Node Output `{node_name}` exceeds Early CLI resource limits"
            ));
        }
        selected_root_channel_frames = selected_root_channel_frames
            .checked_add(sample_count)
            .ok_or("Resource limit exceeded: selected_root_channel_frames overflows u64")?;
        if target_count > 1
            && selected_root_channel_frames > crate::project_render::MAX_STEM_OUTPUT_CHANNEL_FRAMES
        {
            return Err(format!(
                "Resource limit exceeded: selected_root_channel_frames requires {selected_root_channel_frames} (limit {})",
                crate::project_render::MAX_STEM_OUTPUT_CHANNEL_FRAMES
            ));
        }
        rendered.push(audio);
    }
    let _ = format;
    Ok((rendered, rate, cache.stats()))
}

fn instance_swing_context(
    inherited: Option<SwingTransform>,
    swing: Option<Swing>,
    origin: Rational,
    scale: Rational,
) -> Result<Option<SwingTransform>, String> {
    let Some(swing) = swing else {
        return Ok(inherited);
    };
    let straight = Rational::new(1, 2).expect("nonzero denominator");
    if swing.ratio.cmp_checked(straight).is_lt() || swing.ratio.cmp_checked(Rational::one()).is_ge()
    {
        return Err("Swing ratio must satisfy 1/2 <= ratio < 1".into());
    }
    if swing.ratio == straight {
        return Ok(inherited);
    }
    if inherited.is_some() {
        return Err("nested non-straight Swing transforms are unsupported".into());
    }
    Ok(Some(SwingTransform {
        origin,
        scale,
        subdivision: swing.subdivision,
        ratio: swing.ratio,
    }))
}

fn swing_pair_length(subdivision: SwingSubdivision) -> Rational {
    match subdivision {
        SwingSubdivision::Eighth => Rational::one(),
        SwingSubdivision::Sixteenth => Rational::new(1, 2).expect("nonzero denominator"),
    }
}

fn swing_local_position(position: Rational, swing: SwingTransform) -> Result<Rational, String> {
    let pair = swing_pair_length(swing.subdivision);
    let pair_position = position
        .checked_div(pair)
        .map_err(|error| format!("Swing pair position overflow: {error}"))?;
    let denominator = pair_position.denominator() as i128;
    let index = (pair_position.numerator() as i128).div_euclid(denominator);
    let pair_index = i64::try_from(index).map_err(|_| "Swing pair index overflow")?;
    let pair_start = pair
        .checked_mul(Rational::new(pair_index, 1).map_err(|e| format!("Swing index: {e}"))?)
        .map_err(|error| format!("Swing pair start overflow: {error}"))?;
    let within = position
        .checked_sub(pair_start)
        .map_err(|error| format!("Swing subdivision position overflow: {error}"))?;
    let half = pair
        .checked_div(Rational::new(2, 1).expect("nonzero denominator"))
        .map_err(|error| format!("Swing subdivision overflow: {error}"))?;
    let twice = Rational::new(2, 1).expect("nonzero denominator");
    let mapped = if within.cmp_checked(half).is_le() {
        within
            .checked_mul(twice)
            .and_then(|value| value.checked_mul(swing.ratio))
    } else {
        let first = pair
            .checked_mul(swing.ratio)
            .map_err(|error| format!("Swing ratio multiplication overflow: {error}"))?;
        let second_ratio = Rational::one()
            .checked_sub(swing.ratio)
            .map_err(|error| format!("Swing ratio subtraction overflow: {error}"))?;
        within
            .checked_sub(half)
            .and_then(|value| value.checked_mul(twice))
            .and_then(|value| value.checked_mul(second_ratio))
            .and_then(|value| value.checked_add(first))
    }
    .map_err(|error| format!("Swing time mapping overflow: {error}"))?;
    pair_start
        .checked_add(mapped)
        .map_err(|error| format!("Swing mapped position overflow: {error}"))
}

fn map_swing_position(
    position: Rational,
    swing: Option<SwingTransform>,
) -> Result<Rational, String> {
    let Some(swing) = swing else {
        return Ok(position);
    };
    let local = position
        .checked_sub(swing.origin)
        .and_then(|value| value.checked_div(swing.scale))
        .map_err(|error| format!("Swing local position overflow: {error}"))?;
    swing_local_position(local, swing)?
        .checked_mul(swing.scale)
        .and_then(|value| value.checked_add(swing.origin))
        .map_err(|error| format!("Swing transformed position overflow: {error}"))
}

fn amplitude_ramp_value(ramp: AmplitudeRampTransform, position: Rational) -> Result<f64, String> {
    if ramp.span.numerator() <= 0 {
        return Err("Amplitude Ramp requires a positive repeated Sequence extent".into());
    }
    let local = position
        .checked_sub(ramp.origin)
        .and_then(|value| value.checked_div(ramp.scale))
        .map_err(|error| format!("Amplitude Ramp position overflow: {error}"))?;
    let local = if local.numerator() < 0 {
        Rational::zero()
    } else if local.cmp_checked(ramp.span).is_gt() {
        ramp.span
    } else {
        local
    };
    let progress = local
        .checked_div(ramp.span)
        .map_err(|error| format!("Amplitude Ramp progress overflow: {error}"))?;
    let t = progress.numerator() as f64 / progress.denominator() as f64;
    let value = ramp.start * (1.0 - t) + ramp.end * t;
    if value.is_finite() {
        Ok(value)
    } else {
        Err("Amplitude Ramp interpolation is not finite".into())
    }
}

fn apply_amplitude_transforms(
    mut amplitude: f64,
    transforms: &[AmplitudeTransform],
    position: Rational,
) -> Result<f64, String> {
    for transform in transforms.iter().rev() {
        let scale = match transform {
            AmplitudeTransform::Scale(scale) => *scale,
            AmplitudeTransform::Ramp(ramp) => amplitude_ramp_value(*ramp, position)?,
        };
        amplitude *= scale;
        if !amplitude.is_finite() {
            return Err("Sequence amplitude transform is not finite".into());
        }
    }
    Ok(amplitude)
}

fn expand_sequence(
    project: &EarlySequenceCompositionProject,
    root: &SequenceId,
    remaining_notes: u64,
    previously_expanded: u64,
    total_note_limit: u64,
) -> Result<Vec<ExpandedProjectNote>, String> {
    #[derive(Clone, Copy)]
    struct Transform {
        offset: Rational,
        scale: Rational,
        transpose: i64,
        swing: Option<SwingTransform>,
    }
    #[derive(Clone, Copy)]
    struct NoteBudget {
        remaining: u64,
        previously_expanded: u64,
        total_limit: u64,
    }

    #[allow(clippy::too_many_arguments)] // Recursive expansion carries independent transform, provenance, budget, and output state.
    fn walk(
        project: &EarlySequenceCompositionProject,
        id: &SequenceId,
        transform: Transform,
        amplitude_transforms: &mut Vec<AmplitudeTransform>,
        stack: &mut Vec<SequenceId>,
        instance_path: &mut Vec<SequenceOccurrencePathStep>,
        output: &mut Vec<ExpandedProjectNote>,
        budget: NoteBudget,
    ) -> Result<(), String> {
        if stack.len() >= 32 {
            return Err("Sequence Instance expansion exceeds depth limit 32".into());
        }
        if stack.contains(id) {
            return Err(format!("Sequence Instance cycle detected at `{id}`"));
        }
        let seq = project
            .sequences
            .get(id)
            .ok_or_else(|| format!("missing Sequence `{id}`"))?;
        stack.push(id.clone());
        for note in &seq.notes {
            if output.len() as u64 >= budget.remaining {
                let required = budget
                    .previously_expanded
                    .checked_add(output.len() as u64)
                    .and_then(|count| count.checked_add(1))
                    .ok_or("expanded Note count overflow")?;
                return Err(format!(
                    "Resource limit exceeded: expanded_notes requires {required} Notes (limit {})",
                    budget.total_limit
                ));
            }
            let authored_start = note.start;
            let start = transform
                .offset
                .checked_add(
                    transform
                        .scale
                        .checked_mul(note.start)
                        .map_err(|e| format!("Sequence time scale overflow: {e}"))?,
                )
                .map_err(|e| format!("Sequence onset overflow: {e}"))?;
            let note_end_local = note
                .start
                .checked_add(note.duration)
                .map_err(|e| format!("Sequence Note end overflow: {e}"))?;
            let gate_end_local = note
                .start
                .checked_add(note.gate)
                .map_err(|e| format!("Sequence Gate end overflow: {e}"))?;
            let note_end = transform
                .offset
                .checked_add(
                    transform
                        .scale
                        .checked_mul(note_end_local)
                        .map_err(|e| format!("Sequence Duration overflow: {e}"))?,
                )
                .map_err(|e| format!("Sequence Duration endpoint overflow: {e}"))?;
            let gate_end = transform
                .offset
                .checked_add(
                    transform
                        .scale
                        .checked_mul(gate_end_local)
                        .map_err(|e| format!("Sequence Gate overflow: {e}"))?,
                )
                .map_err(|e| format!("Sequence Gate endpoint overflow: {e}"))?;
            let start = map_swing_position(start, transform.swing)?;
            let note_end = map_swing_position(note_end, transform.swing)?;
            let gate_end = map_swing_position(gate_end, transform.swing)?;
            let duration = note_end
                .checked_sub(start)
                .map_err(|error| format!("Swing Duration overflow: {error}"))?;
            let gate = gate_end
                .checked_sub(start)
                .map_err(|error| format!("Swing Gate overflow: {error}"))?;
            if start.numerator() < 0 {
                return Err(
                    "expanded negative Note positions are outside the Early CLI output subset"
                        .into(),
                );
            }
            let pitch = match note.pitch {
                ProjectPitch::Degree(d) => ProjectPitch::Degree(
                    d.checked_add(transform.transpose)
                        .ok_or("Sequence transpose overflow")?,
                ),
                ProjectPitch::Hertz(hz) => ProjectPitch::Hertz(hz),
                ProjectPitch::GmPercussion(number) => {
                    if transform.transpose != 0 {
                        return Err(format!(
                            "GM percussion Note `{}` cannot have a non-zero Sequence transpose",
                            note.id
                        ));
                    }
                    ProjectPitch::GmPercussion(number)
                }
            };
            let amplitude =
                apply_amplitude_transforms(note.amplitude.get(), amplitude_transforms, start)?;
            let amp = FiniteF64::new(amplitude)
                .map_err(|_| "Sequence amplitude transform is not finite")?;
            let mut transformed = note.clone();
            transformed.start = start;
            transformed.duration = duration;
            transformed.gate = gate;
            transformed.pitch = pitch;
            transformed.amplitude = amp;
            output.push(ExpandedProjectNote {
                note: transformed,
                source_sequence: id.clone(),
                authored_start,
                instance_path: instance_path.clone(),
                attack_frames_override: project
                    .note_attack_frames
                    .get(&(id.clone(), note.id.clone()))
                    .copied(),
                release_frames_override: project
                    .note_release_frames
                    .get(&(id.clone(), note.id.clone()))
                    .copied(),
                pitch_curve_override: project
                    .note_pitch_curves
                    .get(&(id.clone(), note.id.clone()))
                    .cloned(),
                formant_curve_override: project
                    .note_formant_curves
                    .get(&(id.clone(), note.id.clone()))
                    .cloned(),
                amplitude_curve_override: project
                    .note_amplitude_curves
                    .get(&(id.clone(), note.id.clone()))
                    .cloned(),
            });
        }
        for instance in &seq.instances {
            let child = project.sequences.get(&instance.sequence).ok_or_else(|| {
                format!(
                    "Sequence Instance references missing Sequence `{}`",
                    instance.sequence
                )
            })?;
            let child_scale = transform
                .scale
                .checked_mul(instance.time_scale)
                .map_err(|e| format!("Sequence Instance scale overflow: {e}"))?;
            let child_origin = transform
                .offset
                .checked_add(
                    transform
                        .scale
                        .checked_mul(instance.start)
                        .map_err(|e| format!("Sequence Instance origin overflow: {e}"))?,
                )
                .map_err(|e| format!("Sequence Instance origin overflow: {e}"))?;
            let swing_context =
                instance_swing_context(transform.swing, instance.swing, child_origin, child_scale)?;
            let ramp_context = if let Some(AmplitudeRamp { start, end }) = instance.amplitude_ramp {
                let span = child
                    .length
                    .checked_mul(
                        Rational::new(i64::from(instance.repeat), 1)
                            .map_err(|e| format!("Amplitude Ramp repeat conversion failed: {e}"))?,
                    )
                    .map_err(|e| format!("Amplitude Ramp extent overflow: {e}"))?;
                if span.numerator() <= 0 {
                    return Err(
                        "Amplitude Ramp requires a positive repeated Sequence extent".into(),
                    );
                }
                Some(AmplitudeRampTransform {
                    origin: child_origin,
                    scale: child_scale,
                    span,
                    start: start.get(),
                    end: end.get(),
                })
            } else {
                None
            };
            for repeat in 0..instance.repeat {
                let repeat_beats = child
                    .length
                    .checked_mul(
                        Rational::new(i64::from(repeat), 1)
                            .map_err(|e| format!("Sequence repeat conversion failed: {e}"))?,
                    )
                    .map_err(|e| format!("Sequence repeat position overflow: {e}"))?;
                let local = instance
                    .start
                    .checked_add(
                        instance
                            .time_scale
                            .checked_mul(repeat_beats)
                            .map_err(|e| format!("Sequence repeat position overflow: {e}"))?,
                    )
                    .map_err(|e| format!("Sequence repeat position overflow: {e}"))?;
                let child_offset = transform
                    .offset
                    .checked_add(
                        transform
                            .scale
                            .checked_mul(local)
                            .map_err(|e| format!("Sequence Instance position overflow: {e}"))?,
                    )
                    .map_err(|e| format!("Sequence Instance position overflow: {e}"))?;
                if let Some(ramp) = ramp_context {
                    amplitude_transforms.push(AmplitudeTransform::Ramp(ramp));
                }
                amplitude_transforms
                    .push(AmplitudeTransform::Scale(instance.amplitude_scale.get()));
                instance_path.push(SequenceOccurrencePathStep {
                    parent_sequence: id.clone(),
                    instance_id: instance.id.to_string(),
                    sequence_id: instance.sequence.clone(),
                    repeat_index: repeat,
                });
                let result = walk(
                    project,
                    &instance.sequence,
                    Transform {
                        offset: child_offset,
                        scale: child_scale,
                        transpose: transform
                            .transpose
                            .checked_add(instance.transpose)
                            .ok_or("Sequence transpose overflow")?,
                        swing: swing_context,
                    },
                    amplitude_transforms,
                    stack,
                    instance_path,
                    output,
                    budget,
                );
                instance_path.pop();
                amplitude_transforms.pop();
                if ramp_context.is_some() {
                    amplitude_transforms.pop();
                }
                result?;
            }
        }
        stack.pop();
        Ok(())
    }
    let mut result = Vec::new();
    walk(
        project,
        root,
        Transform {
            offset: Rational::zero(),
            scale: Rational::one(),
            transpose: 0,
            swing: None,
        },
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut result,
        NoteBudget {
            remaining: remaining_notes,
            previously_expanded,
            total_limit: total_note_limit,
        },
    )?;
    Ok(result)
}

#[allow(clippy::too_many_arguments)] // This bounded CLI query passes selectors without introducing a generic query framework.
pub(crate) fn timeline_report(
    input: &[u8],
    graph_id: &str,
    output_id: &str,
    limits: &ResourceLimits,
    renderer_filter: Option<&str>,
    sequence_filter: Option<&str>,
    frame_range: Option<FrameRange>,
    beat_range: Option<(Rational, Rational)>,
    onset_only: bool,
    include_occurrences: bool,
    occurrence_limit: usize,
) -> Result<String, String> {
    let project =
        read_early_sequence_composition_project(input, JsonLimits::default(), graph_id, output_id)
            .map_err(|error| format!("cannot read Timeline Project: {error}"))?;
    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let tempo = lower_tempo_map(&project.tempo_map, rate)?;
    let tuning = lower_tuning(&project.tuning)?;
    let pointers =
        functone_project::reader::early_note_source_pointers(input, JsonLimits::default())
            .map_err(|error| format!("cannot map Timeline Note sources: {error}"))?
            .into_iter()
            .map(|source| ((source.sequence_id, source.note_id), source.pointer))
            .collect::<std::collections::BTreeMap<_, _>>();
    if let Some(sequence_id) = sequence_filter {
        if !project
            .sequences
            .keys()
            .any(|id| id.as_str() == sequence_id)
        {
            return Err(format!("unknown Sequence `{sequence_id}`"));
        }
    }
    if let Some(renderer_id) = renderer_filter {
        if !project
            .renderers
            .keys()
            .any(|id| id.as_str() == renderer_id)
        {
            if project
                .sample_renderers
                .keys()
                .any(|id| id.as_str() == renderer_id)
            {
                return Err(format!(
                    "Sample Renderer `{renderer_id}` is not included in Timeline occurrences"
                ));
            }
            return Err(format!("unknown Sequence Renderer `{renderer_id}`"));
        }
    }
    let mut renderer_reports = Vec::new();
    let mut occurrence_reports = Vec::<(u64, String)>::new();
    let mut matched_occurrences = 0usize;
    let mut notes_via_instances = 0_u64;
    let mut max_music_end = 0_u64;
    let mut max_note_end = 0_u64;
    let mut output_channels = 0_u32;
    let mut total_expanded = 0_u64;
    for (renderer_id, renderer) in &project.renderers {
        if renderer_filter.is_some_and(|selected| selected != renderer_id.as_str()) {
            continue;
        }
        let sequence = project
            .sequences
            .get(&renderer.sequence)
            .ok_or_else(|| format!("Renderer `{renderer_id}` references missing Sequence"))?;
        let remaining = limits.expanded_notes.checked_sub(total_expanded)
            .ok_or_else(|| format!("Resource limit exceeded: expanded_notes requires more than {} Notes (limit {})", total_expanded, limits.expanded_notes))?;
        let expanded = expand_sequence(
            &project,
            &renderer.sequence,
            remaining,
            total_expanded,
            limits.expanded_notes,
        )?;
        total_expanded = total_expanded
            .checked_add(expanded.len() as u64)
            .ok_or_else(|| "expanded Note count overflow".to_owned())?;
        if total_expanded > limits.expanded_notes {
            return Err(format!(
                "Resource limit exceeded: expanded_notes requires {total_expanded} Notes (limit {})",
                limits.expanded_notes
            ));
        }
        let notes = expanded
            .iter()
            .map(|item| item.note.clone())
            .collect::<Vec<_>>();
        let plans = plan_project_sequence(
            &notes,
            &expanded
                .iter()
                .map(|item| ProjectNoteEnvelopeOverrides {
                    attack_frames: item.attack_frames_override,
                    release_frames: item.release_frames_override,
                    pitch_curve: item.pitch_curve_override.clone(),
                    formant_curve: item.formant_curve_override.clone(),
                    amplitude_curve: item.amplitude_curve_override.clone(),
                })
                .collect::<Vec<_>>(),
            renderer.envelope,
            renderer.amplitude_scale.get(),
            &tempo,
            &tuning,
            rate,
        )?;
        let logical_end = tempo
            .frames_between(BeatPosition::zero(), BeatPosition::new(sequence.length))
            .map_err(|error| format!("Sequence length conversion failed: {error:?}"))?
            .get();
        max_music_end = max_music_end.max(logical_end);
        for plan in &plans {
            if let Ok(end) = u64::try_from(plan.note_end_frame.get()) {
                max_note_end = max_note_end.max(end);
            }
        }
        output_channels = output_channels.max(renderer.output_channels);
        let renderer_notes = expanded.len();
        notes_via_instances = notes_via_instances
            .checked_add(
                expanded
                    .iter()
                    .filter(|item| !item.instance_path.is_empty())
                    .count() as u64,
            )
            .ok_or("Timeline Instance occurrence count overflow")?;
        renderer_reports.push(format!(
            "{{\"id\":{},\"sequence_id\":{},\"voice_graph_id\":{},\"output_channels\":{},\"expanded_note_count\":{}}}",
            crate::main_json_string(renderer_id.as_str()), crate::main_json_string(renderer.sequence.as_str()),
            crate::main_json_string(renderer.voice_graph.as_str()), renderer.output_channels, renderer_notes
        ));
        if include_occurrences {
            for (item, plan) in expanded.iter().zip(plans.iter()) {
                if sequence_filter.is_some_and(|id| item.source_sequence.as_str() != id) {
                    continue;
                }
                let start_frame = u64::try_from(plan.start_frame.get())
                    .map_err(|_| "negative Note frame in Timeline")?;
                let end_frame = u64::try_from(plan.note_end_frame.get())
                    .map_err(|_| "negative Note end frame in Timeline")?;
                let frame_match = frame_range.is_none_or(|range| {
                    if onset_only {
                        start_frame >= range.start && start_frame < range.end
                    } else {
                        start_frame < range.end && end_frame > range.start
                    }
                });
                let beat_start = item.note.start;
                let beat_end = beat_start
                    .checked_add(item.note.duration)
                    .map_err(|error| format!("Timeline beat endpoint overflow: {error}"))?;
                let beat_match = beat_range.is_none_or(|(start, end)| {
                    if onset_only {
                        beat_start.cmp_checked(start).is_ge() && beat_start.cmp_checked(end).is_lt()
                    } else {
                        beat_start.cmp_checked(end).is_lt() && beat_end.cmp_checked(start).is_gt()
                    }
                });
                if !frame_match || !beat_match {
                    continue;
                }
                matched_occurrences = matched_occurrences
                    .checked_add(1)
                    .ok_or("Timeline match count overflow")?;
                if occurrence_reports.len() >= occurrence_limit {
                    continue;
                }
                let note_id = item.note.id.to_string();
                let source_pointer = pointers
                    .get(&(item.source_sequence.to_string(), note_id.clone()))
                    .map_or("null".to_owned(), |pointer| {
                        crate::main_json_string(pointer)
                    });
                let path = item.instance_path.iter().map(|step| format!("{{\"parent_sequence_id\":{},\"instance_id\":{},\"sequence_id\":{},\"repeat_index\":{}}}", crate::main_json_string(step.parent_sequence.as_str()), crate::main_json_string(&step.instance_id), crate::main_json_string(step.sequence_id.as_str()), step.repeat_index)).collect::<Vec<_>>().join(",");
                let (pitch_kind, pitch_value) = match plan.pitch {
                    PlannedPitch::FrequencyHz(value) => ("frequency_hz", format!("{value:.12}")),
                    PlannedPitch::GmPercussion(number) => {
                        ("gm_percussion_note", number.to_string())
                    }
                };
                let release_frames = plan
                    .envelope
                    .map_or("null".to_owned(), |value| value.release_frames.to_string());
                let attack_frames = plan
                    .envelope
                    .map_or("null".to_owned(), |value| value.attack_frames.to_string());
                let pitch_curve = plan.pitch_curve.as_ref().map_or("null".to_owned(), |points| {
                    let base_frequency = match plan.pitch {
                        PlannedPitch::FrequencyHz(value) => value,
                        PlannedPitch::GmPercussion(_) => 0.0,
                    };
                    format!(
                        "[{}]",
                        points
                            .iter()
                            .map(|point| format!(
                                "{{\"at_gate_fraction\":{},\"frame_offset\":{},\"ratio\":{:.12},\"frequency_hz\":{:.12},\"interpolation\":{}}}",
                                crate::main_json_string(&rational_text(point.at_gate_fraction)),
                                point.frame_offset,
                                point.ratio,
                                base_frequency * point.ratio,
                                crate::main_json_string(point.interpolation.as_str())
                            ))
                            .collect::<Vec<_>>()
                            .join(",")
                    )
                });
                let formant_curve = plan.formant_curve.as_ref().map_or("null".to_owned(), |points| {
                    format!(
                        "[{}]",
                        points.iter().map(|point| format!(
                            "{{\"at_gate_fraction\":{},\"frame_offset\":{},\"formants\":[{}]}}",
                            crate::main_json_string(&rational_text(point.at_gate_fraction)),
                            point.frame_offset,
                            point.formants.iter().map(|formant| format!(
                                "{{\"frequency_hz\":{:.12},\"bandwidth_hz\":{:.12},\"amplitude\":{:.12}}}",
                                formant.frequency_hz.get(), formant.bandwidth_hz.get(), formant.amplitude.get()
                            )).collect::<Vec<_>>().join(",")
                        )).collect::<Vec<_>>().join(",")
                    )
                });
                let amplitude_curve =
                    plan.amplitude_curve
                        .as_ref()
                        .map_or("null".to_owned(), |points| {
                            format!(
                        "[{}]",
                        points.iter().map(|point| format!(
                            "{{\"at_gate_fraction\":{},\"frame_offset\":{},\"gain\":{:.12},\"interpolation\":{}}}",
                            crate::main_json_string(&rational_text(point.at_gate_fraction)),
                            point.frame_offset,
                            point.gain,
                            crate::main_json_string(point.interpolation.as_str())
                        )).collect::<Vec<_>>().join(",")
                    )
                        });
                occurrence_reports.push((start_frame, format!(
                    "{{\"renderer_id\":{},\"source\":{{\"sequence_id\":{},\"note_id\":{},\"json_pointer\":{}}},\"instance_path\":[{}],\"time\":{{\"authored_relative_start_beat\":{},\"effective_start_beat\":{},\"duration_beats\":{},\"gate_beats\":{},\"start_frame\":{},\"end_frame\":{},\"gate_end_frame\":{},\"duration_frames\":{}}},\"effective\":{{\"pitch_kind\":{},\"pitch\":{},\"amplitude\":{:.12},\"pan\":{},\"attack_frames\":{},\"release_frames\":{},\"pitch_curve\":{},\"formant_curve\":{},\"amplitude_curve\":{}}}}}",
                    crate::main_json_string(renderer_id.as_str()), crate::main_json_string(item.source_sequence.as_str()), crate::main_json_string(&note_id), source_pointer, path,
                    crate::main_json_string(&rational_text(item.authored_start)), crate::main_json_string(&rational_text(item.note.start)), crate::main_json_string(&rational_text(item.note.duration)), crate::main_json_string(&rational_text(item.note.gate)), start_frame, end_frame, plan.gate_end_frame.get(), end_frame.saturating_sub(start_frame),
                    crate::main_json_string(pitch_kind), pitch_value, plan.amplitude, plan.pan.map_or("null".to_owned(), |value| format!("{value:.12}")), attack_frames, release_frames, pitch_curve, formant_curve, amplitude_curve
                )));
            }
        }
    }
    occurrence_reports.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let truncated = include_occurrences && matched_occurrences > occurrence_reports.len();
    let report_status = if truncated { "partial" } else { "complete" };
    let resolved_range = if let Some(range) = frame_range {
        Some(range)
    } else if let Some((start, end)) = beat_range {
        let start = tempo
            .frame_at(BeatPosition::new(start))
            .map_err(|error| format!("Beat range start conversion failed: {error:?}"))?;
        let end = tempo
            .frame_at(BeatPosition::new(end))
            .map_err(|error| format!("Beat range end conversion failed: {error:?}"))?;
        Some(FrameRange {
            start: u64::try_from(start.get()).map_err(|_| "negative Beat range frame")?,
            end: u64::try_from(end.get()).map_err(|_| "negative Beat range frame")?,
        })
    } else {
        None
    };
    let range_json = resolved_range.map_or("null".to_owned(), |range| {
        format!(
            "{{\"start_frame\":{},\"end_frame\":{},\"interval\":\"[start,end)\"}}",
            range.start, range.end
        )
    });
    let beat_json = beat_range.map_or("null".to_owned(), |(start,end)| format!("{{\"start\":{},\"end\":{},\"basis\":\"post_swing_musical_beats\",\"interval\":\"[start,end)\"}}", crate::main_json_string(&rational_text(start)), crate::main_json_string(&rational_text(end))));
    Ok(format!(
        "{{\"timeline_report_version\":1,\"status\":{},\"renderability\":\"not_assessed\",\"preflight_run\":false,\"audio_rendered\":false,\"scope\":{{\"graph_id\":{},\"output_id\":{},\"resource_profile\":{},\"sample_rate\":{},\"renderer_filter\":{},\"source_sequence_filter\":{}}},\"summary\":{{\"logical_sequence_end_frame\":{},\"latest_note_end_frame\":{},\"logical_duration_seconds\":{:.9},\"renderer_count\":{},\"expanded_note_count\":{},\"expanded_note_count_scope\":\"selected renderers before query filters\",\"note_occurrences_via_instances\":{},\"maximum_output_channels\":{},\"rendered_output_extent\":null}},\"query\":{{\"frame_range\":{},\"beat_range\":{},\"match\":{},\"occurrence_limit\":{},\"matching_occurrence_count\":{},\"truncated\":{},\"expansion_strategy\":\"full expansion of selected Renderer within Resource Profile\"}},\"renderers\":[{}],\"occurrences\":[{}],\"sample_placements\":{{\"status\":\"not_supported\",\"count\":null}}}}",
        crate::main_json_string(report_status),
        crate::main_json_string(graph_id),
        crate::main_json_string(output_id),
        crate::main_json_string(limits.profile.name()),
        rate.get(),
        renderer_filter.map_or("null".to_owned(), crate::main_json_string),
        sequence_filter.map_or("null".to_owned(), crate::main_json_string),
        max_music_end,
        max_note_end,
        max_music_end as f64 / f64::from(rate.get()),
        renderer_reports.len(),
        total_expanded,
        notes_via_instances,
        output_channels,
        range_json,
        beat_json,
        crate::main_json_string(if onset_only { "onset" } else { "overlap" }),
        occurrence_limit,
        matched_occurrences,
        truncated,
        renderer_reports.join(","),
        occurrence_reports
            .iter()
            .map(|(_, json)| json.as_str())
            .collect::<Vec<_>>()
            .join(",")
    ))
}

fn rational_text(value: Rational) -> String {
    format!("{}/{}", value.numerator(), value.denominator())
}

fn prepare_sample_renderers(
    project: &EarlySequenceCompositionProject,
    tempo: &TempoMap,
    project_path: &str,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<PreparedSamples, String> {
    if project.sample_renderers.is_empty() {
        return Ok(PreparedSamples {
            assets: Default::default(),
            renderers: Default::default(),
            dimensions: Default::default(),
            placement_count: 0,
            decoded_channel_frames: 0,
            placement_buffer_channel_frames: 0,
            sample_rate: rate,
        });
    }
    let placement_limit = limits.expanded_notes.min(32_768);
    let mut expanded = std::collections::BTreeMap::<NodeId, Vec<(Rational, AssetId, f64)>>::new();
    let mut referenced = std::collections::BTreeSet::new();
    let mut placement_count = 0_u64;
    for (node_id, renderer) in &project.sample_renderers {
        let mut placements = Vec::new();
        expand_sample_sequence(
            project,
            &renderer.sequence,
            SampleTransform {
                offset: Rational::zero(),
                scale: Rational::one(),
                amplitude_scale: 1.0,
                swing: None,
                amplitude_ramps: Vec::new(),
            },
            &mut Vec::new(),
            &mut placements,
            placement_limit.saturating_sub(placement_count),
        )?;
        placement_count = placement_count
            .checked_add(placements.len() as u64)
            .ok_or("expanded Sample placement count overflow")?;
        if placement_count > placement_limit {
            return Err(format!(
                "Resource limit exceeded: expanded_sample_placements requires {placement_count} placements (limit {placement_limit})"
            ));
        }
        if placements.is_empty() {
            return Err(format!(
                "Sample Renderer `{node_id}` has no Sample placements"
            ));
        }
        referenced.extend(placements.iter().map(|(_, asset, _)| asset.clone()));
        expanded.insert(node_id.clone(), placements);
    }
    let assets = resolve_assets(project_path, &project.assets, &referenced, rate)?;
    let decoded_channel_frames = assets.values().try_fold(0_u64, |total, asset| {
        let samples = (asset.audio.frame_count() as u64)
            .checked_mul(asset.audio.channel_count() as u64)
            .ok_or("decoded Asset sample count overflow")?;
        total
            .checked_add(samples)
            .ok_or("decoded Asset sample count overflow")
    })?;
    if decoded_channel_frames > limits.intermediate_channel_frames {
        return Err(format!(
            "Resource limit exceeded: intermediate_channel_frames requires {decoded_channel_frames} decoded Asset channel-frames (limit {})",
            limits.intermediate_channel_frames
        ));
    }
    let mut renderers = std::collections::BTreeMap::new();
    let mut dimensions = std::collections::BTreeMap::new();
    let mut renderer_frames_sum = 0_u64;
    let mut placement_buffer_channel_frames = 0_u64;
    for (node_id, placements) in expanded {
        let renderer = &project.sample_renderers[&node_id];
        let sequence = project
            .sequences
            .get(&renderer.sequence)
            .ok_or_else(|| format!("Sample Renderer `{node_id}` references a missing Sequence"))?;
        let logical_frames = tempo
            .frames_between(BeatPosition::zero(), BeatPosition::new(sequence.length))
            .map_err(|error| format!("Sequence length conversion failed: {error:?}"))?
            .get();
        let mut channels = None;
        let mut planned = Vec::with_capacity(placements.len());
        let mut end_frame = logical_frames;
        for (beat, asset_id, amplitude_scale) in placements {
            let asset = assets
                .get(&asset_id)
                .ok_or_else(|| format!("resolved Sample Asset `{asset_id}` is missing"))?;
            if channels.is_some_and(|value| value != asset.audio.channel_count()) {
                return Err(format!(
                    "Sample Renderer `{node_id}` mixes Mono and Stereo Assets; use separate renderers and a Mix Matrix"
                ));
            }
            channels = Some(asset.audio.channel_count());
            let start = tempo
                .frame_at(BeatPosition::new(beat))
                .map_err(|error| format!("Sample beat-to-frame conversion failed: {error:?}"))?;
            if start.get() < 0 {
                return Err(
                    "expanded negative Sample positions are outside the Early CLI output subset"
                        .into(),
                );
            }
            let sample_frames = u64::try_from(asset.audio.frame_count())
                .map_err(|_| "Sample frame count exceeds u64")?;
            let placement_samples = sample_frames
                .checked_mul(asset.audio.channel_count() as u64)
                .ok_or("Sample placement channel-frame estimate overflow")?;
            placement_buffer_channel_frames = placement_buffer_channel_frames
                .checked_add(placement_samples)
                .ok_or("Sample placement channel-frame estimate overflow")?;
            if placement_buffer_channel_frames > limits.intermediate_channel_frames {
                return Err(format!(
                    "Resource limit exceeded: intermediate_channel_frames requires {placement_buffer_channel_frames} Sample placement channel-frames (limit {})",
                    limits.intermediate_channel_frames
                ));
            }
            let end = start
                .checked_add(FrameCount::new(sample_frames))
                .ok_or_else(|| format!("Sample `{asset_id}` end frame overflows"))?;
            end_frame = end_frame.max(end.get() as u64);
            if !amplitude_scale.is_finite() {
                return Err("Sequence Sample amplitude transform is not finite".into());
            }
            planned.push(ExpandedSample {
                start,
                asset: asset_id,
                amplitude_scale,
            });
        }
        if end_frame > limits.output_frames {
            return Err(format!(
                "Resource limit exceeded: output_frames requires {end_frame} Sample frames (limit {})",
                limits.output_frames
            ));
        }
        renderer_frames_sum = renderer_frames_sum
            .checked_add(end_frame)
            .ok_or("aggregate Sample Renderer frame count overflow")?;
        if renderer_frames_sum > limits.renderer_output_frames_sum {
            return Err(format!(
                "Resource limit exceeded: renderer_output_frames_sum requires {renderer_frames_sum} frames (limit {})",
                limits.renderer_output_frames_sum
            ));
        }
        let channels = channels.ok_or("Sample Renderer channel count was not resolved")?;
        dimensions.insert(
            node_id.clone(),
            (
                0,
                i64::try_from(end_frame).map_err(|_| "Sample Renderer frame extent overflow")?,
                channels,
            ),
        );
        renderers.insert(
            node_id,
            SampleRendererPlan {
                placements: planned,
                end_frame,
                channels,
            },
        );
    }
    Ok(PreparedSamples {
        assets,
        renderers,
        dimensions,
        placement_count,
        decoded_channel_frames,
        placement_buffer_channel_frames,
        sample_rate: rate,
    })
}

fn expand_sample_sequence(
    project: &EarlySequenceCompositionProject,
    id: &SequenceId,
    transform: SampleTransform,
    stack: &mut Vec<SequenceId>,
    output: &mut Vec<(Rational, AssetId, f64)>,
    remaining: u64,
) -> Result<(), String> {
    if stack.len() >= 32 {
        return Err("Sequence Instance expansion exceeds depth limit 32".into());
    }
    if stack.contains(id) {
        return Err(format!("Sequence Instance cycle detected at `{id}`"));
    }
    let sequence = project
        .sequences
        .get(id)
        .ok_or_else(|| format!("missing Sequence `{id}`"))?;
    stack.push(id.clone());
    for placement in &project.sample_placements[id] {
        if output.len() as u64 >= remaining {
            return Err(format!(
                "Resource limit exceeded: expanded_sample_placements exceeds {remaining} placements"
            ));
        }
        let start = transform
            .offset
            .checked_add(
                transform
                    .scale
                    .checked_mul(placement.start)
                    .map_err(|error| format!("Sample time scale overflow: {error}"))?,
            )
            .map_err(|error| format!("Sample onset overflow: {error}"))?;
        let start = map_swing_position(start, transform.swing)?;
        if start.numerator() < 0 {
            return Err(
                "expanded negative Sample positions are outside the Early CLI output subset".into(),
            );
        }
        let mut amplitude = transform.amplitude_scale;
        for ramp in transform.amplitude_ramps.iter().rev() {
            amplitude *= amplitude_ramp_value(*ramp, start)?;
            if !amplitude.is_finite() {
                return Err("Sequence Sample amplitude transform is not finite".into());
            }
        }
        output.push((start, placement.asset.clone(), amplitude));
    }
    for instance in &sequence.instances {
        if instance.repeat == 0 || instance.time_scale.numerator() <= 0 {
            return Err(
                "Sample Sequence Instance requires a positive repeat and time_scale".into(),
            );
        }
        let child = project.sequences.get(&instance.sequence).ok_or_else(|| {
            format!(
                "Sequence Instance references missing Sequence `{}`",
                instance.sequence
            )
        })?;
        let child_scale = transform
            .scale
            .checked_mul(instance.time_scale)
            .map_err(|error| format!("Sequence Instance scale overflow: {error}"))?;
        let child_origin = transform
            .offset
            .checked_add(
                transform
                    .scale
                    .checked_mul(instance.start)
                    .map_err(|error| format!("Sequence Instance origin overflow: {error}"))?,
            )
            .map_err(|error| format!("Sequence Instance origin overflow: {error}"))?;
        let swing =
            instance_swing_context(transform.swing, instance.swing, child_origin, child_scale)?;
        let mut amplitude_ramps = transform.amplitude_ramps.clone();
        if let Some(AmplitudeRamp { start, end }) = instance.amplitude_ramp {
            let span = child
                .length
                .checked_mul(
                    Rational::new(i64::from(instance.repeat), 1).map_err(|error| {
                        format!("Amplitude Ramp repeat conversion failed: {error}")
                    })?,
                )
                .map_err(|error| format!("Amplitude Ramp extent overflow: {error}"))?;
            if span.numerator() <= 0 {
                return Err("Amplitude Ramp requires a positive repeated Sequence extent".into());
            }
            amplitude_ramps.push(AmplitudeRampTransform {
                origin: child_origin,
                scale: child_scale,
                span,
                start: start.get(),
                end: end.get(),
            });
        }
        let child_amplitude = transform.amplitude_scale * instance.amplitude_scale.get();
        if !child_amplitude.is_finite() {
            return Err("Sequence Sample amplitude transform is not finite".into());
        }
        for repeat in 0..instance.repeat {
            let repeat_beats = child
                .length
                .checked_mul(
                    Rational::new(i64::from(repeat), 1)
                        .map_err(|error| format!("Sequence repeat conversion failed: {error}"))?,
                )
                .map_err(|error| format!("Sequence repeat position overflow: {error}"))?;
            let local = instance
                .start
                .checked_add(
                    instance
                        .time_scale
                        .checked_mul(repeat_beats)
                        .map_err(|error| format!("Sequence repeat position overflow: {error}"))?,
                )
                .map_err(|error| format!("Sequence repeat position overflow: {error}"))?;
            let child_offset = transform
                .offset
                .checked_add(
                    transform
                        .scale
                        .checked_mul(local)
                        .map_err(|error| format!("Sequence Instance position overflow: {error}"))?,
                )
                .map_err(|error| format!("Sequence Instance position overflow: {error}"))?;
            expand_sample_sequence(
                project,
                &instance.sequence,
                SampleTransform {
                    offset: child_offset,
                    scale: child_scale,
                    amplitude_scale: child_amplitude,
                    swing,
                    amplitude_ramps: amplitude_ramps.clone(),
                },
                stack,
                output,
                remaining,
            )?;
        }
    }
    stack.pop();
    Ok(())
}

fn render_sample_parts(
    prepared: &PreparedSamples,
    limits: &ResourceLimits,
    preview_range: Option<FrameRange>,
) -> Result<std::collections::BTreeMap<NodeId, std::sync::Arc<PositionedAudio>>, String> {
    let mut parts = std::collections::BTreeMap::new();
    for (node_id, plan) in &prepared.renderers {
        let mut positioned = Vec::with_capacity(plan.placements.len());
        for placement in &plan.placements {
            let asset = prepared
                .assets
                .get(&placement.asset)
                .ok_or_else(|| format!("resolved Sample Asset `{}` is missing", placement.asset))?;
            let frames = u64::try_from(asset.audio.frame_count())
                .map_err(|_| "Sample frame count exceeds u64")?;
            let playback = ControlSignal::constant(1.0)
                .map_err(|error| format!("invalid one-shot playback Control: {error:?}"))?;
            let amplitude = ControlSignal::constant(placement.amplitude_scale)
                .map_err(|error| format!("invalid one-shot amplitude Control: {error:?}"))?;
            let spec = SamplerSpec {
                source_range: SamplerRange::new(0, frames).ok_or("invalid full Sample range")?,
                initial_position: 0.0,
                output_start: placement.start,
                output_frames: FrameCount::new(frames),
                source_rate: prepared.sample_rate,
                output_rate: prepared.sample_rate,
                interpolation: SamplerInterpolation::Linear,
                loop_mode: SamplerLoop::OneShot,
            };
            positioned.push(
                sampler(&asset.audio, &playback, &amplitude, spec)
                    .map_err(|error| format!("one-shot Sample rendering failed: {error:?}"))?,
            );
        }
        let columns = positioned
            .len()
            .checked_mul(plan.channels)
            .ok_or("Sample mix input channel count overflow")?;
        let mut matrix = vec![vec![Sample::SILENCE; columns]; plan.channels];
        for placement_index in 0..plan.placements.len() {
            for (channel, row) in matrix.iter_mut().enumerate() {
                row[placement_index * plan.channels + channel] = Sample::ONE;
            }
        }
        // The existing one-shot Sampler applies instance scaling per source frame;
        // overlapping placements are combined at the Q4.28 Mix boundary.
        let (mix_start, mix_frames) = preview_range.map_or((0, plan.end_frame), |range| {
            (range.start, range.frame_count())
        });
        let identity_matrix = (0..plan.channels)
            .map(|channel| {
                (0..columns)
                    .map(|column| {
                        if column % plan.channels == channel {
                            Sample::ONE
                        } else {
                            Sample::SILENCE
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let padded = mix_in_range(
            &positioned,
            &identity_matrix,
            FramePosition::new(
                i64::try_from(mix_start)
                    .map_err(|_| "Sample range start exceeds frame coordinate range")?,
            ),
            FrameCount::new(mix_frames),
        )
        .map_err(|error| format!("Sample placement mix failed: {error:?}"))?;
        let padded = if preview_range.is_some() {
            padded
                .with_start(FramePosition::new(0))
                .ok_or("Sample preview range exceeds frame coordinate range")?
        } else {
            padded
        };
        let sample_count = plan
            .end_frame
            .checked_mul(plan.channels as u64)
            .ok_or("Sample Renderer channel-frame estimate overflow")?;
        if sample_count > limits.intermediate_channel_frames {
            return Err(format!(
                "Resource limit exceeded: intermediate_channel_frames requires {sample_count} Sample renderer channel-frames (limit {})",
                limits.intermediate_channel_frames
            ));
        }
        parts.insert(node_id.clone(), std::sync::Arc::new(padded));
    }
    Ok(parts)
}

fn lower_composition_graph(
    project: &EarlySequenceCompositionProject,
    parts: std::collections::BTreeMap<NodeId, std::sync::Arc<PositionedAudio>>,
    rate: SampleRate,
    limits: &ResourceLimits,
) -> Result<(AudioGraph, std::collections::BTreeMap<NodeId, u32>), String> {
    let mut runtime = AudioGraph::default();
    let ids = project
        .graph
        .nodes
        .keys()
        .enumerate()
        .map(|(index, id)| {
            Ok((
                id.clone(),
                u32::try_from(index).map_err(|_| "Graph has too many Runtime Nodes")?,
            ))
        })
        .collect::<Result<std::collections::BTreeMap<_, _>, String>>()?;
    let mut sources = 0usize;
    let mut next_runtime_id =
        u32::try_from(project.graph.nodes.len()).map_err(|_| "Graph has too many Runtime Nodes")?;
    let mut lowered_inputs = std::collections::BTreeMap::new();
    for (node_id, definition) in &project.graph.nodes {
        let runtime_id = ids[node_id];
        let (operation, input_count) = match definition {
            NodeDefinition::SequenceRenderer(_) => {
                let audio = parts
                    .get(node_id)
                    .ok_or_else(|| format!("Sequence Renderer `{node_id}` was not rendered"))?;
                sources += 1;
                (AudioOp::Source(audio.clone()), 0)
            }
            NodeDefinition::SampleRenderer(_) => {
                let audio = parts
                    .get(node_id)
                    .ok_or_else(|| format!("Sample Renderer `{node_id}` was not rendered"))?;
                sources += 1;
                (
                    AudioOp::SourceWithReproducibility(audio.clone(), Reproducibility::Pure),
                    0,
                )
            }
            NodeDefinition::Primitive(node) => {
                let (op, mut inputs) =
                    crate::project_render::lower_primitive_with_limits(node, rate, limits)?;
                crate::project_render::assign_control_ids(&mut inputs, &mut next_runtime_id)?;
                if matches!(op, AudioOp::Sine(_) | AudioOp::Oscillator(_)) {
                    return Err(
                        "top-level oscillator Nodes are outside composed Sequence rendering".into(),
                    );
                }
                lowered_inputs.insert(node_id.clone(), inputs.clone());
                for input in &inputs {
                    if let crate::project_render::LoweredInput::Control { value, runtime_id } =
                        input
                    {
                        let signal = functone_dsp::ControlSignal::constant(*value)
                            .map_err(|e| format!("invalid constant Control: {e:?}"))?;
                        runtime
                            .add_node(*runtime_id, AudioOp::ControlSource(signal), 0, 1)
                            .map_err(|e| format!("could not create Control source: {e:?}"))?;
                    }
                }
                (op, inputs.len())
            }
            NodeDefinition::GraphInstance(_) => {
                return Err("Graph Instance is outside the Early CLI composition subset".into());
            }
        };
        runtime
            .add_node(runtime_id, operation, input_count, 1)
            .map_err(|error| format!("could not create composed Node `{node_id}`: {error:?}"))?;
    }
    if sources == 0 {
        return Err("selected Graph contains no rendered Sequence or Sample source".into());
    }
    let part_dimensions = parts
        .iter()
        .map(|(id, audio)| {
            let start = audio.start().get();
            let end = audio
                .start()
                .checked_add(FrameCount::new(audio.buffer().frame_count() as u64))
                .map(|p| p.get())
                .unwrap_or(i64::MAX);
            (id.clone(), (start, end, audio.buffer().channel_count()))
        })
        .collect();
    preflight_composition_graph_dimensions(project, &part_dimensions, rate, limits, None)?;
    for (node_id, definition) in &project.graph.nodes {
        let NodeDefinition::Primitive(_) = definition else {
            continue;
        };
        let inputs = lowered_inputs
            .get(node_id)
            .ok_or("composed Node inputs were not lowered")?;
        for (input_index, source) in inputs.iter().enumerate() {
            let source_id = match source {
                crate::project_render::LoweredInput::Audio(reference) => {
                    if reference.port.as_str() != "audio" || !ids.contains_key(&reference.node) {
                        return Err(format!(
                            "Node `{node_id}` references a missing or unsupported output"
                        ));
                    }
                    ids[&reference.node]
                }
                crate::project_render::LoweredInput::Control { runtime_id, .. } => *runtime_id,
                crate::project_render::LoweredInput::ControlOutput(reference) => {
                    if reference.port.as_str() != "control" || !ids.contains_key(&reference.node) {
                        return Err(format!(
                            "Node `{node_id}` references a missing or unsupported Control output"
                        ));
                    }
                    ids[&reference.node]
                }
            };
            runtime
                .connect(
                    source_id,
                    0,
                    ids[node_id],
                    u32::try_from(input_index).map_err(|_| "Node input index exceeds u32")?,
                )
                .map_err(|error| {
                    format!("invalid composed Graph connection at `{node_id}`: {error:?}")
                })?;
        }
    }
    Ok((runtime, ids))
}

fn voice_harmonic_partials(definition: &GraphDefinition) -> Result<u64, String> {
    definition.nodes.values().try_fold(0_u64, |total, node| {
        let NodeDefinition::Primitive(node) = node else {
            return Err("Graph Instances are outside the early Voice subset".into());
        };
        if node.operation.as_str() != "harmonic_stack" {
            return Ok(total);
        }
        let partials = match node.parameters.get("partials") {
            Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(value))))
                if (1..=64).contains(value) =>
            {
                u64::from(*value)
            }
            _ => {
                return Err("HarmonicStack partials must be a literal u32 in 1..=64".into());
            }
        };
        total
            .checked_add(partials)
            .ok_or_else(|| "HarmonicStack partial count overflow".to_owned())
    })
}

fn pitch_curve_gm_partial_count(
    definition: &GraphDefinition,
    arguments: &std::collections::BTreeMap<ParameterId, StaticBinding>,
    plan: &ProjectScheduledNote,
) -> Result<u64, String> {
    if plan.pitch_curve.is_none() {
        return Ok(0);
    }
    let mut values = std::collections::BTreeMap::new();
    for (id, binding) in arguments {
        values.insert(id.clone(), resolve_note_binding(binding, plan)?);
    }
    definition.nodes.values().try_fold(0_u64, |total, node| {
        let NodeDefinition::Primitive(node) = node else {
            return Err("Graph Instances are outside the early Voice subset".into());
        };
        if node.operation.as_str() != "gm_instrument" {
            return Ok(total);
        }
        let program = voice_u32(node, "program_number", &values, plan)?
            .ok_or_else(|| "GM Instrument requires program_number".to_owned())?;
        let preset = gm_preset_for_program(program)?;
        if !preset.supports_pitch_curve() {
            return Err(format!(
                "Pitch Curve is not supported by GM Instrument Program {program} (`{}`); supported program: 39 (Synth Bass 1)",
                preset.name()
            ));
        }
        // GM Program 39's variable-frequency generator evaluates the same
        // configured 16-partial stack as its fixed-frequency implementation.
        total
            .checked_add(16)
            .ok_or_else(|| "GM Pitch Curve partial count overflow".to_owned())
    })
}

fn preflight_composition_graph_dimensions(
    project: &EarlySequenceCompositionProject,
    part_dimensions: &std::collections::BTreeMap<NodeId, (i64, i64, usize)>,
    rate: SampleRate,
    limits: &ResourceLimits,
    selected_node: Option<&NodeId>,
) -> Result<CompositionEstimate, String> {
    let mut dimensions = std::collections::BTreeMap::<NodeId, (i64, i64, usize)>::new();
    let mut accounted_samples = 0_u64;
    let mut accounted_harmonic_work = 0_u64;
    while dimensions.len() < project.graph.nodes.len() {
        let previous = dimensions.len();
        for (id, definition) in &project.graph.nodes {
            if dimensions.contains_key(id) {
                continue;
            }
            let result = match definition {
                NodeDefinition::SequenceRenderer(_) | NodeDefinition::SampleRenderer(_) => {
                    part_dimensions.get(id).copied()
                }
                NodeDefinition::Primitive(node) => {
                    let (operation, inputs) =
                        crate::project_render::lower_primitive_for_preflight_with_limits(
                            node, rate, limits,
                        )?;
                    for input in &inputs {
                        if let crate::project_render::LoweredInput::ControlOutput(reference) = input
                        {
                            crate::project_render::validate_control_node_output(
                                project.graph.nodes.get(&reference.node),
                                reference,
                            )?;
                        }
                    }
                    if inputs
                        .iter()
                        .filter_map(|input| match input {
                            crate::project_render::LoweredInput::Audio(reference) => {
                                Some(reference)
                            }
                            crate::project_render::LoweredInput::Control { .. } => None,
                            crate::project_render::LoweredInput::ControlOutput(_) => None,
                        })
                        .any(|input| !dimensions.contains_key(&input.node))
                    {
                        None
                    } else {
                        match operation {
                            AudioOp::Source(source)
                            | AudioOp::SourceWithReproducibility(source, _) => {
                                let start = source.start().get();
                                let end = source
                                    .start()
                                    .checked_add(FrameCount::new(
                                        source.buffer().frame_count() as u64
                                    ))
                                    .map(|position| position.get())
                                    .unwrap_or(i64::MAX);
                                Some((start, end, source.buffer().channel_count()))
                            }
                            AudioOp::HarmonicStack(spec) => {
                                accounted_harmonic_work = accounted_harmonic_work
                                    .checked_add(
                                        spec.frames
                                            .get()
                                            .checked_mul(spec.partials as u64)
                                            .ok_or("HarmonicStack work estimate overflow")?,
                                    )
                                    .ok_or("HarmonicStack work estimate overflow")?;
                                if accounted_harmonic_work > limits.harmonic_stack_partial_frames {
                                    return Err(format!(
                                        "composed Graph exceeds the Early CLI limit of {} HarmonicStack partial-frames",
                                        limits.harmonic_stack_partial_frames
                                    ));
                                }
                                let frames = i64::try_from(spec.frames.get())
                                    .map_err(|_| "HarmonicStack frame extent overflow")?;
                                Some((0, frames, 1))
                            }
                            AudioOp::Sine(spec) => {
                                let frames = i64::try_from(spec.frames.get())
                                    .map_err(|_| "Sine frame extent overflow")?;
                                Some((0, frames, 1))
                            }
                            AudioOp::ControlSource(_) => Some((0, 0, 0)),
                            AudioOp::Oscillator(spec) => {
                                let frames = i64::try_from(spec.frames.get())
                                    .map_err(|_| "Oscillator frame extent overflow")?;
                                Some((0, frames, 1))
                            }
                            AudioOp::Gain(_) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Gain `{id}` requires one input"));
                                }
                                Some(
                                    dimensions
                                        [&crate::project_render::audio_reference(&inputs[0])?.node],
                                )
                            }
                            AudioOp::Biquad(_)
                            | AudioOp::Wah(_)
                            | AudioOp::Compressor(_)
                            | AudioOp::Limiter(_)
                            | AudioOp::Waveshaper(_) => {
                                let main = inputs
                                    .iter()
                                    .find_map(|input| match input {
                                        crate::project_render::LoweredInput::Audio(reference) => {
                                            Some(reference)
                                        }
                                        _ => None,
                                    })
                                    .ok_or("effect has no main Audio input")?;
                                Some(dimensions[&main.node])
                            }
                            AudioOp::GuitarAmp(spec) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Guitar Amp `{id}` requires one input"));
                                }
                                let input = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                let frames = usize::try_from(input.1 as i128 - input.0 as i128)
                                    .map_err(|_| "Guitar Amp input frame count is invalid")?;
                                functone_dsp::guitar_amp_buffer_plan(spec, frames, input.2)
                                    .map_err(|error| {
                                        format!("Guitar Amp `{id}` buffer plan failed: {error}")
                                    })?;
                                Some(input)
                            }
                            AudioOp::GuitarCabinet(spec) => {
                                if inputs.len() != 1 {
                                    return Err(format!(
                                        "Guitar Cabinet `{id}` requires one input"
                                    ));
                                }
                                let input = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                let frames = usize::try_from(input.1 as i128 - input.0 as i128)
                                    .map_err(|_| "Guitar Cabinet input frame count is invalid")?;
                                functone_dsp::guitar_cabinet_buffer_plan(spec, frames, input.2)
                                    .map_err(|error| {
                                        format!("Guitar Cabinet `{id}` buffer plan failed: {error}")
                                    })?;
                                Some(input)
                            }
                            AudioOp::Reverb(_)
                            | AudioOp::FdnReverb(_)
                            | AudioOp::Delay(_)
                            | AudioOp::ModulatedDelay(_)
                            | AudioOp::TapeSim(_)
                            | AudioOp::RotarySpeaker(_) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Effect Preset `{id}` requires one input"));
                                }
                                Some(
                                    dimensions
                                        [&crate::project_render::audio_reference(&inputs[0])?.node],
                                )
                            }
                            AudioOp::Distortion(spec) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Distortion `{id}` requires one input"));
                                }
                                let input = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                let frames = usize::try_from(input.1 as i128 - input.0 as i128)
                                    .map_err(|_| "Distortion input frame count is invalid")?;
                                functone_dsp::distortion_buffer_plan(spec, frames, input.2)
                                    .map_err(|error| {
                                        format!(
                                            "Distortion `{id}` auxiliary buffer plan failed (limit {} bytes): {error}",
                                            functone_dsp::MAX_DISTORTION_AUXILIARY_BYTES
                                        )
                                    })?;
                                Some(input)
                            }
                            AudioOp::StereoFdnReverb(spec) => {
                                if inputs.len() != 1 {
                                    return Err(format!(
                                        "Stereo FDN Reverb `{id}` requires one input"
                                    ));
                                }
                                let (start, end, channels) = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                if !(1..=2).contains(&channels) {
                                    return Err(format!(
                                        "Stereo FDN Reverb `{id}` accepts Mono or Stereo input"
                                    ));
                                }
                                let frames = u64::try_from(end as i128 - start as i128)
                                    .map_err(|_| "Stereo FDN frame extent is invalid")?;
                                crate::project_render::check_stereo_fdn_internal_buffers(
                                    spec, frames, limits,
                                )?;
                                Some((start, end, 2))
                            }
                            AudioOp::StereoChorus(spec) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Stereo Chorus `{id}` requires one input"));
                                }
                                let (start, end, channels) = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                if !(1..=2).contains(&channels) {
                                    return Err(format!(
                                        "Stereo Chorus `{id}` accepts Mono or Stereo input"
                                    ));
                                }
                                functone_dsp::stereo_chorus_buffer_plan(spec).map_err(|error| {
                                    format!("Stereo Chorus `{id}` buffer plan failed: {error}")
                                })?;
                                Some((start, end, 2))
                            }
                            AudioOp::Tremolo(_) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Tremolo `{id}` requires one input"));
                                }
                                Some(
                                    dimensions
                                        [&crate::project_render::audio_reference(&inputs[0])?.node],
                                )
                            }
                            AudioOp::AutoWah(_) | AudioOp::LfoWah(_) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Wah `{id}` requires one Audio input"));
                                }
                                Some(
                                    dimensions
                                        [&crate::project_render::audio_reference(&inputs[0])?.node],
                                )
                            }
                            AudioOp::AutoPan(_) => {
                                if inputs.len() != 1 {
                                    return Err(format!("Auto Pan `{id}` requires one input"));
                                }
                                let (start, end, channels) = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                if !(1..=2).contains(&channels) {
                                    return Err(format!(
                                        "Auto Pan `{id}` accepts Mono or Stereo input"
                                    ));
                                }
                                Some((start, end, 2))
                            }
                            AudioOp::StereoFdnReverbEarlyReflections(spec) => {
                                if inputs.len() != 1 {
                                    return Err(format!(
                                        "Stereo FDN Reverb `{id}` requires one input"
                                    ));
                                }
                                let (start, end, channels) = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                if !(1..=2).contains(&channels) {
                                    return Err(format!(
                                        "Stereo FDN Reverb `{id}` accepts Mono or Stereo input"
                                    ));
                                }
                                let frames = u64::try_from(end as i128 - start as i128)
                                    .map_err(|_| "Stereo FDN frame extent is invalid")?;
                                crate::project_render::check_stereo_fdn_internal_buffers_with_early_reflections(
                                    spec.reverb, spec.early_reflections_mix, frames, limits,
                                )?;
                                Some((start, end, 2))
                            }
                            AudioOp::AudioPad { tail_frames } => {
                                if inputs.len() != 1 {
                                    return Err(format!("Audio Pad `{id}` requires one input"));
                                }
                                let (start, end, channels) = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                let tail = i64::try_from(tail_frames.get())
                                    .map_err(|_| "Audio Pad tail exceeds frame range")?;
                                let end = end
                                    .checked_add(tail)
                                    .ok_or("Audio Pad frame range overflow")?;
                                Some((start, end, channels))
                            }
                            AudioOp::Vocoder(_) => {
                                if inputs.len() != 2 {
                                    return Err(format!(
                                        "Vocoder Effect Preset `{id}` requires two inputs"
                                    ));
                                }
                                let left = dimensions
                                    [&crate::project_render::audio_reference(&inputs[0])?.node];
                                let right = dimensions
                                    [&crate::project_render::audio_reference(&inputs[1])?.node];
                                if left != right {
                                    return Err("Vocoder inputs must have matching frame and channel counts".into());
                                }
                                Some(left)
                            }
                            AudioOp::Mix { matrix } => {
                                let mut start = i64::MAX;
                                let mut end = i64::MIN;
                                let mut columns = 0_usize;
                                for input in &inputs {
                                    let reference = crate::project_render::audio_reference(input)?;
                                    let (input_start, input_end, channels) =
                                        dimensions[&reference.node];
                                    start = start.min(input_start);
                                    end = end.max(input_end);
                                    columns = columns
                                        .checked_add(channels)
                                        .ok_or("Mix channel count overflow")?;
                                }
                                if inputs.is_empty() {
                                    start = 0;
                                    end = 0;
                                }
                                if matrix.is_empty()
                                    || matrix.iter().any(|row| row.len() != columns)
                                {
                                    return Err(format!(
                                        "Mix matrix at `{id}` does not match input channel count {columns}"
                                    ));
                                }
                                Some((start, end, matrix.len()))
                            }
                            _ => return Err(format!("unsupported composed operation at `{id}`")),
                        }
                    }
                }
                NodeDefinition::GraphInstance(_) => {
                    return Err(format!(
                        "Graph Instance `{id}` is outside the composition subset"
                    ));
                }
            };
            if let Some((start, end, channels)) = result {
                let frames = u64::try_from(end as i128 - start as i128)
                    .map_err(|_| format!("Graph Node `{id}` has an invalid frame range"))?;
                if frames > limits.output_frames {
                    return Err(format!("Graph Node `{id}` exceeds the output-frame limit"));
                }
                let samples = frames
                    .checked_mul(channels as u64)
                    .ok_or("Graph sample count overflow")?;
                accounted_samples = accounted_samples
                    .checked_add(samples)
                    .ok_or("Graph memory bound overflow")?;
                if accounted_samples > limits.intermediate_channel_frames {
                    return Err(format!(
                        "Resource limit exceeded: intermediate_channel_frames requires {accounted_samples} (limit {})",
                        limits.intermediate_channel_frames
                    ));
                }
                dimensions.insert(id.clone(), (start, end, channels));
            }
        }
        if dimensions.len() == previous {
            return Err("composed Graph contains a cycle or unresolved connection".into());
        }
    }
    let target_node = if let Some(node_id) = selected_node {
        node_id.clone()
    } else {
        let output = project
            .graph
            .outputs
            .get(&project.output_id)
            .ok_or("selected output is missing")?;
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err("selected Graph Output must use a node_output binding".into());
        };
        if source.port.as_str() != "audio" {
            return Err("selected Graph Output must be audio".into());
        }
        source.node.clone()
    };
    let (start, end, channels) = *dimensions
        .get(&target_node)
        .ok_or_else(|| format!("selected Audio Node `{target_node}` is unresolved"))?;
    if start != 0 {
        return Err(format!(
            "selected Audio Node `{target_node}` does not begin at frame zero"
        ));
    }
    let frames =
        u64::try_from(end as i128 - start as i128).map_err(|_| "output frame range overflow")?;
    if frames
        .checked_mul(channels as u64)
        .ok_or("output size overflow")?
        > limits.intermediate_channel_frames
    {
        let samples = frames
            .checked_mul(channels as u64)
            .ok_or("output size overflow")?;
        return Err(format!(
            "Resource limit exceeded: intermediate_channel_frames requires {samples} (limit {})",
            limits.intermediate_channel_frames
        ));
    }
    Ok(CompositionEstimate {
        output_frames: frames,
        output_channels: channels,
        intermediate_channel_frames: accounted_samples,
        harmonic_partial_frames: accounted_harmonic_work,
        node_audio_dimensions: dimensions,
    })
}

struct LoweredVoiceNode {
    project_id: NodeId,
    runtime_id: u32,
    operation: AudioOp,
    inputs: Vec<NodeOutputRef>,
    control_position: Option<f64>,
}

fn validate_pitch_curve_voice_graph(
    definition: &GraphDefinition,
    arguments: &std::collections::BTreeMap<ParameterId, StaticBinding>,
    values: &std::collections::BTreeMap<ParameterId, TypedLiteral>,
    plan: &ProjectScheduledNote,
) -> Result<(), String> {
    let mut frequency_sources = 0_usize;
    for (id, node_definition) in &definition.nodes {
        let NodeDefinition::Primitive(node) = node_definition else {
            return Err(format!(
                "Pitch Curve does not support non-primitive Voice Node `{id}`"
            ));
        };
        match node.operation.as_str() {
            "sine" | "oscillator" | "harmonic_stack" | "formant_synth" => {
                let follows_note_frequency = node.parameters.iter().any(|(parameter, binding)| {
                    if parameter.as_str() != "frequency_hz" {
                        return false;
                    }
                    match binding {
                        StaticBinding::NoteField(NoteField::FrequencyHz) => true,
                        StaticBinding::Parameter(parameter) => {
                            arguments.get(parameter).is_some_and(|argument| {
                                matches!(argument, StaticBinding::NoteField(NoteField::FrequencyHz))
                            })
                        }
                        _ => false,
                    }
                });
                if !follows_note_frequency {
                    return Err(format!(
                        "Pitch Curve requires `{}` Node `{id}` frequency_hz to use Note Field `frequency_hz`",
                        node.operation
                    ));
                }
                frequency_sources = frequency_sources
                    .checked_add(1)
                    .ok_or("Pitch Curve frequency source count overflow")?;
            }
            "source_preset" => {
                let follows_note_frequency =
                    node.parameters
                        .get("frequency_hz")
                        .is_some_and(|binding| match binding {
                            StaticBinding::NoteField(NoteField::FrequencyHz) => true,
                            StaticBinding::Parameter(parameter) => {
                                arguments.get(parameter).is_some_and(|argument| {
                                    matches!(
                                        argument,
                                        StaticBinding::NoteField(NoteField::FrequencyHz)
                                    )
                                })
                            }
                            _ => false,
                        });
                if !follows_note_frequency {
                    return Err(format!(
                        "Pitch Curve requires Source Preset Node `{id}` frequency_hz to use Note Field `frequency_hz`"
                    ));
                }
                let preset_id = match voice_value(node, "preset_id", values, plan)? {
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value)) => value,
                    _ => {
                        return Err(format!(
                            "Source Preset Node `{id}` requires a string preset_id"
                        ));
                    }
                };
                let preset = source_preset_for_name(&preset_id)?;
                if !preset.supports_pitch_curve() {
                    return Err(format!(
                        "Pitch Curve is not supported by Source Preset `{preset_id}`; inspect `functone presets list --kind source --json` for supported definitions"
                    ));
                }
                frequency_sources = frequency_sources
                    .checked_add(1)
                    .ok_or("Pitch Curve frequency source count overflow")?;
            }
            "gm_instrument" => {
                let follows_note_frequency =
                    node.parameters
                        .get("frequency_hz")
                        .is_some_and(|binding| match binding {
                            StaticBinding::NoteField(NoteField::FrequencyHz) => true,
                            StaticBinding::Parameter(parameter) => {
                                arguments.get(parameter).is_some_and(|argument| {
                                    matches!(
                                        argument,
                                        StaticBinding::NoteField(NoteField::FrequencyHz)
                                    )
                                })
                            }
                            _ => false,
                        });
                if !follows_note_frequency {
                    return Err(format!(
                        "Pitch Curve requires GM Instrument Node `{id}` frequency_hz to use Note Field `frequency_hz`"
                    ));
                }
                let program = voice_u32(node, "program_number", values, plan)?
                    .ok_or_else(|| format!("GM Instrument Node `{id}` requires program_number"))?;
                let preset = gm_preset_for_program(program)?;
                if !preset.supports_pitch_curve() {
                    return Err(format!(
                        "Pitch Curve is not supported by GM Instrument Program {program} (`{}`); supported program: 39 (Synth Bass 1)",
                        preset.name()
                    ));
                }
                frequency_sources = frequency_sources
                    .checked_add(1)
                    .ok_or("Pitch Curve frequency source count overflow")?;
            }
            "gain" | "mix_matrix" | "reverse" | "biquad" | "compressor" | "limiter" | "delay"
            | "modulated_delay" | "stereo_chorus" | "tremolo" | "auto_pan" | "wah" | "auto_wah"
            | "lfo_wah" | "waveshaper" | "distortion" | "guitar_amp" | "guitar_cabinet"
            | "reverb" | "fdn_reverb" | "stereo_fdn_reverb" | "audio_pad" | "effect_preset" => {}
            _ => {
                return Err(format!(
                    "Pitch Curve is not supported by Voice Node `{id}` operation `{}`",
                    node.operation
                ));
            }
        }
    }
    if frequency_sources == 0 {
        return Err(
            "Pitch Curve requires at least one supported NoteField-frequency Sine, Oscillator, HarmonicStack, or GM Synth Bass 1 Voice Node".into(),
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn render_voice_graph(
    definition: &GraphDefinition,
    arguments: &std::collections::BTreeMap<ParameterId, StaticBinding>,
    output_id: &str,
    plan: &ProjectScheduledNote,
    rate: SampleRate,
    gate_frames: u64,
    voice_frames: u64,
    envelope: Option<EarlySequenceEnvelope>,
    renderer_channels: usize,
    validation_only: bool,
    limits: &ResourceLimits,
    mut gm_source_cache: Option<&mut GmSourceCache>,
    plugin_authorization: &crate::plugin::PluginAuthorization,
) -> Result<Option<std::sync::Arc<functone_core::PositionedAudio>>, String> {
    if definition.nodes.is_empty() || definition.nodes.len() > 256 {
        return Err("Voice Graph must contain between 1 and 256 Nodes".into());
    }
    let mut values = std::collections::BTreeMap::new();
    for (id, binding) in arguments {
        values.insert(id.clone(), resolve_note_binding(binding, plan)?);
    }
    if plan.pitch_curve.is_some() {
        validate_pitch_curve_voice_graph(definition, arguments, &values, plan)?;
    }
    let contains_plugin_source = definition.nodes.values().any(|node| {
        matches!(node, NodeDefinition::Primitive(node) if node.operation.as_str() == "plugin_source")
    });
    if contains_plugin_source && (plan.pitch_curve.is_some() || plan.formant_curve.is_some()) {
        return Err(
            "plugin_source does not support per-note Pitch or Formant Curves in MP13b".into(),
        );
    }
    if plan.formant_curve.is_some()
        && definition
            .nodes
            .values()
            .filter(|definition| {
                matches!(definition, NodeDefinition::Primitive(node) if node.operation.as_str() == "formant_synth")
            })
            .count()
            != 1
    {
        return Err("Formant Curve requires exactly one formant_synth Voice Node".into());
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
        let mut control_position = None;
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
                if frames > limits.output_frames {
                    return Err(format!(
                        "Resource limit exceeded: output_frames requires {frames} (limit {})",
                        limits.output_frames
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
                if let Some(curve) = plan.pitch_curve.as_ref() {
                    if validation_only {
                        (
                            AudioOp::Sine(SineSpec {
                                frequency_hz,
                                amplitude: Sample::from_raw(0),
                                frames: FrameCount::new(frames),
                                sample_rate: rate,
                                phase_cycles,
                            }),
                            Vec::new(),
                        )
                    } else {
                        let points = curve
                            .iter()
                            .map(|point| {
                                Ok(ControlPoint {
                                    position: FramePosition::new(
                                        i64::try_from(point.frame_offset).map_err(
                                            |_| "Pitch Curve frame exceeds FramePosition",
                                        )?,
                                    ),
                                    value: frequency_hz * point.ratio,
                                    interpolation: Interpolation::Linear,
                                })
                            })
                            .collect::<Result<Vec<_>, &str>>()
                            .map_err(str::to_owned)?;
                        let frequency =
                            ControlSignal::curve(Envelope::new(points).map_err(|error| {
                                format!("Pitch Curve control is invalid: {error:?}")
                            })?);
                        let amplitude_control = ControlSignal::constant(amplitude.to_f64())
                            .map_err(|error| {
                                format!("Pitch Curve amplitude is invalid: {error:?}")
                            })?;
                        let audio = functone_dsp::controlled_sine(
                            &frequency,
                            &amplitude_control,
                            ControlledSineSpec {
                                frames: FrameCount::new(frames),
                                sample_rate: rate,
                                phase_cycles,
                            },
                        )
                        .map_err(|error| format!("Pitch Curve Sine render failed: {error:?}"))?;
                        let positioned = PositionedAudio::new(FramePosition::new(0), audio)
                            .ok_or("Pitch Curve Sine extent is invalid")?;
                        // The pure Source operation's Render Key includes the
                        // generated Q4.28 payload, so differing control curves
                        // that produce different audio cannot alias in cache.
                        (
                            AudioOp::SourceWithReproducibility(
                                std::sync::Arc::new(positioned),
                                Reproducibility::Pure,
                            ),
                            Vec::new(),
                        )
                    }
                } else {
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
            }
            "plugin_source" => {
                if !node.inputs.is_empty() {
                    return Err(format!(
                        "Plugin Source Node `{project_id}` cannot have inputs"
                    ));
                }
                let get_string = |key: &str| -> Result<String, String> {
                    match voice_value(node, key, &values, plan)? {
                        Some(TypedLiteral::String(value)) => Ok(value),
                        _ => Err(format!(
                            "Plugin Source Node `{project_id}` requires literal `{key}`"
                        )),
                    }
                };
                let get_u32 = |key: &str| -> Result<u32, String> {
                    match voice_value(node, key, &values, plan)? {
                        Some(TypedLiteral::U32(value)) => Ok(value),
                        _ => Err(format!(
                            "Plugin Source Node `{project_id}` requires literal `{key}`"
                        )),
                    }
                };
                let get_u64 = |key: &str| -> Result<u64, String> {
                    match voice_value(node, key, &values, plan)? {
                        Some(TypedLiteral::U64(value)) => Ok(value),
                        _ => Err(format!(
                            "Plugin Source Node `{project_id}` requires literal `{key}`"
                        )),
                    }
                };
                let plugin_id = get_string("plugin_id")?;
                let plugin_version = get_string("plugin_version")?;
                let module_sha256 = get_string("module_sha256")?;
                let sample_rate = get_u32("sample_rate")?;
                let channel_count = get_u32("channel_count")?;
                let seed = get_u64("seed")?;
                if sample_rate != rate.get() || channel_count != 1 {
                    return Err(format!(
                        "Plugin Source Node `{project_id}` has incompatible Sample Rate or Channel Count"
                    ));
                }
                if !plan.amplitude.is_finite() || !(0.0..=1.0).contains(&plan.amplitude) {
                    return Err(format!(
                        "Plugin Source Node `{project_id}` Note amplitude must be a finite plugin velocity in 0..=1"
                    ));
                }
                let frequency_hz = match plan.pitch {
                    PlannedPitch::FrequencyHz(frequency) => frequency,
                    PlannedPitch::GmPercussion(_) => {
                        return Err("plugin_source does not accept GM Percussion Notes".into());
                    }
                };
                let mut frames = voice_frames_parameter(node, &values, plan)?.ok_or_else(|| {
                    format!("Plugin Source Node `{project_id}` is missing frames")
                })?;
                if envelope.is_some()
                    && frames == gate_frames
                    && sine_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "Plugin Source Node `{project_id}` renders {frames} frames; this Voice requires {voice_frames}"
                    ));
                }
                if frames > limits.output_frames {
                    return Err(format!(
                        "Resource limit exceeded: output_frames requires {frames} (limit {})",
                        limits.output_frames
                    ));
                }
                let frequency =
                    voice_f64(node, "frequency_hz", &values, plan)?.ok_or_else(|| {
                        format!("Plugin Source Node `{project_id}` is missing frequency_hz")
                    })?;
                if (frequency - frequency_hz).abs() > f64::EPSILON {
                    return Err(
                        "plugin_source frequency_hz must bind NoteField frequency_hz".into(),
                    );
                }
                let _ = plugin_version;
                let _ = module_sha256;
                if validation_only {
                    (
                        AudioOp::Sine(SineSpec {
                            frequency_hz,
                            amplitude: Sample::from_raw(0),
                            frames: FrameCount::new(frames),
                            sample_rate: rate,
                            phase_cycles: 0.0,
                        }),
                        Vec::new(),
                    )
                } else {
                    #[cfg(feature = "plugin-wasmtime")]
                    {
                        let plugin_parameters = crate::plugin::node_parameter_values(node)?;
                        let samples = crate::plugin::render_source(
                            plugin_authorization,
                            &plugin_id,
                            functone_plugin_host::VoiceContextV1 {
                                sample_rate,
                                channel_count,
                                voice_start_frame: u64::try_from(plan.start_frame.get()).map_err(
                                    |_| "Plugin Source Voice Start Frame must be nonnegative",
                                )?,
                                seed,
                                frequency_hz,
                                velocity: plan.amplitude,
                                gate_frames,
                            },
                            frames,
                            &plugin_parameters,
                        )?;
                        let audio = functone_core::AudioBuffer::from_channels(vec![
                            samples.into_iter().map(Sample::from_raw).collect(),
                        ])
                        .map_err(|error| format!("Plugin Source audio is invalid: {error:?}"))?;
                        let positioned = PositionedAudio::new(FramePosition::new(0), audio)
                            .ok_or("Plugin Source audio extent is invalid")?;
                        (
                            AudioOp::SourceWithReproducibility(
                                std::sync::Arc::new(positioned),
                                Reproducibility::Impure,
                            ),
                            Vec::new(),
                        )
                    }
                    #[cfg(not(feature = "plugin-wasmtime"))]
                    {
                        let _ = (plugin_authorization, plugin_id, seed);
                        return Err("Project requires plugin_source, but plugin execution is disabled; rebuild with --features plugin-wasmtime".into());
                    }
                }
            }
            "oscillator" => {
                if !node.inputs.is_empty() {
                    return Err(format!("Oscillator Node `{project_id}` cannot have inputs"));
                }
                for key in node.parameters.keys() {
                    if !matches!(
                        key.as_str(),
                        "waveform"
                            | "frequency_hz"
                            | "amplitude"
                            | "frames"
                            | "phase_cycles"
                            | "duty_cycle"
                    ) {
                        return Err(format!(
                            "Oscillator Node `{project_id}` has unsupported Parameter `{key}`"
                        ));
                    }
                }
                let waveform = match voice_value(node, "waveform", &values, plan)? {
                    Some(TypedLiteral::Enum(value)) => value,
                    Some(_) => {
                        return Err(format!(
                            "Oscillator Node `{project_id}` waveform must be an enum literal"
                        ));
                    }
                    None => {
                        return Err(format!(
                            "Oscillator Node `{project_id}` is missing waveform"
                        ));
                    }
                };
                let frequency_hz =
                    voice_f64(node, "frequency_hz", &values, plan)?.ok_or_else(|| {
                        format!("Oscillator Node `{project_id}` is missing frequency_hz")
                    })?;
                let lowering_frequency_hz = plan
                    .pitch_curve
                    .as_ref()
                    .and_then(|curve| curve.first())
                    .map(|point| frequency_hz * point.ratio)
                    .unwrap_or(frequency_hz);
                let mut frames = voice_frames_parameter(node, &values, plan)?
                    .ok_or_else(|| format!("Oscillator Node `{project_id}` is missing frames"))?;
                if envelope.is_some()
                    && frames == gate_frames
                    && sine_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "Oscillator Node `{project_id}` renders {frames} frames; this Voice requires {voice_frames}"
                    ));
                }
                let amplitude = voice_f64(node, "amplitude", &values, plan)?.unwrap_or(1.0);
                let phase_cycles = voice_f64(node, "phase_cycles", &values, plan)?.unwrap_or(0.0);
                let duty_cycle = voice_f64(node, "duty_cycle", &values, plan)?;
                let spec = crate::project_render::lower_oscillator_values(
                    &waveform,
                    lowering_frequency_hz,
                    amplitude,
                    frames,
                    phase_cycles,
                    duty_cycle,
                    rate,
                    limits,
                    &format!("Voice Node `{project_id}`"),
                )?;
                if let Some(curve) = plan.pitch_curve.as_ref() {
                    for point in curve {
                        let controlled_frequency = frequency_hz * point.ratio;
                        if !controlled_frequency.is_finite()
                            || controlled_frequency <= 0.0
                            || controlled_frequency >= f64::from(rate.get()) / 2.0
                            || oscillator_phase_increment(controlled_frequency, rate).is_none()
                        {
                            return Err(format!(
                                "Voice Node `{project_id}` Pitch Curve frequency must be in (0, Nyquist) and representable by the oscillator phase accumulator"
                            ));
                        }
                    }
                    if validation_only {
                        (
                            AudioOp::Oscillator(crate::project_render::lower_oscillator_values(
                                &waveform,
                                frequency_hz,
                                0.0,
                                frames,
                                phase_cycles,
                                duty_cycle,
                                rate,
                                limits,
                                &format!("Voice Node `{project_id}`"),
                            )?),
                            Vec::new(),
                        )
                    } else {
                        let points = curve
                            .iter()
                            .map(|point| {
                                Ok(ControlPoint {
                                    position: FramePosition::new(
                                        i64::try_from(point.frame_offset).map_err(
                                            |_| "Pitch Curve frame exceeds FramePosition",
                                        )?,
                                    ),
                                    value: frequency_hz * point.ratio,
                                    interpolation: Interpolation::Linear,
                                })
                            })
                            .collect::<Result<Vec<_>, &str>>()
                            .map_err(str::to_owned)?;
                        let frequency =
                            ControlSignal::curve(Envelope::new(points).map_err(|error| {
                                format!("Pitch Curve control is invalid: {error:?}")
                            })?);
                        let amplitude_control = ControlSignal::constant(spec.amplitude.to_f64())
                            .map_err(|error| {
                                format!("Pitch Curve amplitude is invalid: {error:?}")
                            })?;
                        let audio = controlled_oscillator(
                            &frequency,
                            &amplitude_control,
                            ControlledOscillatorSpec {
                                waveform: spec.waveform,
                                frames: spec.frames,
                                sample_rate: spec.sample_rate,
                                phase_cycles: spec.phase_cycles,
                                duty_cycle: spec.duty_cycle,
                            },
                        )
                        .map_err(|error| {
                            format!("Pitch Curve Oscillator render failed: {error:?}")
                        })?;
                        let positioned = PositionedAudio::new(FramePosition::new(0), audio)
                            .ok_or("Pitch Curve Oscillator extent is invalid")?;
                        (
                            AudioOp::SourceWithReproducibility(
                                std::sync::Arc::new(positioned),
                                Reproducibility::Pure,
                            ),
                            Vec::new(),
                        )
                    }
                } else {
                    (AudioOp::Oscillator(spec), Vec::new())
                }
            }
            "harmonic_stack" => {
                if !node.inputs.is_empty() {
                    return Err(format!(
                        "HarmonicStack Node `{project_id}` cannot have inputs"
                    ));
                }
                for key in node.parameters.keys() {
                    if !matches!(
                        key.as_str(),
                        "frequency_hz"
                            | "partials"
                            | "rolloff"
                            | "decay_rate_per_second"
                            | "amplitude"
                            | "phase_cycles"
                            | "frames"
                    ) {
                        return Err(format!(
                            "HarmonicStack Node `{project_id}` has an unsupported Parameter `{key}`"
                        ));
                    }
                }
                let frequency_hz =
                    voice_f64(node, "frequency_hz", &values, plan)?.ok_or_else(|| {
                        format!("HarmonicStack Node `{project_id}` is missing frequency_hz")
                    })?;
                let lowering_frequency_hz = plan
                    .pitch_curve
                    .as_ref()
                    .and_then(|curve| curve.first())
                    .map(|point| frequency_hz * point.ratio)
                    .unwrap_or(frequency_hz);
                let nyquist = f64::from(rate.get()) / 2.0;
                let effective_frequencies = plan.pitch_curve.as_ref().map_or_else(
                    || vec![frequency_hz],
                    |curve| {
                        curve
                            .iter()
                            .map(|point| frequency_hz * point.ratio)
                            .collect()
                    },
                );
                if effective_frequencies.iter().any(|frequency| {
                    !frequency.is_finite() || *frequency <= 0.0 || *frequency >= nyquist
                }) {
                    return Err(format!(
                        "HarmonicStack Node `{project_id}` Pitch Curve frequency is outside (0, Nyquist)"
                    ));
                }
                let partials = match voice_value(node, "partials", &values, plan)? {
                    Some(TypedLiteral::U32(value)) if (1..=64).contains(&value) => value,
                    Some(TypedLiteral::U32(_)) => {
                        return Err(format!(
                            "HarmonicStack Node `{project_id}` partials must be in 1..=64"
                        ));
                    }
                    Some(_) => {
                        return Err(format!(
                            "HarmonicStack Node `{project_id}` partials must resolve to u32"
                        ));
                    }
                    None => {
                        return Err(format!(
                            "HarmonicStack Node `{project_id}` is missing partials"
                        ));
                    }
                };
                let partials = usize::try_from(partials)
                    .map_err(|_| "HarmonicStack partial count exceeds host range")?;
                let rolloff = voice_f64(node, "rolloff", &values, plan)?.ok_or_else(|| {
                    format!("HarmonicStack Node `{project_id}` is missing rolloff")
                })?;
                if !rolloff.is_finite() || rolloff < 0.0 {
                    return Err(format!(
                        "HarmonicStack Node `{project_id}` rolloff must be finite and nonnegative"
                    ));
                }
                let decay_rate_per_second =
                    voice_f64(node, "decay_rate_per_second", &values, plan)?.ok_or_else(|| {
                        format!(
                            "HarmonicStack Node `{project_id}` is missing decay_rate_per_second"
                        )
                    })?;
                if !decay_rate_per_second.is_finite() || decay_rate_per_second < 0.0 {
                    return Err(format!(
                        "HarmonicStack Node `{project_id}` decay_rate_per_second must be finite and nonnegative"
                    ));
                }
                let amplitude = voice_f64(node, "amplitude", &values, plan)?.ok_or_else(|| {
                    format!("HarmonicStack Node `{project_id}` is missing amplitude")
                })?;
                let amplitude = crate::project_render::checked_sample(
                    amplitude,
                    &format!("{project_id}.amplitude"),
                )?;
                let phase_cycles =
                    voice_f64(node, "phase_cycles", &values, plan)?.ok_or_else(|| {
                        format!("HarmonicStack Node `{project_id}` is missing phase_cycles")
                    })?;
                if !phase_cycles.is_finite() {
                    return Err(format!(
                        "HarmonicStack Node `{project_id}` phase_cycles must be finite"
                    ));
                }
                let mut frames = voice_frames_parameter(node, &values, plan)?.ok_or_else(|| {
                    format!("HarmonicStack Node `{project_id}` is missing frames")
                })?;
                if envelope.is_some()
                    && frames == gate_frames
                    && voice_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "HarmonicStack Node `{project_id}` renders {frames} frames; this Voice requires {voice_frames}"
                    ));
                }
                let partial_work = u64::try_from(partials)
                    .ok()
                    .and_then(|partials| frames.checked_mul(partials))
                    .ok_or_else(|| "HarmonicStack partial-frame estimate overflow".to_owned())?;
                if partial_work > limits.harmonic_stack_partial_frames {
                    return Err(format!(
                        "Resource limit exceeded: harmonic_stack_partial_frames requires {partial_work} (limit {})",
                        limits.harmonic_stack_partial_frames
                    ));
                }
                let spec = HarmonicStackSpec {
                    frequency_hz: lowering_frequency_hz,
                    partials,
                    rolloff,
                    decay_rate_per_second,
                    amplitude,
                    phase_cycles,
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                };
                if let Some(curve) = plan.pitch_curve.as_ref() {
                    if validation_only {
                        (AudioOp::HarmonicStack(spec), Vec::new())
                    } else {
                        let points = curve
                            .iter()
                            .map(|point| {
                                Ok(ControlPoint {
                                    position: FramePosition::new(
                                        i64::try_from(point.frame_offset).map_err(
                                            |_| "Pitch Curve frame exceeds FramePosition",
                                        )?,
                                    ),
                                    value: frequency_hz * point.ratio,
                                    interpolation: Interpolation::Linear,
                                })
                            })
                            .collect::<Result<Vec<_>, &str>>()
                            .map_err(str::to_owned)?;
                        let frequency =
                            ControlSignal::curve(Envelope::new(points).map_err(|error| {
                                format!("Pitch Curve control is invalid: {error:?}")
                            })?);
                        let audio = controlled_harmonic_stack(
                            &frequency,
                            ControlledHarmonicStackSpec {
                                partials: spec.partials,
                                rolloff: spec.rolloff,
                                decay_rate_per_second: spec.decay_rate_per_second,
                                amplitude: spec.amplitude,
                                phase_cycles: spec.phase_cycles,
                                frames: spec.frames,
                                sample_rate: spec.sample_rate,
                            },
                        )
                        .map_err(|error| {
                            format!("Pitch Curve HarmonicStack render failed: {error:?}")
                        })?;
                        let positioned = PositionedAudio::new(FramePosition::new(0), audio)
                            .ok_or("Pitch Curve HarmonicStack extent is invalid")?;
                        (
                            AudioOp::SourceWithReproducibility(
                                std::sync::Arc::new(positioned),
                                Reproducibility::Pure,
                            ),
                            Vec::new(),
                        )
                    }
                } else {
                    (AudioOp::HarmonicStack(spec), Vec::new())
                }
            }
            "formant_synth" => {
                if !node.inputs.is_empty() {
                    return Err(format!(
                        "FormantSynth Node `{project_id}` cannot have inputs"
                    ));
                }
                let allowed = [
                    "frequency_hz",
                    "amplitude",
                    "open_quotient",
                    "skew",
                    "frames",
                    "keyframes",
                    "vibrato_rate_hz",
                    "vibrato_depth",
                ];
                if node
                    .parameters
                    .keys()
                    .any(|key| !allowed.contains(&key.as_str()))
                {
                    return Err(format!(
                        "FormantSynth Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let frequency_hz =
                    voice_f64(node, "frequency_hz", &values, plan)?.ok_or_else(|| {
                        format!("FormantSynth Node `{project_id}` requires frequency_hz")
                    })?;
                let amplitude = voice_f64(node, "amplitude", &values, plan)?.ok_or_else(|| {
                    format!("FormantSynth Node `{project_id}` requires amplitude")
                })?;
                let open_quotient =
                    voice_f64(node, "open_quotient", &values, plan)?.ok_or_else(|| {
                        format!("FormantSynth Node `{project_id}` requires open_quotient")
                    })?;
                let skew = voice_f64(node, "skew", &values, plan)?
                    .ok_or_else(|| format!("FormantSynth Node `{project_id}` requires skew"))?;
                let vibrato_rate_hz = voice_f64(node, "vibrato_rate_hz", &values, plan)?
                    .ok_or_else(|| {
                        format!("FormantSynth Node `{project_id}` requires vibrato_rate_hz")
                    })?;
                let vibrato_depth =
                    voice_f64(node, "vibrato_depth", &values, plan)?.ok_or_else(|| {
                        format!("FormantSynth Node `{project_id}` requires vibrato_depth")
                    })?;
                let mut frames = voice_frames_parameter(node, &values, plan)?
                    .ok_or_else(|| format!("FormantSynth Node `{project_id}` requires frames"))?;
                if envelope.is_some()
                    && frames == gate_frames
                    && voice_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "FormantSynth Node `{project_id}` renders {frames} frames; this Voice requires {voice_frames}"
                    ));
                }
                let keyframes = if let Some(curve) = &plan.formant_curve {
                    curve
                        .iter()
                        .map(|point| FormantKeyframe {
                            at_frame: point.frame_offset,
                            formants: point
                                .formants
                                .iter()
                                .map(|formant| Formant {
                                    frequency_hz: formant.frequency_hz.get(),
                                    bandwidth_hz: formant.bandwidth_hz.get(),
                                    amplitude: formant.amplitude.get(),
                                })
                                .collect(),
                        })
                        .collect()
                } else {
                    match voice_value(node, "keyframes", &values, plan)? {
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
                                _ => {
                                    Err("FormantSynth keyframes must be typed literals".to_owned())
                                }
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                        _ => {
                            return Err(format!(
                                "FormantSynth Node `{project_id}` requires keyframes"
                            ));
                        }
                    }
                };
                let spec = FormantSynthSpec {
                    frequency_hz,
                    amplitude: crate::project_render::checked_sample(
                        amplitude,
                        "formant_synth.amplitude",
                    )?,
                    open_quotient,
                    skew,
                    frames: FrameCount::new(frames),
                    keyframes,
                    vibrato_rate_hz,
                    vibrato_depth,
                    sample_rate: rate,
                };
                functone_dsp::validate_formant_synth_spec(&spec).map_err(|error| {
                    format!("FormantSynth Node `{project_id}` validation failed: {error:?}")
                })?;
                if let Some(curve) = plan.pitch_curve.as_ref() {
                    if vibrato_depth > 0.0 && vibrato_rate_hz > 0.0 {
                        return Err("Pitch Curve cannot be combined with an enabled FormantSynth vibrato LFO".into());
                    }
                    for point in curve {
                        let value = frequency_hz * point.ratio;
                        if !value.is_finite()
                            || value <= 0.0
                            || value >= f64::from(rate.get()) / 2.0
                        {
                            return Err(format!(
                                "FormantSynth Node `{project_id}` Pitch Curve frequency is outside (0, Nyquist)"
                            ));
                        }
                    }
                    if validation_only {
                        (AudioOp::FormantSynth(spec), Vec::new())
                    } else {
                        let control = pitch_curve_control(curve, frequency_hz)?;
                        let audio = formant_synth_with_frequency_control(&spec, &control).map_err(
                            |error| format!("FormantSynth Pitch Curve render failed: {error:?}"),
                        )?;
                        let positioned = PositionedAudio::new(FramePosition::new(0), audio)
                            .ok_or("FormantSynth output extent is invalid")?;
                        (
                            AudioOp::SourceWithReproducibility(
                                std::sync::Arc::new(positioned),
                                Reproducibility::Pure,
                            ),
                            Vec::new(),
                        )
                    }
                } else {
                    (AudioOp::FormantSynth(spec), Vec::new())
                }
            }
            "source_preset" => {
                if !node.inputs.is_empty() {
                    return Err(format!(
                        "Source Preset Node `{project_id}` cannot have inputs"
                    ));
                }
                if node
                    .parameters
                    .keys()
                    .any(|key| !matches!(key.as_str(), "preset_id" | "frequency_hz" | "frames"))
                {
                    return Err(format!(
                        "Source Preset Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let id = match voice_value(node, "preset_id", &values, plan)? {
                    Some(TypedLiteral::String(id) | TypedLiteral::Enum(id)) => id,
                    _ => {
                        return Err(format!(
                            "Source Preset Node `{project_id}` requires a string preset_id"
                        ));
                    }
                };
                let preset = ALL_SOURCE_PRESETS
                    .iter()
                    .copied()
                    .find(|preset| preset.name() == id)
                    .ok_or_else(|| format!("unknown Source Preset `{id}`"))?;
                let frequency_hz =
                    voice_f64(node, "frequency_hz", &values, plan)?.ok_or_else(|| {
                        format!("Source Preset Node `{project_id}` requires frequency_hz")
                    })?;
                let mut frames = voice_frames_parameter(node, &values, plan)?
                    .ok_or_else(|| format!("Source Preset Node `{project_id}` requires frames"))?;
                if envelope.is_some()
                    && frames == gate_frames
                    && voice_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "Source Preset Node `{project_id}` renders {frames} frames; this Voice requires {voice_frames}"
                    ));
                }
                if frames > limits.output_frames {
                    return Err(format!(
                        "Resource limit exceeded: output_frames requires {frames} (limit {})",
                        limits.output_frames
                    ));
                }
                if let Some(curve) = plan.pitch_curve.as_ref() {
                    if !preset.supports_pitch_curve() {
                        return Err(format!(
                            "Pitch Curve is not supported by Source Preset `{id}`; inspect `functone presets list --kind source --json` for supported definitions"
                        ));
                    }
                    if validation_only {
                        (
                            preset.to_audio_op(frequency_hz, FrameCount::new(frames), rate),
                            Vec::new(),
                        )
                    } else {
                        let frequency = pitch_curve_control(curve, frequency_hz)?;
                        let spec = formant_spec_for_source_preset(
                            preset,
                            frequency_hz,
                            FrameCount::new(frames),
                            rate,
                        )?;
                        let buffer = formant_synth_with_frequency_control(&spec, &frequency)
                            .map_err(|error| {
                                format!("Source Preset `{id}` Pitch Curve render failed: {error}")
                            })?;
                        let source = std::sync::Arc::new(
                            PositionedAudio::new(FramePosition::new(0), buffer)
                                .ok_or("Formant Pitch Curve extent is invalid")?,
                        );
                        (
                            AudioOp::SourceWithReproducibility(source, Reproducibility::Pure),
                            Vec::new(),
                        )
                    }
                } else {
                    (
                        preset.to_audio_op(frequency_hz, FrameCount::new(frames), rate),
                        Vec::new(),
                    )
                }
            }
            "effect_preset" => {
                if node
                    .parameters
                    .keys()
                    .any(|key| key.as_str() != "preset_id")
                {
                    return Err(format!(
                        "Effect Preset Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let id = match voice_value(node, "preset_id", &values, plan)? {
                    Some(TypedLiteral::String(id) | TypedLiteral::Enum(id)) => id,
                    _ => {
                        return Err(format!(
                            "Effect Preset Node `{project_id}` requires a string preset_id"
                        ));
                    }
                };
                let preset = ALL_EFFECT_PRESETS
                    .iter()
                    .copied()
                    .find(|preset| preset.name() == id)
                    .ok_or_else(|| format!("unknown Effect Preset `{id}`"))?;
                let operation = preset.to_audio_op(rate);
                let inputs = if matches!(operation, AudioOp::Vocoder(_)) {
                    let values = voice_multiple_input(node)?;
                    if values.len() != 2 {
                        return Err(
                            "Vocoder Effect Preset requires exactly two ordered audio inputs"
                                .into(),
                        );
                    }
                    values
                } else {
                    voice_single_input(node, "Effect Preset")?
                };
                (operation, inputs)
            }
            "stereo_fdn_reverb" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "decay_seconds"
                            | "damping"
                            | "size"
                            | "mix"
                            | "width"
                            | "predelay_seconds"
                            | "early_reflections_mix"
                    )
                }) {
                    return Err(format!(
                        "Stereo FDN Reverb Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let spec = functone_dsp::StereoFdnReverbSpec {
                    decay_seconds: voice_f64(node, "decay_seconds", &values, plan)?
                        .ok_or("Stereo FDN Reverb requires decay_seconds")?,
                    damping: voice_f64(node, "damping", &values, plan)?
                        .ok_or("Stereo FDN Reverb requires damping")?,
                    size: voice_f64(node, "size", &values, plan)?
                        .ok_or("Stereo FDN Reverb requires size")?,
                    mix: voice_f64(node, "mix", &values, plan)?
                        .ok_or("Stereo FDN Reverb requires mix")?,
                    width: voice_f64(node, "width", &values, plan)?
                        .ok_or("Stereo FDN Reverb requires width")?,
                    predelay_seconds: voice_f64(node, "predelay_seconds", &values, plan)?
                        .ok_or("Stereo FDN Reverb requires predelay_seconds")?,
                    sample_rate: rate,
                };
                let early_mix =
                    voice_f64(node, "early_reflections_mix", &values, plan)?.unwrap_or(0.0);
                functone_dsp::stereo_fdn_reverb_early_reflections_plan(
                    functone_dsp::StereoFdnReverbEarlyReflectionsSpec {
                        reverb: spec,
                        early_reflections_mix: early_mix,
                    },
                    0,
                )
                .map_err(|error| {
                    format!("Stereo FDN Reverb Node `{project_id}` is invalid: {error}")
                })?;
                (
                    if early_mix == 0.0 {
                        AudioOp::StereoFdnReverb(spec)
                    } else {
                        AudioOp::StereoFdnReverbEarlyReflections(
                            functone_dsp::StereoFdnReverbEarlyReflectionsSpec {
                                reverb: spec,
                                early_reflections_mix: early_mix,
                            },
                        )
                    },
                    voice_single_input(node, "Stereo FDN Reverb")?,
                )
            }
            "gm_instrument" => {
                if !node.inputs.is_empty() {
                    return Err(format!(
                        "GM Instrument Node `{project_id}` cannot have inputs"
                    ));
                }
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "program_number" | "model_version" | "frequency_hz" | "velocity" | "frames"
                    )
                }) {
                    return Err(format!(
                        "GM Instrument Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let program =
                    voice_u32(node, "program_number", &values, plan)?.ok_or_else(|| {
                        format!("GM Instrument Node `{project_id}` requires program_number")
                    })?;
                let model_version = voice_gm_model_version(node)?;
                let preset = gm_preset_for_program(program)?;
                if !preset.supports_model_version(model_version) {
                    return Err(format!(
                        "GM Program {program} (`{}`) does not support model_version {model_version}",
                        preset.name()
                    ));
                }
                let frequency =
                    voice_f64(node, "frequency_hz", &values, plan)?.ok_or_else(|| {
                        format!("GM Instrument Node `{project_id}` requires frequency_hz")
                    })?;
                let velocity =
                    voice_f64(node, "velocity", &values, plan)?.unwrap_or(plan.amplitude);
                if !(0.0..=1.0).contains(&velocity) || !velocity.is_finite() {
                    return Err(format!(
                        "GM Instrument Node `{project_id}` velocity must be in [0, 1]; Note amplitude is used as velocity when omitted"
                    ));
                }
                let mut frames =
                    voice_frames_parameter(node, &values, plan)?.unwrap_or(voice_frames);
                if envelope.is_some()
                    && frames == gate_frames
                    && voice_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "GM Instrument Node `{project_id}` frame count does not match Voice extent"
                    ));
                }
                let pitch_control = if let Some(curve) = plan.pitch_curve.as_ref() {
                    let preset = gm_preset_for_program(program)?;
                    if !preset.supports_pitch_curve() {
                        return Err(format!(
                            "Pitch Curve is not supported by GM Instrument Program {program} (`{}`); supported program: 39 (Synth Bass 1)",
                            preset.name()
                        ));
                    }
                    Some(pitch_curve_control(curve, frequency)?)
                } else {
                    None
                };
                (
                    if validation_only {
                        AudioOp::Sine(SineSpec {
                            frequency_hz: frequency,
                            amplitude: Sample::from_raw(0),
                            frames: FrameCount::new(frames),
                            sample_rate: rate,
                            phase_cycles: 0.0,
                        })
                    } else {
                        let key = GmSourceKey::Melodic {
                            program_number: program,
                            model_version,
                            frequency_bits: frequency.to_bits(),
                            frequency_control_hash: pitch_control
                                .as_ref()
                                .map(ControlSignal::canonical_hash),
                            velocity_bits: velocity.to_bits(),
                            frames,
                            sample_rate: rate.get(),
                        };
                        let cache = gm_source_cache
                            .as_deref_mut()
                            .ok_or("GM Source reuse context is unavailable")?;
                        let source = cache.get_or_generate(key, || {
                            let _phase =
                                crate::profile::scope_units("gm_voice_audio_generation", frames);
                            if let Some(control) = pitch_control.as_ref() {
                                let preset = gm_preset_for_program(program)?;
                                let buffer = preset
                                    .render_with_frequency_control(
                                        control,
                                        velocity,
                                        FrameCount::new(frames),
                                        rate,
                                    )
                                    .map_err(|error| {
                                        format!(
                                            "GM instrument {} pitch-curve render failed: {error}",
                                            preset.name()
                                        )
                                    })?;
                                let positioned = PositionedAudio::new(
                                    FramePosition::new(0),
                                    buffer,
                                )
                                .ok_or("GM instrument pitch-curve output exceeds supported frame range")?;
                                Ok(std::sync::Arc::new(positioned))
                            } else {
                                match crate::project_render::lower_gm_source_version(
                                    program,
                                    model_version,
                                    frequency,
                                    velocity,
                                    frames,
                                    rate,
                                )? {
                                    AudioOp::Source(source) => Ok(source),
                                    _ => Err(
                                        "GM instrument lowering did not produce a Source".into(),
                                    ),
                                }
                            }
                        })?;
                        if pitch_control.is_some() {
                            AudioOp::SourceWithReproducibility(source, Reproducibility::Pure)
                        } else {
                            AudioOp::Source(source)
                        }
                    },
                    Vec::new(),
                )
            }
            "gm_percussion" => {
                if !node.inputs.is_empty() {
                    return Err(format!(
                        "GM Percussion Node `{project_id}` cannot have inputs"
                    ));
                }
                if node
                    .parameters
                    .keys()
                    .any(|key| !matches!(key.as_str(), "note_number" | "velocity" | "frames"))
                {
                    return Err(format!(
                        "GM Percussion Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let note = voice_u32(node, "note_number", &values, plan)?.ok_or_else(|| {
                    format!("GM Percussion Node `{project_id}` requires note_number")
                })?;
                if !(35..=81).contains(&note) {
                    return Err(format!(
                        "GM Percussion Node `{project_id}` note_number must be between 35 and 81"
                    ));
                }
                let velocity =
                    voice_f64(node, "velocity", &values, plan)?.unwrap_or(plan.amplitude);
                if !(0.0..=1.0).contains(&velocity) || !velocity.is_finite() {
                    return Err(format!(
                        "GM Percussion Node `{project_id}` velocity must be in [0, 1]; Note amplitude is used as velocity when omitted"
                    ));
                }
                let mut frames =
                    voice_frames_parameter(node, &values, plan)?.unwrap_or(voice_frames);
                if envelope.is_some()
                    && frames == gate_frames
                    && voice_frames_follow_gate(node, arguments)
                {
                    frames = voice_frames;
                }
                if frames != voice_frames {
                    return Err(format!(
                        "GM Percussion Node `{project_id}` frame count does not match Voice extent"
                    ));
                }
                (
                    if validation_only {
                        AudioOp::Sine(SineSpec {
                            frequency_hz: 440.0,
                            amplitude: Sample::from_raw(0),
                            frames: FrameCount::new(frames),
                            sample_rate: rate,
                            phase_cycles: 0.0,
                        })
                    } else {
                        let key = GmSourceKey::Percussion {
                            note_number: note,
                            velocity_bits: velocity.to_bits(),
                            frames,
                            sample_rate: rate.get(),
                        };
                        let cache = gm_source_cache
                            .as_deref_mut()
                            .ok_or("GM Source reuse context is unavailable")?;
                        let source = cache.get_or_generate(key, || {
                            let _phase = crate::profile::scope_units(
                                "gm_drum_voice_audio_generation",
                                frames,
                            );
                            match crate::project_render::lower_gm_percussion_source(
                                note, velocity, frames, rate,
                            )? {
                                AudioOp::Source(source) => Ok(source),
                                _ => Err("GM percussion lowering did not produce a Source".into()),
                            }
                        })?;
                        AudioOp::Source(source)
                    },
                    Vec::new(),
                )
            }
            "modulated_delay" => {
                let allowed = [
                    "base_delay_seconds",
                    "depth_seconds",
                    "rate_hz",
                    "phase_cycles",
                    "feedback",
                    "mix",
                ];
                if node
                    .parameters
                    .keys()
                    .any(|key| !allowed.contains(&key.as_str()))
                {
                    return Err(format!(
                        "Modulated Delay Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let spec = functone_dsp::ModulatedDelaySpec {
                    base_delay_seconds: voice_f64(node, "base_delay_seconds", &values, plan)?
                        .ok_or("Modulated Delay requires base_delay_seconds")?,
                    depth_seconds: voice_f64(node, "depth_seconds", &values, plan)?
                        .ok_or("Modulated Delay requires depth_seconds")?,
                    rate_hz: voice_f64(node, "rate_hz", &values, plan)?
                        .ok_or("Modulated Delay requires rate_hz")?,
                    phase_cycles: voice_f64(node, "phase_cycles", &values, plan)?
                        .ok_or("Modulated Delay requires phase_cycles")?,
                    feedback: voice_f64(node, "feedback", &values, plan)?
                        .ok_or("Modulated Delay requires feedback")?,
                    mix: voice_f64(node, "mix", &values, plan)?
                        .ok_or("Modulated Delay requires mix")?,
                    sample_rate: rate,
                };
                functone_dsp::modulated_delay_buffer_plan(spec).map_err(|error| {
                    format!(
                        "Modulated Delay Node `{project_id}` parameters or ring-buffer plan are invalid: {error}"
                    )
                })?;
                (
                    AudioOp::ModulatedDelay(spec),
                    voice_single_input(node, "Modulated Delay")?,
                )
            }
            "stereo_chorus" => {
                let spec = functone_dsp::StereoChorusSpec {
                    base_delay_seconds: voice_f64(node, "base_delay_seconds", &values, plan)?
                        .ok_or("Stereo Chorus requires `base_delay_seconds`")?,
                    depth_seconds: voice_f64(node, "depth_seconds", &values, plan)?
                        .ok_or("Stereo Chorus requires `depth_seconds`")?,
                    rate_hz: voice_f64(node, "rate_hz", &values, plan)?
                        .ok_or("Stereo Chorus requires `rate_hz`")?,
                    phase_cycles: voice_f64(node, "phase_cycles", &values, plan)?
                        .ok_or("Stereo Chorus requires `phase_cycles`")?,
                    phase_offset_cycles: voice_f64(node, "phase_offset_cycles", &values, plan)?
                        .ok_or("Stereo Chorus requires `phase_offset_cycles`")?,
                    mix: voice_f64(node, "mix", &values, plan)?
                        .ok_or("Stereo Chorus requires `mix`")?,
                    sample_rate: rate,
                };
                functone_dsp::stereo_chorus_buffer_plan(spec).map_err(|error| {
                    format!(
                        "Stereo Chorus Voice Node `{project_id}` parameters or ring-buffer plan are invalid: {error}"
                    )
                })?;
                (
                    AudioOp::StereoChorus(spec),
                    voice_single_input(node, "Stereo Chorus")?,
                )
            }
            "tremolo" => {
                let spec = functone_dsp::TremoloSpec {
                    rate_hz: voice_f64(node, "rate_hz", &values, plan)?
                        .ok_or("Tremolo requires `rate_hz`")?,
                    depth: voice_f64(node, "depth", &values, plan)?
                        .ok_or("Tremolo requires `depth`")?,
                    phase_cycles: voice_f64(node, "phase_cycles", &values, plan)?
                        .ok_or("Tremolo requires `phase_cycles`")?,
                    sample_rate: rate,
                };
                functone_dsp::validate_modulation_parameters(
                    spec.rate_hz,
                    spec.depth,
                    spec.phase_cycles,
                    spec.sample_rate,
                )
                .map_err(|error| {
                    format!("Tremolo Voice Node `{project_id}` has invalid parameters: {error}")
                })?;
                (AudioOp::Tremolo(spec), voice_single_input(node, "Tremolo")?)
            }
            "auto_pan" => {
                let spec = functone_dsp::AutoPanSpec {
                    rate_hz: voice_f64(node, "rate_hz", &values, plan)?
                        .ok_or("Auto Pan requires `rate_hz`")?,
                    depth: voice_f64(node, "depth", &values, plan)?
                        .ok_or("Auto Pan requires `depth`")?,
                    phase_cycles: voice_f64(node, "phase_cycles", &values, plan)?
                        .ok_or("Auto Pan requires `phase_cycles`")?,
                    sample_rate: rate,
                };
                functone_dsp::validate_modulation_parameters(
                    spec.rate_hz,
                    spec.depth,
                    spec.phase_cycles,
                    spec.sample_rate,
                )
                .map_err(|error| {
                    format!("Auto Pan Voice Node `{project_id}` has invalid parameters: {error}")
                })?;
                (
                    AudioOp::AutoPan(spec),
                    voice_single_input(node, "Auto Pan")?,
                )
            }
            "wah" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "min_frequency_hz" | "max_frequency_hz" | "q" | "mix"
                    )
                }) {
                    return Err(format!(
                        "Wah Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                if node.inputs.len() != 2 || !node.inputs.contains_key("position") {
                    return Err("Manual Wah Voice Node requires `audio` and constant `position` Control inputs".into());
                }
                let value = match &node.inputs["position"] {
                    PrimitiveInputBinding::Single(SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(value))))) => value.get(),
                    _ => return Err("Manual Wah position must be a constant f64 Control in this Voice Graph subset".into()),
                };
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err("Manual Wah position must be in [0,1]".into());
                }
                let spec = functone_dsp::WahSpec {
                    min_frequency_hz: voice_f64(node, "min_frequency_hz", &values, plan)?
                        .ok_or("Wah requires min_frequency_hz")?,
                    max_frequency_hz: voice_f64(node, "max_frequency_hz", &values, plan)?
                        .ok_or("Wah requires max_frequency_hz")?,
                    q: voice_f64(node, "q", &values, plan)?.ok_or("Wah requires q")?,
                    mix: voice_f64(node, "mix", &values, plan)?.ok_or("Wah requires mix")?,
                    sample_rate: rate,
                };
                functone_dsp::validate_wah_spec(spec).map_err(|error| {
                    format!("Wah Voice Node `{project_id}` has invalid parameters: {error}")
                })?;
                control_position = Some(value);
                (AudioOp::Wah(spec), voice_single_audio_input(node, "Wah")?)
            }
            "auto_wah" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "min_frequency_hz"
                            | "max_frequency_hz"
                            | "q"
                            | "mix"
                            | "attack_seconds"
                            | "release_seconds"
                            | "envelope_low_dbfs"
                            | "envelope_high_dbfs"
                            | "sweep_direction"
                    )
                }) {
                    return Err(format!(
                        "Auto Wah Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let sweep_direction = match voice_value(node, "sweep_direction", &values, plan)? {
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "up" =>
                    {
                        functone_dsp::WahSweepDirection::Up
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "down" =>
                    {
                        functone_dsp::WahSweepDirection::Down
                    }
                    _ => return Err("Auto Wah sweep_direction must be `up` or `down`".into()),
                };
                let spec = functone_dsp::AutoWahSpec {
                    min_frequency_hz: voice_f64(node, "min_frequency_hz", &values, plan)?
                        .ok_or("Auto Wah requires min_frequency_hz")?,
                    max_frequency_hz: voice_f64(node, "max_frequency_hz", &values, plan)?
                        .ok_or("Auto Wah requires max_frequency_hz")?,
                    q: voice_f64(node, "q", &values, plan)?.ok_or("Auto Wah requires q")?,
                    mix: voice_f64(node, "mix", &values, plan)?.ok_or("Auto Wah requires mix")?,
                    attack_seconds: voice_f64(node, "attack_seconds", &values, plan)?
                        .ok_or("Auto Wah requires attack_seconds")?,
                    release_seconds: voice_f64(node, "release_seconds", &values, plan)?
                        .ok_or("Auto Wah requires release_seconds")?,
                    envelope_low_dbfs: voice_f64(node, "envelope_low_dbfs", &values, plan)?
                        .ok_or("Auto Wah requires envelope_low_dbfs")?,
                    envelope_high_dbfs: voice_f64(node, "envelope_high_dbfs", &values, plan)?
                        .ok_or("Auto Wah requires envelope_high_dbfs")?,
                    sweep_direction,
                    sample_rate: rate,
                };
                functone_dsp::validate_auto_wah_spec(spec).map_err(|error| {
                    format!("Auto Wah Voice Node `{project_id}` has invalid parameters: {error}")
                })?;
                (
                    AudioOp::AutoWah(spec),
                    voice_single_input(node, "Auto Wah")?,
                )
            }
            "lfo_wah" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "min_frequency_hz"
                            | "max_frequency_hz"
                            | "q"
                            | "mix"
                            | "rate_hz"
                            | "phase_cycles"
                    )
                }) {
                    return Err(format!(
                        "LFO Wah Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let spec = functone_dsp::LfoWahSpec {
                    min_frequency_hz: voice_f64(node, "min_frequency_hz", &values, plan)?
                        .ok_or("LFO Wah requires min_frequency_hz")?,
                    max_frequency_hz: voice_f64(node, "max_frequency_hz", &values, plan)?
                        .ok_or("LFO Wah requires max_frequency_hz")?,
                    q: voice_f64(node, "q", &values, plan)?.ok_or("LFO Wah requires q")?,
                    mix: voice_f64(node, "mix", &values, plan)?.ok_or("LFO Wah requires mix")?,
                    rate_hz: voice_f64(node, "rate_hz", &values, plan)?
                        .ok_or("LFO Wah requires rate_hz")?,
                    phase_cycles: voice_f64(node, "phase_cycles", &values, plan)?
                        .ok_or("LFO Wah requires phase_cycles")?,
                    sample_rate: rate,
                };
                functone_dsp::validate_lfo_wah_spec(spec).map_err(|error| {
                    format!("LFO Wah Voice Node `{project_id}` has invalid parameters: {error}")
                })?;
                (AudioOp::LfoWah(spec), voice_single_input(node, "LFO Wah")?)
            }
            "waveshaper" => {
                if node
                    .parameters
                    .keys()
                    .any(|key| !matches!(key.as_str(), "kind" | "drive" | "mix"))
                {
                    return Err(format!(
                        "Waveshaper Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let kind = match voice_value(node, "kind", &values, plan)? {
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "tanh" =>
                    {
                        WaveshaperKind::Tanh
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "cubic" =>
                    {
                        WaveshaperKind::Cubic
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "hard_clip" =>
                    {
                        WaveshaperKind::HardClip
                    }
                    _ => return Err("Waveshaper kind must be tanh, cubic, or hard_clip".into()),
                };
                let spec = WaveshaperSpec {
                    kind,
                    drive: voice_f64(node, "drive", &values, plan)?
                        .ok_or("Waveshaper requires drive")?,
                    mix: voice_f64(node, "mix", &values, plan)?.ok_or("Waveshaper requires mix")?,
                };
                functone_dsp::validate_waveshaper_spec(spec)
                    .map_err(|error| format!("Waveshaper parameters are invalid: {error}"))?;
                (
                    AudioOp::Waveshaper(spec),
                    voice_single_input(node, "Waveshaper")?,
                )
            }
            "distortion" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "kind" | "drive" | "tone" | "mix" | "oversample_factor"
                    )
                }) {
                    return Err(format!(
                        "Distortion Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let kind = match voice_value(node, "kind", &values, plan)? {
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "tanh" =>
                    {
                        WaveshaperKind::Tanh
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "cubic" =>
                    {
                        WaveshaperKind::Cubic
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "hard_clip" =>
                    {
                        WaveshaperKind::HardClip
                    }
                    _ => return Err("Distortion kind must be tanh, cubic, or hard_clip".into()),
                };
                let factor = voice_u32(node, "oversample_factor", &values, plan)?
                    .ok_or("Distortion requires oversample_factor")?;
                let spec = DistortionSpec {
                    kind,
                    drive: voice_f64(node, "drive", &values, plan)?
                        .ok_or("Distortion requires drive")?,
                    tone: voice_f64(node, "tone", &values, plan)?
                        .ok_or("Distortion requires tone")?,
                    mix: voice_f64(node, "mix", &values, plan)?.ok_or("Distortion requires mix")?,
                    oversample_factor: usize::try_from(factor)
                        .map_err(|_| "Distortion oversample_factor exceeds usize")?,
                    sample_rate: rate,
                };
                functone_dsp::distortion_buffer_plan(spec, 0, 1)
                    .map_err(|error| format!("Distortion parameters are invalid: {error}"))?;
                (
                    AudioOp::Distortion(spec),
                    voice_single_input(node, "Distortion")?,
                )
            }
            "guitar_amp" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "kind"
                            | "drive"
                            | "bass_db"
                            | "mid_db"
                            | "treble_db"
                            | "master_db"
                            | "oversample_factor"
                    )
                }) {
                    return Err(format!(
                        "Guitar Amp Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let kind = match voice_value(node, "kind", &values, plan)? {
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "clean" =>
                    {
                        GuitarAmpKind::Clean
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "tanh" =>
                    {
                        GuitarAmpKind::Tanh
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "cubic" =>
                    {
                        GuitarAmpKind::Cubic
                    }
                    Some(TypedLiteral::String(value) | TypedLiteral::Enum(value))
                        if value == "hard_clip" =>
                    {
                        GuitarAmpKind::HardClip
                    }
                    _ => {
                        return Err(
                            "Guitar Amp kind must be clean, tanh, cubic, or hard_clip".into()
                        );
                    }
                };
                let factor = voice_u32(node, "oversample_factor", &values, plan)?
                    .ok_or("Guitar Amp requires oversample_factor")?;
                let spec = GuitarAmpSpec {
                    kind,
                    drive: voice_f64(node, "drive", &values, plan)?
                        .ok_or("Guitar Amp requires drive")?,
                    bass_db: voice_f64(node, "bass_db", &values, plan)?
                        .ok_or("Guitar Amp requires bass_db")?,
                    mid_db: voice_f64(node, "mid_db", &values, plan)?
                        .ok_or("Guitar Amp requires mid_db")?,
                    treble_db: voice_f64(node, "treble_db", &values, plan)?
                        .ok_or("Guitar Amp requires treble_db")?,
                    master_db: voice_f64(node, "master_db", &values, plan)?
                        .ok_or("Guitar Amp requires master_db")?,
                    oversample_factor: usize::try_from(factor)
                        .map_err(|_| "Guitar Amp oversample_factor exceeds usize")?,
                    sample_rate: rate,
                };
                functone_dsp::guitar_amp_buffer_plan(spec, 0, 0)
                    .map_err(|error| format!("Guitar Amp parameters are invalid: {error}"))?;
                (
                    AudioOp::GuitarAmp(spec),
                    voice_single_input(node, "Guitar Amp")?,
                )
            }
            "guitar_cabinet" => {
                if node.parameters.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "low_cut_hz"
                            | "resonance_hz"
                            | "resonance_gain_db"
                            | "mid_hz"
                            | "mid_gain_db"
                            | "high_cut_hz"
                    )
                }) {
                    return Err(format!(
                        "Guitar Cabinet Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                let spec = GuitarCabinetSpec {
                    low_cut_hz: voice_f64(node, "low_cut_hz", &values, plan)?
                        .ok_or("Guitar Cabinet requires low_cut_hz")?,
                    resonance_hz: voice_f64(node, "resonance_hz", &values, plan)?
                        .ok_or("Guitar Cabinet requires resonance_hz")?,
                    resonance_gain_db: voice_f64(node, "resonance_gain_db", &values, plan)?
                        .ok_or("Guitar Cabinet requires resonance_gain_db")?,
                    mid_hz: voice_f64(node, "mid_hz", &values, plan)?
                        .ok_or("Guitar Cabinet requires mid_hz")?,
                    mid_gain_db: voice_f64(node, "mid_gain_db", &values, plan)?
                        .ok_or("Guitar Cabinet requires mid_gain_db")?,
                    high_cut_hz: voice_f64(node, "high_cut_hz", &values, plan)?
                        .ok_or("Guitar Cabinet requires high_cut_hz")?,
                    sample_rate: rate,
                };
                functone_dsp::guitar_cabinet_buffer_plan(spec, 0, 0)
                    .map_err(|error| format!("Guitar Cabinet parameters are invalid: {error}"))?;
                (
                    AudioOp::GuitarCabinet(spec),
                    voice_single_input(node, "Guitar Cabinet")?,
                )
            }
            "gain" => {
                if node
                    .parameters
                    .keys()
                    .any(|key| !matches!(key.as_str(), "gain" | "gain_db"))
                {
                    return Err(format!(
                        "Gain Node `{project_id}` has an unsupported Parameter"
                    ));
                }
                if node.parameters.contains_key("gain") && node.parameters.contains_key("gain_db") {
                    return Err(format!(
                        "Gain Node `{project_id}` accepts either gain or gain_db, not both"
                    ));
                }
                let gain = if node.parameters.contains_key("gain_db") {
                    let db = voice_f64(node, "gain_db", &values, plan)?
                        .ok_or_else(|| format!("Gain Node `{project_id}` is missing gain_db"))?;
                    crate::project_render::gain_db_sample(db, &format!("{project_id}.gain_db"))?
                } else {
                    let gain = voice_f64(node, "gain", &values, plan)?.unwrap_or(1.0);
                    checked_sample(gain, &format!("{project_id}.gain"))?
                };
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
            control_position,
        });
    }

    let mut runtime = AudioGraph::default();
    let ids = lowered
        .iter()
        .map(|node| (node.project_id.clone(), node.runtime_id))
        .collect::<std::collections::BTreeMap<_, _>>();
    for node in &lowered {
        if let Some(position) = node.control_position {
            let control_id = 256_u32
                .checked_add(node.runtime_id)
                .ok_or("Wah Control Node id overflow")?;
            let control = ControlSignal::constant(position)
                .map_err(|error| format!("invalid Wah position: {error:?}"))?;
            runtime
                .add_node(control_id, AudioOp::ControlSource(control), 0, 1)
                .map_err(|error| format!("could not create Wah Control: {error:?}"))?;
        }
        runtime
            .add_node(
                node.runtime_id,
                node.operation.clone(),
                node.inputs.len() + usize::from(node.control_position.is_some()),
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
        if node.control_position.is_some() {
            let control_id = 256_u32
                .checked_add(node.runtime_id)
                .ok_or("Wah Control Node id overflow")?;
            runtime
                .connect(
                    control_id,
                    0,
                    node.runtime_id,
                    u32::try_from(node.inputs.len())
                        .map_err(|_| "Voice Node input count overflow")?,
                )
                .map_err(|error| format!("could not connect Wah Control: {error:?}"))?;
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
    let channels = resolve_voice_output_channels(&lowered, &source.node)?;
    for node in &lowered {
        if let AudioOp::Distortion(spec) = &node.operation {
            let input = node.inputs.first().ok_or_else(|| {
                format!("Distortion Voice Node `{}` has no input", node.project_id)
            })?;
            let input_channels = resolve_voice_output_channels(&lowered, &input.node)?;
            let frames = usize::try_from(voice_frames)
                .map_err(|_| "Distortion Voice frame count exceeds platform usize")?;
            functone_dsp::distortion_buffer_plan(*spec, frames, input_channels).map_err(
                |error| {
                    format!(
                        "Distortion Voice Node `{}` auxiliary buffer plan failed (limit {} bytes): {error}",
                        node.project_id,
                        functone_dsp::MAX_DISTORTION_AUXILIARY_BYTES
                    )
                },
            )?;
        }
        if let AudioOp::GuitarAmp(spec) = &node.operation {
            let input = node.inputs.first().ok_or_else(|| {
                format!("Guitar Amp Voice Node `{}` has no input", node.project_id)
            })?;
            let input_channels = resolve_voice_output_channels(&lowered, &input.node)?;
            let frames = usize::try_from(voice_frames)
                .map_err(|_| "Guitar Amp Voice frame count exceeds platform usize")?;
            functone_dsp::guitar_amp_buffer_plan(*spec, frames, input_channels).map_err(
                |error| {
                    format!(
                        "Guitar Amp Voice Node `{}` buffer plan failed: {error}",
                        node.project_id
                    )
                },
            )?;
        }
        if let AudioOp::GuitarCabinet(spec) = &node.operation {
            let input = node.inputs.first().ok_or_else(|| {
                format!(
                    "Guitar Cabinet Voice Node `{}` has no input",
                    node.project_id
                )
            })?;
            let input_channels = resolve_voice_output_channels(&lowered, &input.node)?;
            let frames = usize::try_from(voice_frames)
                .map_err(|_| "Guitar Cabinet Voice frame count exceeds platform usize")?;
            functone_dsp::guitar_cabinet_buffer_plan(*spec, frames, input_channels).map_err(
                |error| {
                    format!(
                        "Guitar Cabinet Voice Node `{}` buffer plan failed: {error}",
                        node.project_id
                    )
                },
            )?;
        }
        if let AudioOp::StereoFdnReverb(spec) = &node.operation {
            crate::project_render::check_stereo_fdn_internal_buffers(*spec, voice_frames, limits)
                .map_err(|error| format!("Voice Node `{}`: {error}", node.project_id))?;
        }
        if let AudioOp::StereoFdnReverbEarlyReflections(spec) = &node.operation {
            crate::project_render::check_stereo_fdn_internal_buffers_with_early_reflections(
                spec.reverb,
                spec.early_reflections_mix,
                voice_frames,
                limits,
            )
            .map_err(|error| format!("Voice Node `{}`: {error}", node.project_id))?;
        }
    }
    match (renderer_channels, channels, plan.pan.is_some()) {
        (1, 1, _) => {}
        (1, _, _) => return Err("mono Sequence Renderer requires a mono Voice output".into()),
        (2, 1, _) => {}
        (2, 2, false) => {}
        (2, 2, true) => return Err("Note Pan cannot be applied to a stereo Voice output".into()),
        _ => return Err("Sequence Renderer Voice channel count is unsupported".into()),
    }
    if validation_only {
        return Ok(None);
    }
    let _phase = crate::profile::scope_units(
        "voice_graph_runtime_evaluation",
        voice_frames.saturating_mul(renderer_channels as u64),
    );
    let audio = runtime
        .render((source_id, 0))
        .map_err(|error| format!("Voice Graph render failed: {error:?}"))?;
    if audio.buffer().frame_count() as u64 != voice_frames {
        return Err(format!(
            "Voice Graph output has {} frames; expected {voice_frames}",
            audio.buffer().frame_count()
        ));
    }
    Ok(Some(audio))
}

fn resolve_voice_output_channels(
    nodes: &[LoweredVoiceNode],
    output: &NodeId,
) -> Result<usize, String> {
    let mut channels = std::collections::BTreeMap::<NodeId, usize>::new();
    while channels.len() < nodes.len() {
        let previous = channels.len();
        for node in nodes {
            if channels.contains_key(&node.project_id) {
                continue;
            }
            let Some(input_channels) = node
                .inputs
                .iter()
                .map(|input| channels.get(&input.node).copied())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let count = if matches!(
                &node.operation,
                AudioOp::StereoFdnReverb(_)
                    | AudioOp::StereoFdnReverbEarlyReflections(_)
                    | AudioOp::StereoChorus(_)
                    | AudioOp::AutoPan(_)
            ) {
                if input_channels.len() != 1 || !(1..=2).contains(&input_channels[0]) {
                    return Err(format!(
                        "Stereo effect Voice Node `{}` requires one Mono or Stereo input",
                        node.project_id
                    ));
                }
                2
            } else if let AudioOp::Mix { matrix } = &node.operation {
                let input_count = input_channels.iter().sum::<usize>();
                if matrix.iter().any(|row| row.len() != input_count) || matrix.is_empty() {
                    return Err(format!(
                        "Voice Mix `{}` has invalid channel dimensions",
                        node.project_id
                    ));
                }
                matrix.len()
            } else if input_channels.is_empty() {
                1
            } else {
                if matches!(&node.operation, AudioOp::Distortion(_))
                    && (input_channels.len() != 1 || !(1..=2).contains(&input_channels[0]))
                {
                    return Err(format!(
                        "Distortion Voice Node `{}` requires one Mono or Stereo input",
                        node.project_id
                    ));
                }
                if matches!(&node.operation, AudioOp::Vocoder(_))
                    && input_channels
                        .iter()
                        .any(|count| *count != input_channels[0])
                {
                    return Err("Vocoder Voice inputs must have matching channel counts".into());
                }
                input_channels[0]
            };
            channels.insert(node.project_id.clone(), count);
        }
        if channels.len() == previous {
            return Err("Voice Graph contains an unresolved or cyclic Audio connection".into());
        }
    }
    channels
        .get(output)
        .copied()
        .ok_or_else(|| format!("Voice Output references missing Node `{output}`"))
}

fn resolve_note_binding(
    binding: &StaticBinding,
    plan: &ProjectScheduledNote,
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

fn note_field_value(field: NoteField, plan: &ProjectScheduledNote) -> Result<TypedLiteral, String> {
    match field {
        NoteField::FrequencyHz => match plan.pitch {
            PlannedPitch::FrequencyHz(frequency) => finite_f64(frequency, "Note frequency"),
            PlannedPitch::GmPercussion(_) => {
                Err("Note Field `frequency_hz` is unavailable for a GM percussion Note".into())
            }
        },
        NoteField::Amplitude => finite_f64(plan.amplitude, "Note amplitude"),
        NoteField::DurationFrames => {
            Ok(TypedLiteral::FrameCount(plan.note_duration_frames().get()))
        }
        NoteField::GateFrames => Ok(TypedLiteral::FrameCount(plan.gate_duration_frames().get())),
        NoteField::StartFrame => Ok(TypedLiteral::FramePosition(plan.start_frame.get())),
        NoteField::GmPercussionNoteNumber => match plan.pitch {
            PlannedPitch::GmPercussion(number) => Ok(TypedLiteral::U32(u32::from(number))),
            PlannedPitch::FrequencyHz(_) => {
                Err("Note Field `gm_percussion_note_number` requires a GM percussion Note".into())
            }
        },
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
    plan: &'a ProjectScheduledNote,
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
    plan: &ProjectScheduledNote,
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
    plan: &ProjectScheduledNote,
) -> Result<Option<u64>, String> {
    match voice_value(node, "frames", values, plan)? {
        Some(TypedLiteral::FrameCount(value)) => Ok(Some(value)),
        Some(_) => Err("Voice Sine `frames` must resolve to frame_count".into()),
        None => Ok(None),
    }
}

fn voice_u32(
    node: &functone_project::model::PrimitiveNodeDefinition,
    name: &str,
    values: &std::collections::BTreeMap<ParameterId, TypedLiteral>,
    plan: &ProjectScheduledNote,
) -> Result<Option<u32>, String> {
    match voice_value(node, name, values, plan)? {
        Some(TypedLiteral::U32(value)) => Ok(Some(value)),
        Some(_) => Err(format!("Voice Parameter `{name}` must resolve to u32")),
        None => Ok(None),
    }
}

fn voice_gm_model_version(
    node: &functone_project::model::PrimitiveNodeDefinition,
) -> Result<u32, String> {
    match node.parameters.get("model_version") {
        None => Ok(1),
        Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(version)))) => {
            Ok(*version)
        }
        Some(_) => Err("GM Instrument model_version must be a u32 literal".into()),
    }
}

fn gm_preset_for_program(program_number: u32) -> Result<GmPresetId, String> {
    ALL_GM_PRESETS
        .iter()
        .copied()
        .find(|preset| u32::from(preset.program_number()) == program_number)
        .ok_or_else(|| format!("GM program_number must be in 1..=128, got {program_number}"))
}

fn source_preset_for_name(name: &str) -> Result<SourcePresetId, String> {
    ALL_SOURCE_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.name() == name)
        .ok_or_else(|| format!("unknown Source Preset `{name}`"))
}

fn formant_spec_for_source_preset(
    preset: SourcePresetId,
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<FormantSynthSpec, String> {
    preset
        .formant_synth_spec(frequency_hz, frames, sample_rate)
        .ok_or_else(|| {
            format!(
                "Source Preset `{}` is not a supported formant vowel",
                preset.name()
            )
        })
}

fn voice_formant_work(
    graph: &GraphDefinition,
    voice_frames: u64,
    plan: &ProjectScheduledNote,
) -> Result<u64, String> {
    let mut total = 0_u64;
    let formant_nodes = graph
        .nodes
        .iter()
        .filter_map(|(id, definition)| match definition {
            NodeDefinition::Primitive(node) if node.operation.as_str() == "formant_synth" => {
                Some(id)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if plan.formant_curve.is_some() && formant_nodes.len() != 1 {
        return Err(format!(
            "Note Formant Curve requires exactly one formant_synth Voice Node; found {}",
            formant_nodes.len()
        ));
    }
    for definition in graph.nodes.values() {
        let NodeDefinition::Primitive(node) = definition else {
            continue;
        };
        if node.operation.as_str() != "formant_synth" {
            continue;
        }
        let count = if let Some(curve) = &plan.formant_curve {
            curve.first().map_or(0, |point| point.formants.len()) as u64
        } else {
            match node.parameters.get("keyframes") {
                Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Array(
                    keyframes,
                )))) => match keyframes.first() {
                    Some(TypedLiteral::Builtin(BuiltinValue::FormantSynthKeyframe(keyframe))) => {
                        keyframe.formants.len() as u64
                    }
                    _ => {
                        return Err(
                            "FormantSynth requires a non-empty typed keyframes literal".into()
                        );
                    }
                },
                _ => return Err("FormantSynth requires a typed keyframes literal".into()),
            }
        };
        let work = voice_frames
            .checked_mul(count)
            .ok_or("FormantSynth work estimate overflow")?;
        total = total
            .checked_add(work)
            .ok_or("FormantSynth work estimate overflow")?;
    }
    Ok(total)
}

fn pitch_curve_control(
    curve: &[PlannedPitchCurvePoint],
    base_frequency_hz: f64,
) -> Result<ControlSignal, String> {
    let points = curve
        .iter()
        .map(|point| {
            Ok(ControlPoint {
                position: FramePosition::new(
                    i64::try_from(point.frame_offset)
                        .map_err(|_| "Pitch Curve frame exceeds FramePosition")?,
                ),
                value: base_frequency_hz * point.ratio,
                interpolation: match point.interpolation {
                    ControlInterpolation::Linear => Interpolation::Linear,
                    ControlInterpolation::Step => Interpolation::Step,
                },
            })
        })
        .collect::<Result<Vec<_>, &str>>()
        .map_err(str::to_owned)?;
    Ok(ControlSignal::curve(Envelope::new(points).map_err(
        |error| format!("Pitch Curve control is invalid: {error:?}"),
    )?))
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

fn voice_frames_follow_gate(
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

fn voice_single_audio_input(
    node: &functone_project::model::PrimitiveNodeDefinition,
    operation: &str,
) -> Result<Vec<NodeOutputRef>, String> {
    match node.inputs.get("audio") {
        Some(PrimitiveInputBinding::Single(SignalBinding::NodeOutput(reference))) => {
            Ok(vec![reference.clone()])
        }
        _ => Err(format!(
            "{operation} requires a single `audio` node_output input"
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

fn lower_tempo_map(
    definition: &functone_project::model::TempoMapDefinition,
    rate: SampleRate,
) -> Result<TempoMap, String> {
    let base_bpm = Bpm::new(definition.base_bpm)
        .map_err(|error| format!("invalid Tempo Map base_bpm: {error:?}"))?;
    let changes = definition
        .changes
        .iter()
        .map(|change| {
            Ok(RuntimeTempoChange {
                at: BeatPosition::new(change.at),
                bpm: Bpm::new(change.bpm)
                    .map_err(|error| format!("invalid Tempo Change BPM: {error:?}"))?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    TempoMap::new(rate, base_bpm, changes).map_err(|error| format!("invalid Tempo Map: {error:?}"))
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

fn plan_project_sequence(
    authored: &[functone_project::model::NoteEvent],
    envelope_overrides: &[ProjectNoteEnvelopeOverrides],
    renderer_envelope: Option<EarlySequenceEnvelope>,
    amplitude_scale: f64,
    tempo: &TempoMap,
    tuning: &Tuning,
    rate: SampleRate,
) -> Result<Vec<ProjectScheduledNote>, String> {
    if authored.len() != envelope_overrides.len() {
        return Err("Note override plan length does not match authored Notes".into());
    }
    if !amplitude_scale.is_finite() {
        return Err("Sequence Renderer amplitude_scale must be finite".into());
    }
    authored
        .iter()
        .zip(envelope_overrides.iter())
        .map(|(note, overrides)| {
            let pitch = match note.pitch {
                ProjectPitch::Degree(degree) => PlannedPitch::FrequencyHz(
                    tuning
                        .frequency_for_degree(degree)
                        .map_err(|error| format!("Sequence planning failed: {error:?}"))?,
                ),
                ProjectPitch::Hertz(hertz) => PlannedPitch::FrequencyHz(hertz.get()),
                ProjectPitch::GmPercussion(number) => {
                    if !(35..=81).contains(&number) {
                        return Err(format!(
                            "Note `{}` GM percussion note number must be between 35 and 81",
                            note.id
                        ));
                    }
                    PlannedPitch::GmPercussion(number)
                }
            };
            let amplitude = note.amplitude.get() * amplitude_scale;
            if !amplitude.is_finite() {
                return Err(format!(
                    "Note `{}` amplitude overflows after Renderer scaling",
                    note.id
                ));
            }
            let start = BeatPosition::new(note.start);
            let duration = BeatDuration::new(note.duration)
                .map_err(|error| format!("Note `{}` duration is invalid: {error:?}", note.id))?;
            let gate = BeatDuration::new(note.gate)
                .map_err(|error| format!("Note `{}` gate is invalid: {error:?}", note.id))?;
            if gate.rational().cmp_checked(duration.rational()).is_gt() {
                return Err(format!("Note `{}` Gate exceeds Duration", note.id));
            }
            let note_end = start
                .checked_add(duration)
                .map_err(|error| format!("Note `{}` end position is invalid: {error:?}", note.id))?;
            let gate_end = start
                .checked_add(gate)
                .map_err(|error| format!("Note `{}` Gate end is invalid: {error:?}", note.id))?;
            let start_frame = tempo
                .frame_at(start)
                .map_err(|error| format!("Sequence planning failed: {error:?}"))?;
            let note_end_frame = tempo
                .frame_at(note_end)
                .map_err(|error| format!("Sequence planning failed: {error:?}"))?;
            let gate_end_frame = tempo
                .frame_at(gate_end)
                .map_err(|error| format!("Sequence planning failed: {error:?}"))?;
            let gate_frames = gate_end_frame.get() as i128 - start_frame.get() as i128;
            if gate_frames < 0 || gate_frames > u64::MAX as i128 {
                return Err(format!("Note `{}` Gate frame range is invalid", note.id));
            }
            if matches!(pitch, PlannedPitch::FrequencyHz(frequency) if frequency >= f64::from(rate.get()) / 2.0) {
                return Err(format!("Note `{}` frequency is at or above Nyquist", note.id));
            }
            let pitch_curve = overrides
                .pitch_curve
                .as_deref()
                .map(|points| {
                    let PlannedPitch::FrequencyHz(base_frequency) = pitch else {
                        return Err(format!(
                "Note `{}` Pitch Curve requires a supported NoteField-frequency Voice source",
                            note.id
                        ));
                    };
                    let gate_frames = u64::try_from(gate_frames)
                        .map_err(|_| format!("Note `{}` Gate frame count is invalid", note.id))?;
                    plan_pitch_curve(points, gate_frames, base_frequency, rate, note.id.as_str())
                })
                .transpose()?;
            let formant_curve = overrides
                .formant_curve
                .as_deref()
                .map(|points| {
                    let gate_frames = u64::try_from(gate_frames)
                        .map_err(|_| format!("Note `{}` Gate frame count is invalid", note.id))?;
                    plan_formant_curve(points, gate_frames, note.id.as_str())
                })
                .transpose()?;
            let amplitude_curve = overrides
                .amplitude_curve
                .as_deref()
                .map(|points| {
                    let gate_frames = u64::try_from(gate_frames)
                        .map_err(|_| format!("Note `{}` Gate frame count is invalid", note.id))?;
                    plan_amplitude_curve(points, gate_frames, note.id.as_str())
                })
                .transpose()?;
            let envelope = match renderer_envelope {
                Some(default) => Some(EarlySequenceEnvelope {
                    attack_frames: overrides.attack_frames.unwrap_or(default.attack_frames),
                    release_frames: overrides.release_frames.unwrap_or(default.release_frames),
                }),
                None if overrides.attack_frames.is_some() && overrides.release_frames.is_some() => {
                    return Err(format!(
                        "Note `{}` attack_frames and release_frames require a Sequence Renderer Attack/Release Envelope",
                        note.id
                    ));
                }
                None if overrides.attack_frames.is_some() => {
                    return Err(format!(
                        "Note `{}` attack_frames requires a Sequence Renderer Attack/Release Envelope",
                        note.id
                    ));
                }
                None if overrides.release_frames.is_some() => {
                    return Err(format!(
                        "Note `{}` release_frames requires a Sequence Renderer Attack/Release Envelope",
                        note.id
                    ));
                }
                None => None,
            };
            Ok(ProjectScheduledNote {
                start_frame,
                note_end_frame,
                gate_end_frame,
                pitch,
                amplitude,
                pan: note.pan.map(|value| value.get()),
                envelope,
                pitch_curve,
                formant_curve,
                amplitude_curve,
            })
        })
        .collect()
}

/// Hash only the resolved material that determines one Sequence Renderer
/// output. The identity is deliberately versioned separately from the on-disk
/// format so changes to renderer semantics can invalidate old cache entries.
struct SequenceRendererCacheKeyInput<'a> {
    renderer: &'a functone_project::reader::EarlySequenceCompositionRenderer,
    plans: &'a [ProjectScheduledNote],
    voice_graph: &'a GraphDefinition,
    tempo: &'a TempoMap,
    tuning: &'a Tuning,
    rate: SampleRate,
    logical_frames: u64,
    output_frames: u64,
    host_identity: &'a str,
    binary_identity: AudioHash,
}

fn sequence_renderer_cache_key(input: SequenceRendererCacheKeyInput<'_>) -> AudioHash {
    const IMPLEMENTATION_ID: &str = env!("FUNCTONE_RENDER_IMPLEMENTATION_ID");
    let SequenceRendererCacheKeyInput {
        renderer,
        plans,
        voice_graph,
        tempo,
        tuning,
        rate,
        logical_frames,
        output_frames,
        host_identity,
        binary_identity,
    } = input;
    let dependencies = format!(
        "renderer={renderer:?}\nplans={plans:?}\nvoice_graph={voice_graph:?}\ntempo={tempo:?}\ntuning={tuning:?}\nrate={rate:?}\nlogical_frames={logical_frames}\noutput_frames={output_frames}"
    );
    let mut hash = Sha256::new();
    hash.update(b"functone/persistent-sequence-renderer-key-v2\0");
    hash.update((IMPLEMENTATION_ID.len() as u64).to_le_bytes());
    hash.update(IMPLEMENTATION_ID.as_bytes());
    hash.update((env!("CARGO_PKG_VERSION").len() as u64).to_le_bytes());
    hash.update(env!("CARGO_PKG_VERSION").as_bytes());
    hash.update(std::env::consts::OS.as_bytes());
    hash.update([0]);
    hash.update(std::env::consts::ARCH.as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_TARGET_ENV").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_TARGET_FEATURES").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_PROFILE").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_OPT_LEVEL").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_DEBUG").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_RUSTFLAGS").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_FEATURE_SET").as_bytes());
    hash.update([0]);
    hash.update(env!("FUNCTONE_BUILD_RUSTC_VERSION").as_bytes());
    hash.update([0]);
    hash.update(host_identity.as_bytes());
    hash.update([0]);
    hash.update(binary_identity);
    // Compile-time target features that can change floating-point DSP results.
    for (name, enabled) in [
        ("sse2", cfg!(target_feature = "sse2")),
        ("avx", cfg!(target_feature = "avx")),
        ("avx2", cfg!(target_feature = "avx2")),
        ("fma", cfg!(target_feature = "fma")),
        ("neon", cfg!(target_feature = "neon")),
    ] {
        hash.update(name.as_bytes());
        hash.update([u8::from(enabled)]);
    }
    hash.update((dependencies.len() as u64).to_le_bytes());
    hash.update(dependencies.as_bytes());
    hash.finalize().into()
}

/// Persistent reuse is fail-closed outside environments for which a stable
/// native identity is available. Linux CPU, kernel, and distribution data are
/// combined so Pure floating-point output is not shared across unlike hosts.
fn native_host_identity() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let os_release = std::fs::read_to_string("/etc/os-release").ok()?;
    let kernel = std::fs::read_to_string("/proc/version").ok()?;
    let mut identity_fields = std::collections::BTreeSet::new();
    for line in cpuinfo.lines() {
        if [
            "vendor_id",
            "model name",
            "cpu family",
            "model",
            "stepping",
            "flags",
            "Features",
        ]
        .iter()
        .any(|field| line.starts_with(field))
        {
            identity_fields.insert(line.trim().to_owned());
        }
    }
    if !identity_fields
        .iter()
        .any(|field| field.starts_with("model name"))
    {
        return None;
    }
    Some(format!(
        "{}\n{}\n{}",
        identity_fields.into_iter().collect::<Vec<_>>().join("\n"),
        os_release,
        kernel
    ))
}

fn native_binary_identity() -> Option<AudioHash> {
    let path = std::env::current_exe().ok()?;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 128 * 1024];
    loop {
        let count = file.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Some(hasher.finalize().into())
}

fn plan_amplitude_curve(
    authored: &[EarlyAmplitudeCurvePoint],
    gate_frames: u64,
    note_id: &str,
) -> Result<Vec<PlannedAmplitudeCurvePoint>, String> {
    let mut planned = Vec::with_capacity(authored.len());
    for point in authored {
        let numerator = i128::from(gate_frames)
            .checked_mul(i128::from(point.at_gate_fraction.numerator()))
            .ok_or_else(|| format!("Note `{note_id}` Amplitude Curve frame position overflow"))?;
        let denominator = i128::from(point.at_gate_fraction.denominator());
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        let twice_remainder = remainder
            .unsigned_abs()
            .checked_mul(2)
            .ok_or_else(|| format!("Note `{note_id}` Amplitude Curve rounding overflow"))?;
        let denominator_unsigned = denominator as u128;
        let round_up = twice_remainder > denominator_unsigned
            || (twice_remainder == denominator_unsigned && quotient.rem_euclid(2) != 0);
        let rounded = if round_up {
            quotient.checked_add(1).ok_or_else(|| {
                format!("Note `{note_id}` Amplitude Curve frame position overflow")
            })?
        } else {
            quotient
        };
        let frame_offset = u64::try_from(rounded)
            .map_err(|_| format!("Note `{note_id}` Amplitude Curve frame position is invalid"))?;
        if planned
            .last()
            .is_some_and(|previous: &PlannedAmplitudeCurvePoint| {
                previous.frame_offset >= frame_offset
            })
        {
            return Err(format!(
                "Note `{note_id}` Amplitude Curve points collapse to the same frame after Gate conversion"
            ));
        }
        planned.push(PlannedAmplitudeCurvePoint {
            at_gate_fraction: point.at_gate_fraction,
            frame_offset,
            gain: point.gain.get(),
            interpolation: point.interpolation,
        });
    }
    Ok(planned)
}

fn plan_formant_curve(
    authored: &[EarlyFormantCurvePoint],
    gate_frames: u64,
    note_id: &str,
) -> Result<Vec<PlannedFormantCurvePoint>, String> {
    let mut planned = Vec::with_capacity(authored.len());
    for point in authored {
        let numerator = i128::from(gate_frames)
            .checked_mul(i128::from(point.at_gate_fraction.numerator()))
            .ok_or_else(|| format!("Note `{note_id}` Formant Curve frame position overflow"))?;
        let denominator = i128::from(point.at_gate_fraction.denominator());
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        let twice_remainder = remainder
            .unsigned_abs()
            .checked_mul(2)
            .ok_or_else(|| format!("Note `{note_id}` Formant Curve rounding overflow"))?;
        let denominator_unsigned = denominator as u128;
        let round_up = twice_remainder > denominator_unsigned
            || (twice_remainder == denominator_unsigned && quotient.rem_euclid(2) != 0);
        let rounded = if round_up {
            quotient
                .checked_add(1)
                .ok_or_else(|| format!("Note `{note_id}` Formant Curve frame position overflow"))?
        } else {
            quotient
        };
        let frame_offset = u64::try_from(rounded)
            .map_err(|_| format!("Note `{note_id}` Formant Curve frame position is invalid"))?;
        if planned
            .last()
            .is_some_and(|previous: &PlannedFormantCurvePoint| {
                previous.frame_offset >= frame_offset
            })
        {
            return Err(format!(
                "Note `{note_id}` Formant Curve points collapse to the same frame after Gate conversion"
            ));
        }
        planned.push(PlannedFormantCurvePoint {
            at_gate_fraction: point.at_gate_fraction,
            frame_offset,
            formants: point.formants.clone(),
        });
    }
    Ok(planned)
}

fn plan_pitch_curve(
    authored: &[EarlyPitchCurvePoint],
    gate_frames: u64,
    base_frequency_hz: f64,
    rate: SampleRate,
    note_id: &str,
) -> Result<Vec<PlannedPitchCurvePoint>, String> {
    let gate_frames_i128 = i128::from(gate_frames);
    let mut planned = Vec::with_capacity(authored.len());
    for point in authored {
        let numerator = gate_frames_i128
            .checked_mul(i128::from(point.at_gate_fraction.numerator()))
            .ok_or_else(|| format!("Note `{note_id}` Pitch Curve frame position overflow"))?;
        let denominator = i128::from(point.at_gate_fraction.denominator());
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        let twice_remainder = remainder
            .unsigned_abs()
            .checked_mul(2)
            .ok_or_else(|| format!("Note `{note_id}` Pitch Curve rounding overflow"))?;
        let denominator_unsigned = denominator as u128;
        let round_up = twice_remainder > denominator_unsigned
            || (twice_remainder == denominator_unsigned && quotient.rem_euclid(2) != 0);
        let rounded = if round_up {
            quotient
                .checked_add(1)
                .ok_or_else(|| format!("Note `{note_id}` Pitch Curve frame position overflow"))?
        } else {
            quotient
        };
        let frame_offset = u64::try_from(rounded)
            .map_err(|_| format!("Note `{note_id}` Pitch Curve frame position is invalid"))?;
        if planned
            .last()
            .is_some_and(|previous: &PlannedPitchCurvePoint| previous.frame_offset >= frame_offset)
        {
            return Err(format!(
                "Note `{note_id}` Pitch Curve points collapse to the same frame after Gate conversion"
            ));
        }
        let ratio = point.ratio.get();
        let frequency_hz = base_frequency_hz * ratio;
        if !frequency_hz.is_finite()
            || frequency_hz <= 0.0
            || frequency_hz >= f64::from(rate.get()) / 2.0
        {
            return Err(format!(
                "Note `{note_id}` Pitch Curve frequency is outside (0, Nyquist)"
            ));
        }
        planned.push(PlannedPitchCurvePoint {
            at_gate_fraction: point.at_gate_fraction,
            frame_offset,
            ratio,
            interpolation: point.interpolation,
        });
    }
    Ok(planned)
}

fn preflight(
    plans: &[ProjectScheduledNote],
    voice_node_count: usize,
    limits: &ResourceLimits,
) -> Result<(), String> {
    if plans.is_empty() {
        return Err("Sequence has no renderable Notes".into());
    }
    let mut total_voice_frames = 0_u64;
    let mut edges = Vec::with_capacity(plans.len().saturating_mul(2));
    for plan in plans {
        let gate_frames = plan.gate_duration_frames().get();
        let envelope = plan.envelope;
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
        if frames == 0 || frames > limits.output_frames {
            return Err("a Note Voice has an unsupported rendered frame count".into());
        }
        let gate_end = u64::try_from(plan.gate_end_frame.get())
            .map_err(|_| "a Note has a negative Gate end frame".to_owned())?;
        let voice_end = gate_end
            .checked_add(envelope.map_or(0, |value| value.release_frames))
            .and_then(|end| end.checked_add(u64::from(envelope.is_some())))
            .ok_or_else(|| "Sequence Voice end frame overflow".to_owned())?;
        if voice_end > limits.output_frames {
            return Err(format!(
                "Resource limit exceeded: output_frames requires {voice_end} frames (limit {})",
                limits.output_frames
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
        if total_voice_frames > limits.cumulative_voice_graph_node_frames {
            return Err(format!(
                "Resource limit exceeded: cumulative_voice_graph_node_frames requires {total_voice_frames} (limit {})",
                limits.cumulative_voice_graph_node_frames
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
            if peak as u64 > limits.maximum_gate_polyphony {
                return Err(format!(
                    "Resource limit exceeded: maximum_gate_polyphony requires {peak} simultaneous voices (limit {})",
                    limits.maximum_gate_polyphony
                ));
            }
        }
    }
    Ok(())
}

fn validate_pitch_voice_compatibility(
    plan: &ProjectScheduledNote,
    graph: &GraphDefinition,
) -> Result<(), String> {
    let PlannedPitch::GmPercussion(number) = plan.pitch else {
        return Ok(());
    };
    if !(35..=81).contains(&number) {
        return Err("GM percussion note number must be between 35 and 81".into());
    }
    let mut has_percussion = false;
    for (id, definition) in &graph.nodes {
        let NodeDefinition::Primitive(node) = definition else {
            continue;
        };
        match node.operation.as_str() {
            "gm_percussion" => has_percussion = true,
            "sine" | "oscillator" | "harmonic_stack" | "formant_synth" | "source_preset"
            | "gm_instrument" => {
                return Err(format!(
                    "GM percussion Note cannot be rendered by frequency-based Voice Node `{id}`"
                ));
            }
            _ => {}
        }
    }
    if !has_percussion {
        return Err("GM percussion Note requires a GM Percussion Voice Node".into());
    }
    Ok(())
}

#[cfg(test)]
mod mp3b_tests {
    use super::*;

    #[test]
    fn gm_model_version_defaults_to_one_and_requires_a_typed_literal() {
        let mut node =
            functone_project::model::PrimitiveNodeDefinition::new("gm_instrument".parse().unwrap());
        assert_eq!(voice_gm_model_version(&node).unwrap(), 1);
        node.parameters.insert(
            "model_version".parse().unwrap(),
            StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(2))),
        );
        assert_eq!(voice_gm_model_version(&node).unwrap(), 2);
        node.parameters.insert(
            "model_version".parse().unwrap(),
            StaticBinding::Parameter("version".parse().unwrap()),
        );
        assert!(voice_gm_model_version(&node).is_err());
    }

    fn beat(numerator: i64, denominator: u64) -> Rational {
        Rational::new(numerator, denominator).unwrap()
    }

    #[test]
    fn voice_output_channel_preflight_tracks_mix_rows_and_rejects_unresolved_graphs() {
        let source_id: NodeId = "tone".parse().unwrap();
        let stereo_id: NodeId = "stereo".parse().unwrap();
        let nodes = vec![
            LoweredVoiceNode {
                project_id: source_id.clone(),
                runtime_id: 0,
                operation: AudioOp::Sine(SineSpec {
                    frequency_hz: 440.0,
                    amplitude: Sample::ONE,
                    frames: FrameCount::new(16),
                    sample_rate: SampleRate::new(48_000).unwrap(),
                    phase_cycles: 0.0,
                }),
                inputs: Vec::new(),
                control_position: None,
            },
            LoweredVoiceNode {
                project_id: stereo_id.clone(),
                runtime_id: 1,
                operation: AudioOp::Mix {
                    matrix: vec![vec![Sample::ONE], vec![Sample::ONE]],
                },
                inputs: vec![NodeOutputRef {
                    node: source_id,
                    port: "audio".parse().unwrap(),
                }],
                control_position: None,
            },
        ];
        assert_eq!(
            resolve_voice_output_channels(&nodes, &stereo_id).unwrap(),
            2
        );
        assert_eq!(
            resolve_voice_output_channels(&nodes[..1], &nodes[0].project_id).unwrap(),
            1
        );
    }

    #[test]
    fn swing_maps_eighth_and_sixteenth_pairs_with_exact_rationals() {
        let eighth = SwingTransform {
            origin: Rational::zero(),
            scale: Rational::one(),
            subdivision: SwingSubdivision::Eighth,
            ratio: beat(2, 3),
        };
        for (input, expected) in [
            (beat(0, 1), beat(0, 1)),
            (beat(1, 4), beat(1, 3)),
            (beat(1, 2), beat(2, 3)),
            (beat(3, 4), beat(5, 6)),
            (beat(1, 1), beat(1, 1)),
            (beat(5, 4), beat(4, 3)),
        ] {
            assert_eq!(map_swing_position(input, Some(eighth)).unwrap(), expected);
        }
        let swung_start = map_swing_position(beat(1, 2), Some(eighth)).unwrap();
        let swung_note_end = map_swing_position(beat(3, 4), Some(eighth)).unwrap();
        let swung_gate_end = map_swing_position(beat(3, 4), Some(eighth)).unwrap();
        assert_eq!(swung_note_end.checked_sub(swung_start).unwrap(), beat(1, 6));
        assert_eq!(swung_gate_end.checked_sub(swung_start).unwrap(), beat(1, 6));

        let sixteenth = SwingTransform {
            subdivision: SwingSubdivision::Sixteenth,
            ..eighth
        };
        assert_eq!(
            map_swing_position(beat(1, 4), Some(sixteenth)).unwrap(),
            beat(1, 3)
        );
        assert_eq!(
            map_swing_position(beat(1, 2), Some(sixteenth)).unwrap(),
            beat(1, 2)
        );
    }

    #[test]
    fn swing_uses_instance_origin_and_scale_and_rejects_nested_warping() {
        let context = instance_swing_context(
            None,
            Some(Swing {
                subdivision: SwingSubdivision::Eighth,
                ratio: beat(2, 3),
            }),
            beat(3, 1),
            beat(2, 1),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            map_swing_position(beat(4, 1), Some(context)).unwrap(),
            beat(13, 3)
        );
        assert!(
            instance_swing_context(
                Some(context),
                Some(Swing {
                    subdivision: SwingSubdivision::Eighth,
                    ratio: beat(2, 3),
                }),
                Rational::zero(),
                Rational::one(),
            )
            .is_err()
        );
        assert_eq!(
            instance_swing_context(
                Some(context),
                Some(Swing {
                    subdivision: SwingSubdivision::Eighth,
                    ratio: beat(1, 2),
                }),
                Rational::zero(),
                Rational::one(),
            )
            .unwrap()
            .unwrap()
            .origin,
            context.origin
        );
    }

    #[test]
    fn amplitude_ramp_spans_all_repeats_in_musical_time() {
        let ramp = AmplitudeRampTransform {
            origin: Rational::zero(),
            scale: Rational::one(),
            span: beat(8, 1),
            start: 0.3,
            end: 1.0,
        };
        for (position, expected) in [
            (beat(0, 1), 0.3),
            (beat(4, 1), 0.65),
            (beat(8, 1), 1.0),
            (beat(10, 1), 1.0),
        ] {
            assert!((amplitude_ramp_value(ramp, position).unwrap() - expected).abs() < 1e-12);
        }
    }

    fn source(frames: usize, raw: i32) -> std::sync::Arc<PositionedAudio> {
        std::sync::Arc::new(
            PositionedAudio::new(
                FramePosition::new(0),
                functone_core::AudioBuffer::from_channels(vec![vec![
                    Sample::from_raw(raw);
                    frames
                ]])
                .unwrap(),
            )
            .unwrap(),
        )
    }

    fn melodic_key(
        program_number: u32,
        frequency: f64,
        velocity: f64,
        frames: u64,
        sample_rate: u32,
    ) -> GmSourceKey {
        GmSourceKey::Melodic {
            program_number,
            model_version: 1,
            frequency_bits: frequency.to_bits(),
            frequency_control_hash: None,
            velocity_bits: velocity.to_bits(),
            frames,
            sample_rate,
        }
    }

    fn melodic_pitch_curve_key(
        program_number: u32,
        frequency: f64,
        velocity: f64,
        frames: u64,
        sample_rate: u32,
        control: &ControlSignal,
    ) -> GmSourceKey {
        GmSourceKey::Melodic {
            program_number,
            model_version: 1,
            frequency_bits: frequency.to_bits(),
            frequency_control_hash: Some(control.canonical_hash()),
            velocity_bits: velocity.to_bits(),
            frames,
            sample_rate,
        }
    }

    fn melodic_version_key(
        program_number: u32,
        model_version: u32,
        frequency: f64,
        velocity: f64,
        frames: u64,
        sample_rate: u32,
    ) -> GmSourceKey {
        GmSourceKey::Melodic {
            program_number,
            model_version,
            frequency_bits: frequency.to_bits(),
            frequency_control_hash: None,
            velocity_bits: velocity.to_bits(),
            frames,
            sample_rate,
        }
    }

    #[test]
    fn gm_source_cache_reuses_exact_melodic_and_percussion_keys() {
        let mut cache = GmSourceCache::new();
        let key = melodic_key(1, 440.0, 0.7, 4, 48_000);
        let mut generated = 0_i32;
        let first = cache
            .get_or_generate(key, || {
                generated += 1;
                Ok(source(4, 7))
            })
            .unwrap();
        let repeated = cache
            .get_or_generate(key, || {
                generated += 1;
                Ok(source(4, 7))
            })
            .unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &repeated));
        assert_eq!(generated, 1);

        let drum_key = GmSourceKey::Percussion {
            note_number: 36,
            velocity_bits: 0.7_f64.to_bits(),
            frames: 4,
            sample_rate: 48_000,
        };
        let drum_first = cache
            .get_or_generate(drum_key, || Ok(source(4, 9)))
            .unwrap();
        let drum_repeated = cache
            .get_or_generate(drum_key, || Ok(source(4, 9)))
            .unwrap();
        assert!(std::sync::Arc::ptr_eq(&drum_first, &drum_repeated));
        assert!(!std::sync::Arc::ptr_eq(&first, &drum_first));
        assert_eq!(cache.melodic.requests, 2);
        assert_eq!(cache.melodic.hits, 1);
        assert_eq!(cache.melodic.generated, 1);
        assert_eq!(cache.percussion.requests, 2);
        assert_eq!(cache.percussion.hits, 1);
        assert_eq!(cache.percussion.generated, 1);
    }

    #[test]
    fn gm_source_cache_keys_use_exact_generation_inputs() {
        let base = melodic_key(1, 440.0, 0.5, 1, 48_000);
        let variants = [
            melodic_key(2, 440.0, 0.5, 1, 48_000),
            melodic_key(1, f64::from_bits(440.0_f64.to_bits() + 1), 0.5, 1, 48_000),
            melodic_key(1, 440.0, f64::from_bits(0.5_f64.to_bits() + 1), 1, 48_000),
            melodic_key(1, 440.0, 0.5, 2, 48_000),
            melodic_key(1, 440.0, 0.5, 1, 44_100),
            GmSourceKey::Percussion {
                note_number: 36,
                velocity_bits: 0.5_f64.to_bits(),
                frames: 1,
                sample_rate: 48_000,
            },
            GmSourceKey::Percussion {
                note_number: 37,
                velocity_bits: 0.5_f64.to_bits(),
                frames: 1,
                sample_rate: 48_000,
            },
        ];
        let mut cache = GmSourceCache::new();
        let mut key_list = vec![base];
        key_list.extend(variants);
        for key in key_list {
            let audio = cache
                .get_or_generate(key, || Ok(source(key.frames() as usize, 11)))
                .unwrap();
            assert_eq!(audio.buffer().frame_count() as u64, key.frames());
        }
        assert_eq!(cache.entries.len(), 8);
        assert_eq!(cache.melodic.hits, 0);
        assert_eq!(cache.percussion.hits, 0);
        assert_ne!(
            melodic_key(1, 0.0, 0.5, 1, 48_000),
            melodic_key(1, -0.0, 0.5, 1, 48_000)
        );
    }

    #[test]
    fn gm_source_cache_separates_model_versions() {
        let first = melodic_version_key(27, 1, 220.0, 0.6, 4096, 48_000);
        let second = melodic_version_key(27, 2, 220.0, 0.6, 4096, 48_000);
        assert_ne!(first, second);
        let mut cache = GmSourceCache::new();
        let mut generated = 0;
        for key in [first, second] {
            cache
                .get_or_generate(key, || {
                    generated += 1;
                    Ok(source(4096, generated))
                })
                .unwrap();
        }
        assert_eq!(generated, 2);
        assert_eq!(cache.melodic.misses, 2);
        assert_eq!(cache.melodic.hits, 0);
    }

    #[test]
    fn gm_source_cache_reuses_identical_pitch_curve_and_separates_curve_content() {
        let curve_a = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 110.0,
                    interpolation: Interpolation::Linear,
                },
                ControlPoint {
                    position: FramePosition::new(12_000),
                    value: 220.0,
                    interpolation: Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let same_curve = curve_a.clone();
        let curve_b = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 110.0,
                    interpolation: Interpolation::Linear,
                },
                ControlPoint {
                    position: FramePosition::new(12_000),
                    value: 165.0,
                    interpolation: Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let key_a = melodic_pitch_curve_key(39, 110.0, 0.6, 12_001, 48_000, &curve_a);
        let key_same = melodic_pitch_curve_key(39, 110.0, 0.6, 12_001, 48_000, &same_curve);
        let key_b = melodic_pitch_curve_key(39, 110.0, 0.6, 12_001, 48_000, &curve_b);
        assert_eq!(key_a, key_same);
        assert_ne!(key_a, key_b);

        let step_curve = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 110.0,
                    interpolation: Interpolation::Step,
                },
                ControlPoint {
                    position: FramePosition::new(12_000),
                    value: 220.0,
                    interpolation: Interpolation::Step,
                },
            ])
            .unwrap(),
        );
        assert_eq!(step_curve.value_at(FramePosition::new(6_000)), 110.0);
        let linear_curve = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 110.0,
                    interpolation: Interpolation::Linear,
                },
                ControlPoint {
                    position: FramePosition::new(12_000),
                    value: 220.0,
                    interpolation: Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        assert_ne!(step_curve.canonical_hash(), linear_curve.canonical_hash());
        assert_eq!(linear_curve.value_at(FramePosition::new(6_000)), 165.0);

        let mut cache = GmSourceCache::new();
        let mut generated = 0;
        let first = cache
            .get_or_generate(key_a, || {
                generated += 1;
                Ok(source(12_001, 3))
            })
            .unwrap();
        let reused = cache
            .get_or_generate(key_same, || {
                generated += 1;
                Ok(source(12_001, 4))
            })
            .unwrap();
        let different = cache
            .get_or_generate(key_b, || {
                generated += 1;
                Ok(source(12_001, 5))
            })
            .unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &reused));
        assert!(!std::sync::Arc::ptr_eq(&first, &different));
        assert_eq!(generated, 2);
        assert_eq!(cache.melodic.hits, 1);
        assert_eq!(cache.melodic.misses, 2);
    }

    #[test]
    fn gm_source_cache_reuses_source_when_only_note_attack_differs() {
        let gate_frames = 12_000_u64;
        let release_frames = 4_800_u64;
        let source_frames = gate_frames + release_frames + 1;
        let mut cache = GmSourceCache::new();
        let mut generated = 0;
        let mut raw_sources = Vec::new();
        for attack_frames in [12_u64, 24_u64] {
            assert!(attack_frames <= gate_frames);
            let key = GmSourceKey::Percussion {
                note_number: 42,
                velocity_bits: 0.5_f64.to_bits(),
                frames: source_frames,
                sample_rate: 48_000,
            };
            raw_sources.push(
                cache
                    .get_or_generate(key, || {
                        generated += 1;
                        Ok(source(source_frames as usize, 7))
                    })
                    .unwrap(),
            );
        }
        assert!(std::sync::Arc::ptr_eq(&raw_sources[0], &raw_sources[1]));
        assert_eq!(generated, 1);
        assert_eq!(cache.percussion.requests, 2);
        assert_eq!(cache.percussion.misses, 1);
        assert_eq!(cache.percussion.hits, 1);
        assert_eq!(cache.percussion.generated, 1);
    }

    #[test]
    fn gm_source_cache_capacity_bypasses_without_evicting_or_changing_audio() {
        let mut cache = GmSourceCache::with_limits(1, 16, 16);
        let first_key = melodic_key(1, 440.0, 0.5, 4, 48_000);
        let first = cache
            .get_or_generate(first_key, || Ok(source(4, 101)))
            .unwrap();
        let blocked_key = melodic_key(2, 440.0, 0.5, 4, 48_000);
        let blocked = cache
            .get_or_generate(blocked_key, || Ok(source(4, 202)))
            .unwrap();
        let too_large_key = melodic_key(3, 440.0, 0.5, 5, 48_000);
        let too_large = cache
            .get_or_generate(too_large_key, || Ok(source(5, 303)))
            .unwrap();
        let first_again = cache
            .get_or_generate(first_key, || panic!("retained entry must hit"))
            .unwrap();

        assert_eq!(blocked.buffer().channel(0).unwrap()[0].raw(), 202);
        assert_eq!(too_large.buffer().channel(0).unwrap()[0].raw(), 303);
        assert!(std::sync::Arc::ptr_eq(&first, &first_again));
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.payload_bytes, 16);
        assert_eq!(cache.peak_payload_bytes, 16);
        assert_eq!(cache.melodic.requests, 4);
        assert_eq!(cache.melodic.hits, 1);
        assert_eq!(cache.melodic.misses, 1);
        assert_eq!(cache.melodic.bypasses, 2);
        assert_eq!(cache.melodic.generated, 3);
        assert_eq!(cache.melodic.insertions, 1);
        assert_eq!(cache.melodic.skipped_capacity, 1);
        assert_eq!(cache.melodic.skipped_oversize, 1);
        assert_eq!(
            cache.melodic.requests,
            cache.melodic.hits + cache.melodic.misses + cache.melodic.bypasses
        );
        assert_eq!(
            cache.melodic.generated,
            cache.melodic.misses + cache.melodic.bypasses
        );

        let mut payload_limited = GmSourceCache::with_limits(4, 16, 16);
        let retained_key = melodic_key(4, 440.0, 0.5, 4, 48_000);
        let retained = payload_limited
            .get_or_generate(retained_key, || Ok(source(4, 404)))
            .unwrap();
        let over_payload_key = melodic_key(5, 440.0, 0.5, 1, 48_000);
        let over_payload = payload_limited
            .get_or_generate(over_payload_key, || Ok(source(1, 505)))
            .unwrap();
        let retained_again = payload_limited
            .get_or_generate(retained_key, || panic!("retained payload must hit"))
            .unwrap();
        assert_eq!(payload_limited.payload_bytes, 16);
        assert_eq!(payload_limited.entries.len(), 1);
        assert_eq!(payload_limited.melodic.skipped_capacity, 1);
        assert_eq!(over_payload.buffer().channel(0).unwrap()[0].raw(), 505);
        assert!(std::sync::Arc::ptr_eq(&retained, &retained_again));
    }

    #[test]
    fn gm_source_cache_lifetime_and_overflow_are_bounded() {
        let key = melodic_key(1, 440.0, 0.5, u64::MAX, 48_000);
        let mut first_render = GmSourceCache::with_limits(4, 1024, 1024);
        let generated = first_render
            .get_or_generate(key, || Ok(source(1, 77)))
            .unwrap();
        assert_eq!(generated.buffer().frame_count(), 1);
        assert_eq!(first_render.melodic.bypasses, 1);
        assert_eq!(first_render.melodic.skipped_oversize, 1);
        assert_eq!(first_render.entries.len(), 0);

        let mut second_render = GmSourceCache::with_limits(0, 0, 0);
        let mut call_count = 0;
        let a = second_render
            .get_or_generate(melodic_key(1, 440.0, 0.5, 1, 48_000), || {
                call_count += 1;
                Ok(source(1, 88))
            })
            .unwrap();
        let b = second_render
            .get_or_generate(melodic_key(1, 440.0, 0.5, 1, 48_000), || {
                call_count += 1;
                Ok(source(1, 88))
            })
            .unwrap();
        assert_eq!(call_count, 2);
        assert!(!std::sync::Arc::ptr_eq(&a, &b));
        assert_eq!(a.buffer(), b.buffer());
        assert_eq!(second_render.melodic.bypasses, 2);
        assert_eq!(second_render.entries.len(), 0);
    }

    #[test]
    fn gm_source_cache_does_not_retain_failed_generation() {
        let key = melodic_key(1, 440.0, 0.5, 1, 48_000);
        let mut cache = GmSourceCache::new();
        assert!(
            cache
                .get_or_generate(key, || Err("preset validation failed".into()))
                .is_err()
        );
        let recovered = cache.get_or_generate(key, || Ok(source(1, 99))).unwrap();
        assert_eq!(recovered.buffer().channel(0).unwrap()[0].raw(), 99);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.melodic.requests, 2);
        assert_eq!(cache.melodic.misses, 2);
        assert_eq!(cache.melodic.generated, 1);
        assert_eq!(cache.melodic.insertions, 1);
    }
}
