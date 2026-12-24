//! Portable built-in DSP operations.

use functone_core::AudioHash;
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

#[cfg(test)]
std::thread_local! {
    static INPUT_HASHED_SIGNAL_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(all(feature = "render-profiling", not(target_arch = "wasm32")))]
mod profiling;

#[cfg(all(feature = "render-profiling", target_arch = "wasm32"))]
mod profiling {
    pub(crate) struct Scope;

    #[inline(always)]
    pub(crate) fn scope(_: &'static str, _: u64) -> Scope {
        Scope
    }

    pub(crate) fn set_enabled(_: bool) {}

    pub(crate) fn snapshot_json() -> String {
        "null".into()
    }
}

#[cfg(feature = "render-profiling")]
pub fn set_profiling_enabled(enabled: bool) {
    profiling::set_enabled(enabled);
}

#[cfg(feature = "render-profiling")]
pub fn profiling_snapshot_json() -> String {
    profiling::snapshot_json()
}

pub mod analysis;
pub mod auto_pan;
pub mod bowed_string;
pub mod chirplet;
pub mod convolution;
pub mod damped_sine;
pub mod delay;
pub mod distortion;
pub mod exp_chirplet;
pub mod fdn_reverb;
pub mod formant_shift;
pub mod formant_synth;
pub mod gabor_atom;
pub mod glottal_pulse;
pub mod glottal_pulse_lf;
pub mod granular;
pub mod guitar_effects;
pub mod harmonic_stack;
pub mod impulse_atom;
pub mod inharmonic_additive;
pub mod karplus_strong;
pub mod modal_plate;
pub mod modulated_delay;
pub mod modulation;
pub mod noise_band;
pub mod oscillator;
pub mod paul_stretch;
pub mod pitch_shift;
pub mod plucked_string;
pub mod polyphase_resampler;
pub mod presets;
pub mod resampler;
pub mod resonator_bank;
pub mod reverb;
pub mod reverse_reverb;
pub mod rotary_speaker;
pub mod spectral_freeze;
pub mod stereo_chorus;
pub mod tape_sim;
pub mod tremolo;
pub mod vibrato_atom;
pub mod vocoder;
pub mod wah;
pub mod waveshaper;
pub use analysis::{
    AmplitudeDistributionData, AnalysisControlField, AnalysisData, AnalysisError, AnalysisKind,
    AnalysisNodeSpec, AnalysisWindow, LoudnessLayout, Measurement, PeakNormalizationInfo,
};
pub use auto_pan::{AutoPanSpec, auto_pan};
pub use bowed_string::{BowedStringError, BowedStringSpec, bowed_string};
pub use chirplet::{ChirpletError, ChirpletSpec, chirplet};
pub use convolution::{ConvolutionError, ConvolutionSpec, convolution};
pub use damped_sine::{DampedSineError, DampedSineSpec, damped_sine};
pub use delay::{DelayError, DelaySpec, delay};
pub use distortion::{
    DistortionBufferPlan, DistortionError, DistortionSpec, MAX_DISTORTION_AUXILIARY_BYTES,
    distortion, distortion_buffer_plan,
};
pub use exp_chirplet::{ExpChirpletError, ExpChirpletSpec, exp_chirplet};
pub use fdn_reverb::{
    FdnReverbError, FdnReverbSpec, StereoFdnReverbBufferPlan, StereoFdnReverbEarlyReflectionsPlan,
    StereoFdnReverbEarlyReflectionsSpec, StereoFdnReverbError, StereoFdnReverbSpec, fdn_reverb,
    stereo_fdn_reverb, stereo_fdn_reverb_buffer_plan, stereo_fdn_reverb_early_reflections_plan,
    stereo_fdn_reverb_with_early_reflections,
};
pub use formant_shift::{FormantShiftError, FormantShiftSpec, formant_shift};
pub use formant_synth::{
    Formant, FormantKeyframe, FormantSynthError, FormantSynthSpec, formant_synth,
    formant_synth_with_frequency_control, validate_formant_synth_spec,
};
pub use gabor_atom::{GaborAtomError, GaborAtomSpec, gabor_atom};
pub use glottal_pulse::{GlottalPulseError, GlottalPulseSpec, glottal_pulse};
pub use glottal_pulse_lf::{
    GlottalPulseLfError, GlottalPulseLfRdError, GlottalPulseLfRdSpec, GlottalPulseLfSpec,
    glottal_pulse_lf, glottal_pulse_lf_rd,
};
pub use granular::{GranularError, GranularSpec, granular};
pub use guitar_effects::{
    GuitarAmpKind, GuitarAmpSpec, GuitarCabinetSpec, GuitarEffectBufferPlan, GuitarEffectError,
    MAX_GUITAR_AMP_AUXILIARY_BYTES, guitar_amp, guitar_amp_buffer_plan, guitar_cabinet,
    guitar_cabinet_buffer_plan, validate_guitar_amp_spec, validate_guitar_cabinet_spec,
};
pub use harmonic_stack::{
    ControlledHarmonicStackSpec, HarmonicStackError, HarmonicStackSpec, controlled_harmonic_stack,
    harmonic_stack,
};
pub use impulse_atom::{ImpulseAtomError, ImpulseAtomSpec, impulse_atom};
pub use inharmonic_additive::{
    InharmonicAdditiveError, InharmonicAdditiveSpec, inharmonic_additive,
};
pub use karplus_strong::{KarplusStrongError, KarplusStrongSpec, karplus_strong};
pub use modal_plate::{MAX_MODAL_PLATE_MODES, ModalPlateError, ModalPlateSpec, modal_plate};
pub use modulated_delay::{
    MAX_MODULATED_DELAY_RING_FRAMES, ModulatedDelayBufferPlan, ModulatedDelayError,
    ModulatedDelaySpec, modulated_delay, modulated_delay_buffer_plan,
};
pub use modulation::{ModulationError, validate_modulation_parameters};
pub use noise_band::{NoiseBandError, NoiseBandSpec, noise_band};
pub use oscillator::{
    ControlledOscillatorSpec, OscillatorError, OscillatorSpec, OscillatorWaveform,
    controlled_oscillator, oscillator, oscillator_duty_threshold, oscillator_phase_increment,
};
pub use paul_stretch::{PaulStretchError, PaulStretchSpec, paul_stretch};
pub use pitch_shift::{PitchShiftError, PitchShiftSpec, pitch_shift};
pub use plucked_string::{PluckedStringError, PluckedStringSpec, plucked_string};
pub use polyphase_resampler::{
    PolyphaseResamplerError, PolyphaseResamplerSpec, polyphase_resampler,
};
pub use resampler::{ResamplerError, ResamplerSpec, resampler};
pub use resonator_bank::{ResonatorBankError, ResonatorBankSpec, ResonatorMode, resonator_bank};
pub use reverb::{ReverbError, ReverbSpec, reverb};
pub use reverse_reverb::{ReverseReverbError, ReverseReverbSpec, reverse_reverb};
pub use rotary_speaker::{RotarySpeakerError, RotarySpeakerSpec, rotary_speaker};
pub use spectral_freeze::{SpectralFreezeError, SpectralFreezeSpec, spectral_freeze};
pub use stereo_chorus::{
    StereoChorusError, StereoChorusSpec, stereo_chorus, stereo_chorus_buffer_plan,
};
pub use tape_sim::{TapeSimError, TapeSimSpec, tape_sim};
pub use tremolo::{TremoloSpec, tremolo};
pub use vibrato_atom::{VibratoAtomError, VibratoAtomSpec, vibrato_atom};
pub use vocoder::{VocoderError, VocoderSpec, vocoder};
pub use wah::{
    AutoWahSpec, LfoWahSpec, WAH_POSITION_SMOOTHING_SECONDS, WahError, WahSpec, WahSweepDirection,
    auto_wah, lfo_wah, validate_auto_wah_spec, validate_lfo_wah_spec, validate_wah_spec, wah,
};
pub use waveshaper::{
    WaveshaperError, WaveshaperKind, WaveshaperSpec, validate_waveshaper_spec, waveshaper,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct RenderKey(pub AudioHash);
impl RenderKey {
    pub fn new(
        module_id: &str,
        implementation_version: u32,
        parameters: &[u8],
        inputs: &[AudioHash],
        sample_rate: SampleRate,
        environment: &str,
        output_port: PortId,
    ) -> Self {
        let mut h = Sha256::new();
        h.update(b"functone/render-key\0");
        h.update(1_u32.to_le_bytes());
        for bytes in [module_id.as_bytes(), parameters, environment.as_bytes()] {
            h.update((bytes.len() as u64).to_le_bytes());
            h.update(bytes);
        }
        h.update(implementation_version.to_le_bytes());
        h.update((inputs.len() as u64).to_le_bytes());
        for input in inputs {
            h.update(input);
        }
        h.update(sample_rate.get().to_le_bytes());
        h.update(output_port.to_le_bytes());
        Self(h.finalize().into())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub renders: u64,
}
#[derive(Default)]
pub struct MemoryRenderCache {
    entries: BTreeMap<RenderKey, Arc<PositionedAudio>>,
    bundle_entries: BTreeMap<RenderKey, Arc<Vec<SignalValue>>>,
    stats: CacheStats,
}
impl MemoryRenderCache {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bundle_entries.clear();
        self.stats = CacheStats::default()
    }
    pub const fn stats(&self) -> CacheStats {
        self.stats
    }
    pub fn get_or_render<F>(
        &mut self,
        key: RenderKey,
        class: Reproducibility,
        render: F,
    ) -> Result<Arc<PositionedAudio>, GraphError>
    where
        F: FnOnce() -> Result<PositionedAudio, GraphError>,
    {
        if class != Reproducibility::Impure {
            if let Some(v) = self.entries.get(&key) {
                self.stats.hits += 1;
                return Ok(v.clone());
            }
        }
        self.stats.misses += 1;
        self.stats.renders += 1;
        let value = Arc::new(render()?);
        if class != Reproducibility::Impure {
            self.entries.insert(key, value.clone());
        }
        Ok(value)
    }

    fn get_or_render_bundle<F>(
        &mut self,
        key: RenderKey,
        class: Reproducibility,
        render: F,
    ) -> Result<Arc<Vec<SignalValue>>, GraphError>
    where
        F: FnOnce() -> Result<Vec<SignalValue>, GraphError>,
    {
        #[cfg(feature = "render-profiling")]
        let lookup_scope = profiling::scope("cache_lookup", 1);
        let cached = if class != Reproducibility::Impure {
            self.bundle_entries.get(&key).cloned()
        } else {
            None
        };
        #[cfg(feature = "render-profiling")]
        drop(lookup_scope);
        if let Some(value) = cached {
            self.stats.hits += 1;
            return Ok(value.clone());
        }
        self.stats.misses += 1;
        self.stats.renders += 1;
        #[cfg(feature = "render-profiling")]
        let render_scope = profiling::scope("cache_miss_render", 1);
        let value = Arc::new(render()?);
        #[cfg(feature = "render-profiling")]
        drop(render_scope);
        if class != Reproducibility::Impure {
            self.bundle_entries.insert(key, value.clone());
        }
        Ok(value)
    }
}

pub type NodeId = u32;
pub type PortId = u32;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Reproducibility {
    Exact,
    Pure,
    Impure,
}

/// Interpolation from a control point toward the following point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interpolation {
    Step,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlPoint {
    pub position: FramePosition,
    pub value: f64,
    /// Selects interpolation from this point to the next point.
    pub interpolation: Interpolation,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    points: Vec<ControlPoint>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlError {
    EmptyCurve,
    UnorderedPoints,
    NonFiniteValue,
    PositionOverflow,
    InvalidFrequency,
    InvalidAmplitude,
    InvalidPhase,
    Allocation,
}

impl Envelope {
    pub fn new(points: Vec<ControlPoint>) -> Result<Self, ControlError> {
        if points.is_empty() {
            return Err(ControlError::EmptyCurve);
        }
        if points.iter().any(|point| !point.value.is_finite()) {
            return Err(ControlError::NonFiniteValue);
        }
        if points
            .windows(2)
            .any(|pair| pair[0].position >= pair[1].position)
        {
            return Err(ControlError::UnorderedPoints);
        }
        Ok(Self { points })
    }

    pub fn points(&self) -> &[ControlPoint] {
        &self.points
    }

    pub fn value_at(&self, frame: FramePosition) -> f64 {
        if frame <= self.points[0].position {
            return self.points[0].value;
        }
        let last = self.points.len() - 1;
        if frame >= self.points[last].position {
            return self.points[last].value;
        }
        let right = self.points.partition_point(|point| point.position <= frame);
        let left_point = self.points[right - 1];
        let right_point = self.points[right];
        match left_point.interpolation {
            Interpolation::Step => left_point.value,
            Interpolation::Linear => {
                let span =
                    (right_point.position.get() as i128 - left_point.position.get() as i128) as f64;
                let offset = (frame.get() as i128 - left_point.position.get() as i128) as f64;
                left_point.value + (right_point.value - left_point.value) * (offset / span)
            }
        }
    }

    fn is_exact(&self) -> bool {
        self.points
            .iter()
            .all(|point| point.interpolation == Interpolation::Step)
    }
}

/// Scalar control over sample frames. Constants are global; curves hold their
/// endpoint values; sampled controls return zero outside their stored range.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlSignal {
    kind: ControlKind,
}

#[derive(Clone, Debug, PartialEq)]
enum ControlKind {
    Constant(f64),
    Curve(Envelope),
    Samples {
        start: FramePosition,
        values: Arc<[f64]>,
    },
}

impl ControlSignal {
    pub fn constant(value: f64) -> Result<Self, ControlError> {
        if !value.is_finite() {
            return Err(ControlError::NonFiniteValue);
        }
        Ok(Self {
            kind: ControlKind::Constant(value),
        })
    }

    pub fn curve(envelope: Envelope) -> Self {
        Self {
            kind: ControlKind::Curve(envelope),
        }
    }

    pub fn samples(start: FramePosition, values: Vec<f64>) -> Result<Self, ControlError> {
        if values.iter().any(|value| !value.is_finite()) {
            return Err(ControlError::NonFiniteValue);
        }
        let len = i64::try_from(values.len()).map_err(|_| ControlError::PositionOverflow)?;
        start
            .get()
            .checked_add(len)
            .ok_or(ControlError::PositionOverflow)?;
        Ok(Self {
            kind: ControlKind::Samples {
                start,
                values: values.into(),
            },
        })
    }

    pub fn value_at(&self, frame: FramePosition) -> f64 {
        match &self.kind {
            ControlKind::Constant(value) => *value,
            ControlKind::Curve(envelope) => envelope.value_at(frame),
            ControlKind::Samples { start, values } => {
                let index = frame.get() as i128 - start.get() as i128;
                usize::try_from(index)
                    .ok()
                    .and_then(|index| values.get(index))
                    .copied()
                    .unwrap_or(0.0)
            }
        }
    }

    pub(crate) fn constant_value(&self) -> Option<f64> {
        match &self.kind {
            ControlKind::Constant(value) => Some(*value),
            ControlKind::Curve(_) | ControlKind::Samples { .. } => None,
        }
    }

    pub fn reproducibility(&self) -> Reproducibility {
        match &self.kind {
            ControlKind::Constant(_) | ControlKind::Samples { .. } => Reproducibility::Exact,
            ControlKind::Curve(envelope) if envelope.is_exact() => Reproducibility::Exact,
            ControlKind::Curve(_) => Reproducibility::Pure,
        }
    }

    pub fn canonical_hash(&self) -> AudioHash {
        let mut hash = Sha256::new();
        hash.update(b"functone/control-signal\0");
        hash.update(1_u32.to_le_bytes());
        match &self.kind {
            ControlKind::Constant(value) => {
                hash.update([0]);
                hash.update(value.to_bits().to_le_bytes());
            }
            ControlKind::Curve(envelope) => {
                hash.update([1]);
                hash.update((envelope.points.len() as u64).to_le_bytes());
                for point in &envelope.points {
                    hash.update(point.position.get().to_le_bytes());
                    hash.update(point.value.to_bits().to_le_bytes());
                    hash.update([match point.interpolation {
                        Interpolation::Step => 0,
                        Interpolation::Linear => 1,
                    }]);
                }
            }
            ControlKind::Samples { start, values } => {
                hash.update([2]);
                hash.update(start.get().to_le_bytes());
                hash.update((values.len() as u64).to_le_bytes());
                for value in values.iter() {
                    hash.update(value.to_bits().to_le_bytes());
                }
            }
        }
        hash.finalize().into()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PortType {
    Audio,
    Control,
    Analysis(AnalysisKind),
}

#[derive(Clone)]
enum SignalValue {
    Audio(Arc<PositionedAudio>),
    Control(Arc<ControlSignal>),
    Analysis(Arc<AnalysisData>),
}

/// A half-open range of local frame indices in a sampler source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SamplerRange {
    start: u64,
    end: u64,
}

impl SamplerRange {
    pub fn new(start: u64, end: u64) -> Option<Self> {
        (start <= end).then_some(Self { start, end })
    }

    pub const fn start(self) -> u64 {
        self.start
    }

    pub const fn end(self) -> u64 {
        self.end
    }

    pub const fn len(self) -> u64 {
        self.end - self.start
    }

    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SamplerInterpolation {
    NearestNeighbor,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SamplerLoop {
    OneShot,
    Forward(SamplerRange),
    PingPong(SamplerRange),
}

/// Source frames advance by `playback_rate * source_rate / output_rate`.
/// Source positions are local to the input buffer, independent of its timeline
/// position. The rates are explicit so the sampler is the explicit conversion
/// boundary when the rates differ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SamplerSpec {
    pub source_range: SamplerRange,
    pub initial_position: f64,
    pub output_start: FramePosition,
    pub output_frames: FrameCount,
    pub source_rate: SampleRate,
    pub output_rate: SampleRate,
    pub interpolation: SamplerInterpolation,
    pub loop_mode: SamplerLoop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SamplerError {
    InvalidSourceRange,
    InvalidLoopRange,
    InvalidInitialPosition,
    InvalidPlaybackRate,
    InvalidAmplitude,
    PositionOverflow,
    Allocation,
}

#[derive(Clone)]
pub enum AudioOp {
    Source(Arc<PositionedAudio>),
    SourceWithReproducibility(Arc<PositionedAudio>, Reproducibility),
    Gain(Sample),
    Reverse,
    Mix {
        matrix: Vec<Vec<Sample>>,
    },
    /// Fixed-frequency/fixed-amplitude mono oscillator.
    Sine(SineSpec),
    /// Basic band-unlimited mono oscillator for triangle, square, sawtooth and pulse waves.
    Oscillator(OscillatorSpec),
    /// Exponentially damped mono sine wave atom.
    DampedSine(DampedSineSpec),
    /// Gaussian-windowed mono sine wave (Gabor) atom.
    GaborAtom(GaborAtomSpec),
    /// Carrierless Gaussian pulse (impulse / click) mono atom.
    ImpulseAtom(ImpulseAtomSpec),
    /// Exponentially damped mono sine wave atom with linear frequency sweep.
    Chirplet(ChirpletSpec),
    /// Exponentially damped mono sine wave atom with exponential (geometric) frequency sweep.
    ExpChirplet(ExpChirpletSpec),
    /// Exponentially damped mono sine wave atom with sinusoidal vibrato (periodic FM).
    VibratoAtom(VibratoAtomSpec),
    /// Karplus-Strong plucked string mono synthesizer.
    KarplusStrong(KarplusStrongSpec),
    /// Bowed-string waveguide mono synthesizer.
    BowedString(BowedStringSpec),
    /// Circular metal plate physical-modeling mono synthesizer.
    ModalPlate(ModalPlateSpec),
    /// Band-limited, exponentially decaying mono noise atom.
    NoiseBand(NoiseBandSpec),
    /// Rosenberg-model glottal flow pulse train mono source.
    GlottalPulse(GlottalPulseSpec),
    /// Liljencrants-Fant (LF) model glottal flow derivative mono source.
    GlottalPulseLf(GlottalPulseLfSpec),
    /// Fant (1995) `Rd`-parameterized Liljencrants-Fant (LF) glottal flow derivative mono source.
    GlottalPulseLfRd(GlottalPulseLfRdSpec),
    /// Glottal-source plus time-varying parallel formant resonator vowel synthesizer.
    FormantSynth(FormantSynthSpec),
    /// Harmonic damped-sine stack mono atom.
    HarmonicStack(HarmonicStackSpec),
    /// Inharmonic stiff-string damped additive mono synthesizer.
    InharmonicAdditive(InharmonicAdditiveSpec),
    /// Emits a Control output without allocating a per-frame array for constants.
    ControlSource(ControlSignal),
    /// Input 0 is frequency in Hz; input 1 is a linear amplitude multiplier.
    ControlledSine(ControlledSineSpec),
    /// Input 0 is a dimensionless output-amplitude envelope.
    Additive(AdditiveSpec),
    /// Inputs: Audio, then scalar amplitude multiplier.
    ControlGain,
    /// Inputs: dimensionless frequency modulator, then scalar amplitude multiplier.
    Fm(FmSpec),
    /// Inputs: dimensionless phase modulator, then scalar amplitude multiplier.
    Pm(PmSpec),
    /// Inputs: source Audio, playback-rate multiplier, linear amplitude.
    Sampler(SamplerSpec),
    /// Fixed-seed mono source using the specified integer PRNG.
    Noise {
        seed: u64,
        frames: FrameCount,
    },
    Biquad(BiquadSpec),
    Compressor(CompressorSpec),
    Limiter(LimiterSpec),
    Delay(DelaySpec),
    /// Append an explicit number of digital-zero frames without shifting input.
    AudioPad {
        tail_frames: FrameCount,
    },
    ModulatedDelay(ModulatedDelaySpec),
    /// Independent left/right modulated delay paths with a phase offset.
    StereoChorus(StereoChorusSpec),
    Tremolo(TremoloSpec),
    AutoPan(AutoPanSpec),
    /// Manual wah: Audio input and normalized Position Control input.
    Wah(WahSpec),
    AutoWah(AutoWahSpec),
    LfoWah(LfoWahSpec),
    Reverb(ReverbSpec),
    FdnReverb(FdnReverbSpec),
    /// Shared-network stereo 8-line Hadamard FDN reverb.
    StereoFdnReverb(StereoFdnReverbSpec),
    /// Shared-network stereo FDN with deterministic feedforward early taps.
    StereoFdnReverbEarlyReflections(StereoFdnReverbEarlyReflectionsSpec),
    ReverseReverb(ReverseReverbSpec),
    ResonatorBank(ResonatorBankSpec),
    Resampler(ResamplerSpec),
    PolyphaseResampler(PolyphaseResamplerSpec),
    PitchShift(PitchShiftSpec),
    Granular(GranularSpec),
    SpectralFreeze(SpectralFreezeSpec),
    PaulStretch(PaulStretchSpec),
    FormantShift(FormantShiftSpec),
    RotarySpeaker(RotarySpeakerSpec),
    /// Inputs: signal Audio, then impulse-response Audio.
    Convolution(ConvolutionSpec),
    /// Inputs: modulator Audio, then carrier Audio.
    Vocoder(VocoderSpec),
    Waveshaper(WaveshaperSpec),
    Distortion(DistortionSpec),
    GuitarAmp(GuitarAmpSpec),
    GuitarCabinet(GuitarCabinetSpec),
    TapeSim(TapeSimSpec),
    Analyze(AnalysisNodeSpec),
    AnalysisToControl {
        source: AnalysisKind,
        channel: usize,
        field: AnalysisControlField,
    },
    PeakNormalize {
        target_peak: Sample,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BiquadKind {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peaking,
    LowShelf,
    HighShelf,
    AllPass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiquadSpec {
    pub kind: BiquadKind,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Knee {
    Hard,
    Soft { width_db: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompressorSpec {
    pub ratio: f64,
    pub attack: FrameCount,
    pub release: FrameCount,
    pub knee: Knee,
    pub lookahead: FrameCount,
    pub external_sidechain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimiterSpec {
    pub ceiling_dbfs: f64,
    pub lookahead: FrameCount,
    pub release: FrameCount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DynamicsError {
    InvalidParameter,
    NonFinite,
    PositionOverflow,
    Allocation,
}
fn op_key(op: &AudioOp, rate: SampleRate) -> (&'static str, Vec<u8>) {
    let mut p = Vec::new();
    let id = match op {
        AudioOp::Source(a) => {
            p.extend_from_slice(&functone_core::positioned_hash(a, rate));
            "source.pcm.v1"
        }
        AudioOp::SourceWithReproducibility(a, r) => {
            p.extend_from_slice(&functone_core::positioned_hash(a, rate));
            p.push(*r as u8);
            "source.declared.v1"
        }
        AudioOp::Gain(g) => {
            p.extend_from_slice(&g.raw().to_le_bytes());
            "dsp.gain"
        }
        AudioOp::Reverse => "dsp.reverse",
        AudioOp::Mix { matrix } => {
            p.extend_from_slice(&(matrix.len() as u64).to_le_bytes());
            for row in matrix {
                p.extend_from_slice(&(row.len() as u64).to_le_bytes());
                for x in row {
                    p.extend_from_slice(&x.raw().to_le_bytes())
                }
            }
            "dsp.mix-matrix"
        }
        AudioOp::Sine(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            "dsp.sine"
        }
        AudioOp::Oscillator(s) => {
            p.push(s.waveform as u8);
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            match s.duty_cycle {
                Some(duty) => {
                    p.push(1);
                    p.extend_from_slice(&duty.to_bits().to_le_bytes());
                }
                None => p.push(0),
            }
            "dsp.oscillator.basic.v1"
        }
        AudioOp::DampedSine(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            "dsp.damped-sine.v1"
        }
        AudioOp::GaborAtom(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.center_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&s.sigma_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.gabor-atom.v1"
        }
        AudioOp::ImpulseAtom(s) => {
            p.extend_from_slice(&s.center_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&s.sigma_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.impulse-atom.v1"
        }
        AudioOp::Chirplet(s) => {
            p.extend_from_slice(&s.start_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.end_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            "dsp.chirplet.v1"
        }
        AudioOp::ExpChirplet(s) => {
            p.extend_from_slice(&s.start_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.end_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            "dsp.exp-chirplet.v1"
        }
        AudioOp::VibratoAtom(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.vibrato_rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.vibrato_depth.to_bits().to_le_bytes());
            p.extend_from_slice(&s.vibrato_phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.vibrato-atom.v1"
        }
        AudioOp::KarplusStrong(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&s.blend.to_bits().to_le_bytes());
            p.extend_from_slice(&s.seed.to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.karplus-strong.v1"
        }
        AudioOp::BowedString(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.bow_pressure.to_bits().to_le_bytes());
            p.extend_from_slice(&s.bow_velocity.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&s.seed.to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.bowed-string.waveguide.v1"
        }
        AudioOp::ModalPlate(s) => {
            p.extend_from_slice(&s.base_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&(s.mode_count as u64).to_le_bytes());
            p.extend_from_slice(&s.peak_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.low_cut_db.to_bits().to_le_bytes());
            p.extend_from_slice(&s.cluster_width_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.decay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&s.low_damping.to_bits().to_le_bytes());
            p.extend_from_slice(&s.hardness.to_bits().to_le_bytes());
            p.extend_from_slice(&s.bloom.to_bits().to_le_bytes());
            p.extend_from_slice(&s.bloom_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&s.seed.to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.modal-plate.v4"
        }
        AudioOp::NoiseBand(s) => {
            p.extend_from_slice(&s.center_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.q.to_bits().to_le_bytes());
            p.extend_from_slice(&s.damping_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.seed.to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.noise-band.v1"
        }
        AudioOp::GlottalPulse(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.open_quotient.to_bits().to_le_bytes());
            p.extend_from_slice(&s.skew.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.glottal-pulse.rosenberg.v1"
        }
        AudioOp::GlottalPulseLf(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.peak_phase.to_bits().to_le_bytes());
            p.extend_from_slice(&s.closure_phase.to_bits().to_le_bytes());
            p.extend_from_slice(&s.return_phase.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.glottal-pulse.lf.v1"
        }
        AudioOp::GlottalPulseLfRd(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.rd.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.glottal-pulse.lf-rd.v1"
        }
        AudioOp::FormantSynth(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.open_quotient.to_bits().to_le_bytes());
            p.extend_from_slice(&s.skew.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.vibrato_rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.vibrato_depth.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&(s.keyframes.len() as u64).to_le_bytes());
            for kf in &s.keyframes {
                p.extend_from_slice(&kf.at_frame.to_le_bytes());
                p.extend_from_slice(&(kf.formants.len() as u64).to_le_bytes());
                for f in &kf.formants {
                    p.extend_from_slice(&f.frequency_hz.to_bits().to_le_bytes());
                    p.extend_from_slice(&f.bandwidth_hz.to_bits().to_le_bytes());
                    p.extend_from_slice(&f.amplitude.to_bits().to_le_bytes());
                }
            }
            "dsp.formant-synth.v1"
        }
        AudioOp::HarmonicStack(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&(s.partials as u64).to_le_bytes());
            p.extend_from_slice(&s.rolloff.to_bits().to_le_bytes());
            p.extend_from_slice(&s.decay_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.harmonic-stack.v1"
        }
        AudioOp::InharmonicAdditive(s) => {
            p.extend_from_slice(&s.frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&s.inharmonicity_b.to_bits().to_le_bytes());
            p.extend_from_slice(&(s.partials as u64).to_le_bytes());
            p.extend_from_slice(&s.rolloff.to_bits().to_le_bytes());
            p.extend_from_slice(&s.decay_rate_per_second.to_bits().to_le_bytes());
            p.extend_from_slice(&s.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&s.frames.get().to_le_bytes());
            p.extend_from_slice(&s.sample_rate.get().to_le_bytes());
            "dsp.inharmonic-additive.v1"
        }
        AudioOp::ControlSource(control) => {
            p.extend_from_slice(&control.canonical_hash());
            "control.source.v1"
        }
        AudioOp::ControlledSine(spec) => {
            p.extend_from_slice(&spec.frames.get().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            "dsp.sine.controlled.v1"
        }
        AudioOp::Additive(spec) => {
            p.extend_from_slice(&spec.frames.get().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&(spec.partials.len() as u64).to_le_bytes());
            for partial in &spec.partials {
                p.extend_from_slice(&partial.frequency_hz.to_bits().to_le_bytes());
                p.extend_from_slice(&partial.amplitude.raw().to_le_bytes());
                p.extend_from_slice(&partial.phase_cycles.to_bits().to_le_bytes());
            }
            "dsp.additive.v1"
        }
        AudioOp::ControlGain => "dsp.control-gain.v1",
        AudioOp::Fm(spec) => {
            p.extend_from_slice(&spec.carrier_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.deviation_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&spec.frames.get().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            "dsp.fm.v1"
        }
        AudioOp::Pm(spec) => {
            p.extend_from_slice(&spec.carrier_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.depth_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.amplitude.raw().to_le_bytes());
            p.extend_from_slice(&spec.frames.get().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            "dsp.pm.v1"
        }
        AudioOp::Noise { seed, frames } => {
            p.extend_from_slice(&seed.to_le_bytes());
            p.extend_from_slice(&frames.get().to_le_bytes());
            "dsp.noise.white.splitmix64.v1"
        }
        AudioOp::Biquad(spec) => {
            p.push(spec.kind as u8);
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.biquad.rbj-direct-form-i.v1"
        }
        AudioOp::Compressor(spec) => {
            p.extend_from_slice(&spec.ratio.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.attack.get().to_le_bytes());
            p.extend_from_slice(&spec.release.get().to_le_bytes());
            p.extend_from_slice(&spec.lookahead.get().to_le_bytes());
            p.push(u8::from(spec.external_sidechain));
            match spec.knee {
                Knee::Hard => p.push(0),
                Knee::Soft { width_db } => {
                    p.push(1);
                    p.extend_from_slice(&width_db.to_bits().to_le_bytes());
                }
            }
            "dsp.compressor.linked-peak.v1"
        }
        AudioOp::Limiter(spec) => {
            p.extend_from_slice(&spec.ceiling_dbfs.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.lookahead.get().to_le_bytes());
            p.extend_from_slice(&spec.release.get().to_le_bytes());
            "dsp.limiter.sample-peak.v1"
        }
        AudioOp::Delay(spec) => {
            p.extend_from_slice(&spec.delay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.feedback.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.delay.v1"
        }
        AudioOp::AudioPad { tail_frames } => {
            p.extend_from_slice(&tail_frames.get().to_le_bytes());
            "dsp.audio-pad.v1"
        }
        AudioOp::ModulatedDelay(spec) => {
            p.extend_from_slice(&spec.base_delay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.depth_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.feedback.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.modulated-delay.v1"
        }
        AudioOp::StereoChorus(spec) => {
            p.extend_from_slice(&spec.base_delay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.depth_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.phase_offset_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.stereo-chorus.modulated-delay.v1"
        }
        AudioOp::Tremolo(spec) => {
            p.extend_from_slice(&spec.rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.depth.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.tremolo.sine.v1"
        }
        AudioOp::AutoPan(spec) => {
            p.extend_from_slice(&spec.rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.depth.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.auto-pan.sine.v1"
        }
        AudioOp::Wah(spec) => {
            p.extend_from_slice(&spec.min_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.max_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.q.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.wah.manual.v1"
        }
        AudioOp::AutoWah(spec) => {
            p.extend_from_slice(&spec.min_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.max_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.q.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.attack_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.release_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.envelope_low_dbfs.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.envelope_high_dbfs.to_bits().to_le_bytes());
            p.push(match spec.sweep_direction {
                WahSweepDirection::Up => 0,
                WahSweepDirection::Down => 1,
            });
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.wah.auto.v1"
        }
        AudioOp::LfoWah(spec) => {
            p.extend_from_slice(&spec.min_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.max_frequency_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.q.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.phase_cycles.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.wah.lfo.v1"
        }
        AudioOp::Reverb(spec) => {
            p.extend_from_slice(&spec.room_size.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.reverb.freeverb.v1"
        }
        AudioOp::FdnReverb(spec) => {
            p.extend_from_slice(&spec.decay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.size.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.fdn-reverb.hadamard8.v1"
        }
        AudioOp::StereoFdnReverb(spec) => {
            p.extend_from_slice(&spec.decay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.size.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.width.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.predelay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.stereo-fdn-reverb.hadamard8-mid-side.v1"
        }
        AudioOp::StereoFdnReverbEarlyReflections(spec) => {
            let reverb = spec.reverb;
            p.extend_from_slice(&reverb.decay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&reverb.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&reverb.size.to_bits().to_le_bytes());
            p.extend_from_slice(&reverb.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&reverb.width.to_bits().to_le_bytes());
            p.extend_from_slice(&reverb.predelay_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&reverb.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&spec.early_reflections_mix.to_bits().to_le_bytes());
            "dsp.stereo-fdn-reverb.hadamard8-mid-side.early-taps.v1"
        }
        AudioOp::ReverseReverb(spec) => {
            p.extend_from_slice(&spec.room_size.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.damping.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.reverse-reverb.freeverb.v1"
        }
        AudioOp::ResonatorBank(spec) => {
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            p.extend_from_slice(&(spec.modes.len() as u64).to_le_bytes());
            for mode in &spec.modes {
                p.extend_from_slice(&mode.frequency_hz.to_bits().to_le_bytes());
                p.extend_from_slice(&mode.damping_rate_per_second.to_bits().to_le_bytes());
                p.extend_from_slice(&mode.amplitude.to_bits().to_le_bytes());
            }
            "dsp.resonator-bank.v1"
        }
        AudioOp::Resampler(spec) => {
            p.extend_from_slice(&spec.ratio.to_bits().to_le_bytes());
            "dsp.resampler.linear.v1"
        }
        AudioOp::PolyphaseResampler(spec) => {
            p.extend_from_slice(&spec.ratio.to_bits().to_le_bytes());
            "dsp.polyphase-resampler.sinc.v1"
        }
        AudioOp::PitchShift(spec) => {
            p.extend_from_slice(&spec.ratio.to_bits().to_le_bytes());
            p.extend_from_slice(&(spec.window_frames as u64).to_le_bytes());
            "dsp.pitch-shift.phase-vocoder.v1"
        }
        AudioOp::Granular(spec) => {
            p.extend_from_slice(&spec.grain_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.density_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.pitch_ratio.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.position_jitter_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.pitch_jitter.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.seed.to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.granular.splitmix64.v1"
        }
        AudioOp::SpectralFreeze(spec) => {
            p.extend_from_slice(&spec.freeze_at_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.fade_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&(spec.window_frames as u64).to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.spectral-freeze.stft.v1"
        }
        AudioOp::PaulStretch(spec) => {
            p.extend_from_slice(&spec.stretch.to_bits().to_le_bytes());
            p.extend_from_slice(&(spec.window_frames as u64).to_le_bytes());
            p.extend_from_slice(&spec.seed.to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.paul-stretch.v1"
        }
        AudioOp::FormantShift(spec) => {
            p.extend_from_slice(&spec.formant_ratio.to_bits().to_le_bytes());
            p.extend_from_slice(&(spec.window_frames as u64).to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.formant-shift.cepstral.v1"
        }
        AudioOp::RotarySpeaker(spec) => {
            p.extend_from_slice(&spec.horn_rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.drum_rate_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.ramp_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.crossover_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.depth_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.am_depth.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.rotary-speaker.v1"
        }
        AudioOp::Convolution(spec) => {
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            "dsp.convolution.fft.v1"
        }
        AudioOp::Vocoder(spec) => {
            p.extend_from_slice(&(spec.bands as u64).to_le_bytes());
            p.extend_from_slice(&spec.lowest_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.highest_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.q.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.envelope_seconds.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.seed.to_le_bytes());
            p.extend_from_slice(&spec.unvoiced_mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.vocoder.channel.v2"
        }
        AudioOp::Waveshaper(spec) => {
            p.push(spec.kind as u8);
            p.extend_from_slice(&spec.drive.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            "dsp.waveshaper.v1"
        }
        AudioOp::Distortion(spec) => {
            p.push(spec.kind as u8);
            p.extend_from_slice(&spec.drive.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.tone.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&(spec.oversample_factor as u64).to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.distortion.sinc-os.v1"
        }
        AudioOp::GuitarAmp(spec) => {
            p.push(spec.kind as u8);
            p.extend_from_slice(&spec.drive.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.bass_db.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mid_db.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.treble_db.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.master_db.to_bits().to_le_bytes());
            p.extend_from_slice(&(spec.oversample_factor as u64).to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.guitar-amp.v1"
        }
        AudioOp::GuitarCabinet(spec) => {
            p.extend_from_slice(&spec.low_cut_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.resonance_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.resonance_gain_db.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mid_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mid_gain_db.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.high_cut_hz.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.guitar-cabinet.biquad.v1"
        }
        AudioOp::TapeSim(spec) => {
            p.extend_from_slice(&spec.drive.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.wow_flutter_depth.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.brightness.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.hiss_level.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.mix.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.seed.to_le_bytes());
            p.extend_from_slice(&spec.sample_rate.get().to_le_bytes());
            "dsp.tape-sim.v1"
        }
        AudioOp::Sampler(spec) => {
            p.extend_from_slice(&spec.source_range.start().to_le_bytes());
            p.extend_from_slice(&spec.source_range.end().to_le_bytes());
            p.extend_from_slice(&spec.initial_position.to_bits().to_le_bytes());
            p.extend_from_slice(&spec.output_start.get().to_le_bytes());
            p.extend_from_slice(&spec.output_frames.get().to_le_bytes());
            p.extend_from_slice(&spec.source_rate.get().to_le_bytes());
            p.extend_from_slice(&spec.output_rate.get().to_le_bytes());
            p.push(match spec.interpolation {
                SamplerInterpolation::NearestNeighbor => 0,
                SamplerInterpolation::Linear => 1,
            });
            match spec.loop_mode {
                SamplerLoop::OneShot => p.push(0),
                SamplerLoop::Forward(range) => {
                    p.push(1);
                    p.extend_from_slice(&range.start().to_le_bytes());
                    p.extend_from_slice(&range.end().to_le_bytes());
                }
                SamplerLoop::PingPong(range) => {
                    p.push(2);
                    p.extend_from_slice(&range.start().to_le_bytes());
                    p.extend_from_slice(&range.end().to_le_bytes());
                }
            }
            "dsp.sampler.v1"
        }
        AudioOp::Analyze(spec) => {
            p.extend_from_slice(&spec.canonical_parameters());
            "analysis.node.v1"
        }
        AudioOp::AnalysisToControl {
            source,
            channel,
            field,
        } => {
            p.push(source.tag());
            p.extend_from_slice(&(*channel as u64).to_le_bytes());
            p.push(match field {
                AnalysisControlField::PeakLinear => 0,
                AnalysisControlField::RmsLinear => 1,
                AnalysisControlField::DcLinear => 2,
            });
            "analysis.to-control.v1"
        }
        AudioOp::PeakNormalize { target_peak } => {
            p.extend_from_slice(&target_peak.raw().to_le_bytes());
            "analysis.peak-normalize.integer.v1"
        }
    };
    (id, p)
}
#[derive(Clone)]
struct GraphNode {
    op: AudioOp,
    input_types: Vec<PortType>,
    output_types: Vec<PortType>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphError {
    DuplicateNode,
    UnknownNode,
    InvalidPort,
    InputAlreadyConnected,
    MissingInput,
    Cycle,
    RenderFailure,
    TypeMismatch,
}
#[derive(Default, Clone)]
pub struct AudioGraph {
    nodes: BTreeMap<NodeId, GraphNode>,
    edges: Vec<(NodeId, PortId, NodeId, PortId)>,
}
impl AudioGraph {
    pub fn add_node(
        &mut self,
        id: NodeId,
        op: AudioOp,
        input_ports: usize,
        output_ports: usize,
    ) -> Result<(), GraphError> {
        if self.nodes.contains_key(&id) {
            return Err(GraphError::DuplicateNode);
        }
        let output_type = match &op {
            AudioOp::ControlSource(_) | AudioOp::AnalysisToControl { .. } => PortType::Control,
            AudioOp::Analyze(spec) => PortType::Analysis(spec.output_kind()),
            AudioOp::PeakNormalize { .. } => PortType::Audio,
            _ => PortType::Audio,
        };
        let expected_inputs = match &op {
            AudioOp::Source(_)
            | AudioOp::SourceWithReproducibility(_, _)
            | AudioOp::Sine(_)
            | AudioOp::Oscillator(_)
            | AudioOp::DampedSine(_)
            | AudioOp::GaborAtom(_)
            | AudioOp::ImpulseAtom(_)
            | AudioOp::Chirplet(_)
            | AudioOp::ExpChirplet(_)
            | AudioOp::VibratoAtom(_)
            | AudioOp::KarplusStrong(_)
            | AudioOp::BowedString(_)
            | AudioOp::ModalPlate(_)
            | AudioOp::NoiseBand(_)
            | AudioOp::GlottalPulse(_)
            | AudioOp::GlottalPulseLf(_)
            | AudioOp::GlottalPulseLfRd(_)
            | AudioOp::FormantSynth(_)
            | AudioOp::HarmonicStack(_)
            | AudioOp::InharmonicAdditive(_)
            | AudioOp::ControlSource(_)
            | AudioOp::Noise { .. } => Some(0),
            AudioOp::Additive(_) => Some(1),
            AudioOp::ControlledSine(_) | AudioOp::Fm(_) | AudioOp::Pm(_) => Some(2),
            AudioOp::Sampler(_) => Some(3),
            AudioOp::Biquad(_) => Some(5),
            AudioOp::Wah(_) => Some(2),
            AudioOp::AutoWah(_) | AudioOp::LfoWah(_) => Some(1),
            AudioOp::Compressor(spec) => Some(if spec.external_sidechain { 4 } else { 3 }),
            AudioOp::Limiter(_)
            | AudioOp::Delay(_)
            | AudioOp::AudioPad { .. }
            | AudioOp::ModulatedDelay(_)
            | AudioOp::StereoChorus(_)
            | AudioOp::Tremolo(_)
            | AudioOp::AutoPan(_)
            | AudioOp::Reverb(_)
            | AudioOp::FdnReverb(_)
            | AudioOp::StereoFdnReverb(_)
            | AudioOp::StereoFdnReverbEarlyReflections(_)
            | AudioOp::ReverseReverb(_)
            | AudioOp::ResonatorBank(_)
            | AudioOp::Resampler(_)
            | AudioOp::PolyphaseResampler(_)
            | AudioOp::PitchShift(_)
            | AudioOp::Granular(_)
            | AudioOp::SpectralFreeze(_)
            | AudioOp::PaulStretch(_)
            | AudioOp::FormantShift(_)
            | AudioOp::RotarySpeaker(_)
            | AudioOp::Waveshaper(_)
            | AudioOp::Distortion(_)
            | AudioOp::GuitarAmp(_)
            | AudioOp::GuitarCabinet(_)
            | AudioOp::TapeSim(_) => Some(1),
            AudioOp::Convolution(_) | AudioOp::Vocoder(_) => Some(2),
            AudioOp::Gain(_) | AudioOp::Reverse => Some(1),
            AudioOp::ControlGain => Some(2),
            AudioOp::Analyze(_)
            | AudioOp::PeakNormalize { .. }
            | AudioOp::AnalysisToControl { .. } => Some(1),
            AudioOp::Mix { .. } => None,
        };
        if output_ports == 0
            || expected_inputs.is_some_and(|count| count != input_ports)
            || (matches!(op, AudioOp::PeakNormalize { .. }) && output_ports != 2)
        {
            return Err(GraphError::InvalidPort);
        }
        if let AudioOp::AnalysisToControl { source, field, .. } = &op {
            let supported = matches!(
                (source, field),
                (AnalysisKind::Peaks, AnalysisControlField::PeakLinear)
                    | (AnalysisKind::Levels, AnalysisControlField::PeakLinear)
                    | (AnalysisKind::Levels, AnalysisControlField::RmsLinear)
                    | (AnalysisKind::Levels, AnalysisControlField::DcLinear)
            );
            if !supported {
                return Err(GraphError::TypeMismatch);
            }
        }
        let input_types = match &op {
            AudioOp::ControlledSine(_) | AudioOp::Fm(_) | AudioOp::Pm(_) => {
                vec![PortType::Control; input_ports]
            }
            AudioOp::Additive(_) => vec![PortType::Control],
            AudioOp::ControlGain => vec![PortType::Audio, PortType::Control],
            AudioOp::Sampler(_) => vec![PortType::Audio, PortType::Control, PortType::Control],
            AudioOp::Biquad(_) => vec![
                PortType::Audio,
                PortType::Control,
                PortType::Control,
                PortType::Control,
                PortType::Control,
            ],
            AudioOp::Wah(_) => vec![PortType::Audio, PortType::Control],
            AudioOp::Compressor(spec) => {
                let mut types = vec![PortType::Audio];
                if spec.external_sidechain {
                    types.push(PortType::Audio);
                }
                types.extend([PortType::Control, PortType::Control]);
                types
            }
            AudioOp::Limiter(_)
            | AudioOp::Delay(_)
            | AudioOp::AudioPad { .. }
            | AudioOp::ModulatedDelay(_)
            | AudioOp::StereoChorus(_)
            | AudioOp::Tremolo(_)
            | AudioOp::AutoPan(_)
            | AudioOp::AutoWah(_)
            | AudioOp::LfoWah(_)
            | AudioOp::Reverb(_)
            | AudioOp::FdnReverb(_)
            | AudioOp::StereoFdnReverb(_)
            | AudioOp::StereoFdnReverbEarlyReflections(_)
            | AudioOp::ReverseReverb(_)
            | AudioOp::ResonatorBank(_)
            | AudioOp::Resampler(_)
            | AudioOp::PolyphaseResampler(_)
            | AudioOp::PitchShift(_)
            | AudioOp::Granular(_)
            | AudioOp::SpectralFreeze(_)
            | AudioOp::PaulStretch(_)
            | AudioOp::FormantShift(_)
            | AudioOp::RotarySpeaker(_)
            | AudioOp::Waveshaper(_)
            | AudioOp::Distortion(_)
            | AudioOp::GuitarAmp(_)
            | AudioOp::GuitarCabinet(_)
            | AudioOp::TapeSim(_) => {
                vec![PortType::Audio]
            }
            AudioOp::Convolution(_) | AudioOp::Vocoder(_) => vec![PortType::Audio, PortType::Audio],
            AudioOp::Analyze(_) | AudioOp::PeakNormalize { .. } => vec![PortType::Audio],
            AudioOp::AnalysisToControl { source, .. } => vec![PortType::Analysis(*source)],
            AudioOp::Gain(_) | AudioOp::Reverse | AudioOp::Mix { .. } => {
                vec![PortType::Audio; input_ports]
            }
            _ => vec![],
        };
        let output_types = if matches!(op, AudioOp::PeakNormalize { .. }) {
            vec![
                PortType::Audio,
                PortType::Analysis(AnalysisKind::PeakNormalization),
            ]
        } else {
            vec![output_type; output_ports]
        };
        self.nodes.insert(
            id,
            GraphNode {
                op,
                input_types,
                output_types,
            },
        );
        Ok(())
    }
    pub fn intrinsic_reproducibility(&self, node: NodeId) -> Result<Reproducibility, GraphError> {
        let n = self.nodes.get(&node).ok_or(GraphError::UnknownNode)?;
        Ok(match &n.op {
            AudioOp::Source(_)
            | AudioOp::Gain(_)
            | AudioOp::Reverse
            | AudioOp::Mix { .. }
            | AudioOp::AudioPad { .. }
            | AudioOp::Noise { .. } => Reproducibility::Exact,
            AudioOp::ControlGain => Reproducibility::Pure,
            AudioOp::Sampler(_) => Reproducibility::Pure,
            AudioOp::ControlSource(control) => control.reproducibility(),
            AudioOp::SourceWithReproducibility(_, r) => *r,
            AudioOp::Sine(_)
            | AudioOp::Oscillator(_)
            | AudioOp::DampedSine(_)
            | AudioOp::GaborAtom(_)
            | AudioOp::ImpulseAtom(_)
            | AudioOp::Chirplet(_)
            | AudioOp::ExpChirplet(_)
            | AudioOp::VibratoAtom(_)
            | AudioOp::KarplusStrong(_)
            | AudioOp::BowedString(_)
            | AudioOp::ModalPlate(_)
            | AudioOp::NoiseBand(_)
            | AudioOp::GlottalPulse(_)
            | AudioOp::GlottalPulseLf(_)
            | AudioOp::GlottalPulseLfRd(_)
            | AudioOp::FormantSynth(_)
            | AudioOp::HarmonicStack(_)
            | AudioOp::InharmonicAdditive(_)
            | AudioOp::Wah(_)
            | AudioOp::ControlledSine(_)
            | AudioOp::Additive(_)
            | AudioOp::Fm(_)
            | AudioOp::Pm(_) => Reproducibility::Pure,
            AudioOp::Biquad(_)
            | AudioOp::Compressor(_)
            | AudioOp::Limiter(_)
            | AudioOp::Delay(_)
            | AudioOp::ModulatedDelay(_)
            | AudioOp::StereoChorus(_)
            | AudioOp::Tremolo(_)
            | AudioOp::AutoPan(_)
            | AudioOp::AutoWah(_)
            | AudioOp::LfoWah(_)
            | AudioOp::Reverb(_)
            | AudioOp::FdnReverb(_)
            | AudioOp::StereoFdnReverb(_)
            | AudioOp::StereoFdnReverbEarlyReflections(_)
            | AudioOp::ReverseReverb(_)
            | AudioOp::ResonatorBank(_)
            | AudioOp::Resampler(_)
            | AudioOp::PolyphaseResampler(_)
            | AudioOp::PitchShift(_)
            | AudioOp::Granular(_)
            | AudioOp::SpectralFreeze(_)
            | AudioOp::PaulStretch(_)
            | AudioOp::FormantShift(_)
            | AudioOp::RotarySpeaker(_)
            | AudioOp::Convolution(_)
            | AudioOp::Vocoder(_)
            | AudioOp::Waveshaper(_)
            | AudioOp::Distortion(_)
            | AudioOp::GuitarAmp(_)
            | AudioOp::GuitarCabinet(_)
            | AudioOp::TapeSim(_) => Reproducibility::Pure,
            AudioOp::Analyze(spec) => spec.reproducibility(),
            AudioOp::AnalysisToControl { .. } => Reproducibility::Pure,
            AudioOp::PeakNormalize { .. } => Reproducibility::Exact,
        })
    }
    pub fn effective_reproducibility(
        &self,
        output: (NodeId, PortId),
    ) -> Result<Reproducibility, GraphError> {
        let node = self.nodes.get(&output.0).ok_or(GraphError::UnknownNode)?;
        if output.1 as usize >= node.output_types.len() {
            return Err(GraphError::InvalidPort);
        }
        let mut needed = BTreeSet::new();
        let mut stack = vec![output.0];
        while let Some(n) = stack.pop() {
            if needed.insert(n) {
                for &(src, _, dst, _) in &self.edges {
                    if dst == n {
                        stack.push(src)
                    }
                }
            }
        }
        let mut levels: BTreeMap<NodeId, Reproducibility> = BTreeMap::new();
        while levels.len() < needed.len() {
            let mut progress = false;
            for &n in &needed {
                if levels.contains_key(&n) {
                    continue;
                }
                let deps: Vec<_> = self
                    .edges
                    .iter()
                    .filter(|e| e.2 == n)
                    .map(|e| e.0)
                    .collect();
                if deps.iter().all(|d| levels.contains_key(d)) {
                    let mut r = self.intrinsic_reproducibility(n)?;
                    for d in deps {
                        r = r.max(levels[&d]);
                    }
                    levels.insert(n, r);
                    progress = true;
                }
            }
            if !progress {
                return Err(GraphError::Cycle);
            }
        }
        Ok(levels[&output.0])
    }
    pub fn connect(
        &mut self,
        from: NodeId,
        out: PortId,
        to: NodeId,
        input: PortId,
    ) -> Result<(), GraphError> {
        let a = self.nodes.get(&from).ok_or(GraphError::UnknownNode)?;
        let b = self.nodes.get(&to).ok_or(GraphError::UnknownNode)?;
        if out as usize >= a.output_types.len() || input as usize >= b.input_types.len() {
            return Err(GraphError::InvalidPort);
        }
        if a.output_types[out as usize] != b.input_types[input as usize] {
            return Err(GraphError::TypeMismatch);
        }
        if self.edges.iter().any(|&(_, _, n, p)| n == to && p == input) {
            return Err(GraphError::InputAlreadyConnected);
        }
        self.edges.push((from, out, to, input));
        if self.has_cycle() {
            self.edges.pop();
            return Err(GraphError::Cycle);
        }
        Ok(())
    }
    fn has_cycle(&self) -> bool {
        let mut indeg: BTreeMap<_, usize> = self.nodes.keys().map(|&n| (n, 0)).collect();
        for &(_, _, n, _) in &self.edges {
            *indeg.get_mut(&n).unwrap() += 1;
        }
        let mut q: VecDeque<_> = indeg
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(&n, _)| n)
            .collect();
        let mut seen = 0;
        while let Some(n) = q.pop_front() {
            seen += 1;
            for &(from, _, to, _) in &self.edges {
                if from == n {
                    let d = indeg.get_mut(&to).unwrap();
                    *d -= 1;
                    if *d == 0 {
                        q.push_back(to)
                    }
                }
            }
        }
        seen != self.nodes.len()
    }
    pub fn render(&self, requested: (NodeId, PortId)) -> Result<Arc<PositionedAudio>, GraphError> {
        match self.render_signal(requested, None)? {
            SignalValue::Audio(value) => Ok(value),
            _ => Err(GraphError::TypeMismatch),
        }
    }
    pub fn render_control(
        &self,
        requested: (NodeId, PortId),
    ) -> Result<Arc<ControlSignal>, GraphError> {
        match self.render_signal(requested, None)? {
            SignalValue::Control(value) => Ok(value),
            _ => Err(GraphError::TypeMismatch),
        }
    }
    pub fn render_analysis(
        &self,
        requested: (NodeId, PortId),
    ) -> Result<Arc<AnalysisData>, GraphError> {
        match self.render_signal(requested, None)? {
            SignalValue::Analysis(value) => Ok(value),
            _ => Err(GraphError::TypeMismatch),
        }
    }
    pub fn render_cached(
        &self,
        requested: (NodeId, PortId),
        rate: SampleRate,
        environment: &str,
        cache: &mut MemoryRenderCache,
    ) -> Result<Arc<PositionedAudio>, GraphError> {
        match self.render_signal(requested, Some((rate, environment, cache)))? {
            SignalValue::Audio(value) => Ok(value),
            _ => Err(GraphError::TypeMismatch),
        }
    }
    pub fn render_control_cached(
        &self,
        requested: (NodeId, PortId),
        rate: SampleRate,
        environment: &str,
        cache: &mut MemoryRenderCache,
    ) -> Result<Arc<ControlSignal>, GraphError> {
        match self.render_signal(requested, Some((rate, environment, cache)))? {
            SignalValue::Control(value) => Ok(value),
            _ => Err(GraphError::TypeMismatch),
        }
    }
    pub fn render_analysis_cached(
        &self,
        requested: (NodeId, PortId),
        rate: SampleRate,
        environment: &str,
        cache: &mut MemoryRenderCache,
    ) -> Result<Arc<AnalysisData>, GraphError> {
        match self.render_signal(requested, Some((rate, environment, cache)))? {
            SignalValue::Analysis(value) => Ok(value),
            _ => Err(GraphError::TypeMismatch),
        }
    }
    fn render_signal(
        &self,
        requested: (NodeId, PortId),
        mut caching: Option<(SampleRate, &str, &mut MemoryRenderCache)>,
    ) -> Result<SignalValue, GraphError> {
        let requested_node = self
            .nodes
            .get(&requested.0)
            .ok_or(GraphError::UnknownNode)?;
        if requested.1 as usize >= requested_node.output_types.len() {
            return Err(GraphError::InvalidPort);
        }
        let mut needed = BTreeSet::new();
        let mut stack = vec![requested.0];
        while let Some(n) = stack.pop() {
            if needed.insert(n) {
                for &(src, _, dst, _) in &self.edges {
                    if dst == n {
                        stack.push(src)
                    }
                }
            }
        }
        let mut order = Vec::new();
        let mut indeg: BTreeMap<_, usize> = needed.iter().map(|&n| (n, 0)).collect();
        for &(_, _, dst, _) in &self.edges {
            if needed.contains(&dst) {
                *indeg.get_mut(&dst).unwrap() += 1
            }
        }
        let mut q: VecDeque<_> = indeg
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(&n, _)| n)
            .collect();
        while let Some(n) = q.pop_front() {
            order.push(n);
            for &(src, _, dst, _) in &self.edges {
                if src == n && needed.contains(&dst) {
                    let d = indeg.get_mut(&dst).unwrap();
                    *d -= 1;
                    if *d == 0 {
                        q.push_back(dst)
                    }
                }
            }
        }
        // Track every connected Input edge separately. A node's output bundle
        // stays alive until all of its connected Ports have been consumed.
        let mut remaining_consumers: BTreeMap<NodeId, usize> =
            needed.iter().map(|&node| (node, 0)).collect();
        let mut consumed_sources: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for &(src, _, dst, _) in &self.edges {
            if needed.contains(&dst) {
                *remaining_consumers
                    .get_mut(&src)
                    .expect("reachable edge source is in the evaluation plan") += 1;
                consumed_sources.entry(dst).or_default().push(src);
            }
        }
        let mut values: BTreeMap<NodeId, Vec<SignalValue>> = BTreeMap::new();
        for n in order {
            let node = &self.nodes[&n];
            let mut ins = vec![None; node.input_types.len()];
            for &(src, op, dst, ip) in &self.edges {
                if dst == n {
                    ins[ip as usize] = Some(values[&src][op as usize].clone())
                }
            }
            if ins.iter().any(Option::is_none) {
                return Err(GraphError::MissingInput);
            }
            let args: Vec<_> = ins.into_iter().flatten().collect();
            for (arg, expected) in args.iter().zip(&node.input_types) {
                if signal_type(arg) != *expected {
                    return Err(GraphError::TypeMismatch);
                }
            }
            let key = caching.as_ref().map(|(rate, env, _)| {
                let rate = *rate;
                let (module, params) = op_key(&node.op, rate);
                #[cfg(feature = "render-profiling")]
                let input_hash_scope = profiling::scope("input_hash", args.len() as u64);
                let input_hashes: Vec<_> = args
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        #[cfg(test)]
                        INPUT_HASHED_SIGNAL_COUNT.with(|count| {
                            count.set(count.get().saturating_add(1));
                        });
                        match (&node.op, index, value) {
                            (AudioOp::Sampler(spec), 0, SignalValue::Audio(audio)) => {
                                functone_core::content_hash(audio.buffer(), spec.source_rate)
                            }
                            _ => signal_hash(value, rate),
                        }
                    })
                    .collect();
                #[cfg(feature = "render-profiling")]
                drop(input_hash_scope);
                #[cfg(feature = "render-profiling")]
                let render_key_scope = profiling::scope("render_key", 1);
                let key = RenderKey::new(
                    module,
                    1,
                    &params,
                    &input_hashes,
                    rate,
                    if self.intrinsic_reproducibility(n) == Ok(Reproducibility::Exact) {
                        ""
                    } else {
                        env
                    },
                    0,
                );
                #[cfg(feature = "render-profiling")]
                drop(render_key_scope);
                key
            });
            if node.output_types.is_empty() {
                return Err(GraphError::InvalidPort);
            }
            let render_node = || {
                #[cfg(feature = "render-profiling")]
                let operation_units = args
                    .iter()
                    .map(|value| match value {
                        SignalValue::Audio(audio) => (audio.buffer().frame_count() as u64)
                            .saturating_mul(audio.buffer().channel_count() as u64),
                        _ => 0,
                    })
                    .sum::<u64>();
                #[cfg(feature = "render-profiling")]
                let operation_scope =
                    profiling::scope(operation_profile_name(&node.op), operation_units);
                let result = render_node_outputs(&node.op, &args, node.output_types.len());
                #[cfg(feature = "render-profiling")]
                drop(operation_scope);
                result
            };
            let rendered = if let (Some(key), Some((_, _, cache))) = (key, caching.as_mut()) {
                cache.get_or_render_bundle(key, self.intrinsic_reproducibility(n)?, render_node)?
            } else {
                Arc::new(render_node()?)
            };
            if rendered.len() != node.output_types.len()
                || rendered
                    .iter()
                    .zip(&node.output_types)
                    .any(|(v, t)| signal_type(v) != *t)
            {
                return Err(GraphError::TypeMismatch);
            }
            values.insert(n, rendered.as_ref().clone());
            // The operation and its output validation succeeded. Its input
            // argument clones are now dead; release them before dropping the
            // evaluator's last-use references. Cache-held Arc owners are
            // intentionally unaffected.
            drop(args);
            release_consumed_outputs(
                &mut values,
                &mut remaining_consumers,
                consumed_sources
                    .get(&n)
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
                requested.0,
            );
        }
        values
            .remove(&requested.0)
            .ok_or(GraphError::RenderFailure)?
            .get(requested.1 as usize)
            .cloned()
            .ok_or(GraphError::InvalidPort)
    }
}

fn release_consumed_outputs(
    values: &mut BTreeMap<NodeId, Vec<SignalValue>>,
    remaining_consumers: &mut BTreeMap<NodeId, usize>,
    consumed_sources: &[NodeId],
    requested_root: NodeId,
) {
    for source in consumed_sources {
        let remaining = remaining_consumers
            .get_mut(source)
            .expect("reachable edge source has a consumer count");
        *remaining = remaining
            .checked_sub(1)
            .expect("each reachable input edge is consumed exactly once");
        if *remaining == 0 && *source != requested_root {
            values.remove(source);
        }
    }
}

#[cfg(feature = "render-profiling")]
fn operation_profile_name(op: &AudioOp) -> &'static str {
    match op {
        AudioOp::Source(_) | AudioOp::SourceWithReproducibility(_, _) => "operation.source",
        AudioOp::Gain(_) | AudioOp::ControlGain => "operation.gain",
        AudioOp::Mix { .. } => "operation.mix",
        AudioOp::Biquad(_) => "operation.biquad",
        AudioOp::Compressor(_) => "operation.compressor",
        AudioOp::Limiter(_) => "operation.limiter",
        AudioOp::Delay(_) => "operation.delay",
        AudioOp::ModulatedDelay(_) => "operation.modulated-delay",
        AudioOp::StereoChorus(_) => "operation.stereo-chorus",
        AudioOp::Tremolo(_) => "operation.tremolo",
        AudioOp::AutoPan(_) => "operation.auto-pan",
        AudioOp::Wah(_) => "operation.wah",
        AudioOp::AutoWah(_) => "operation.auto-wah",
        AudioOp::LfoWah(_) => "operation.lfo-wah",
        AudioOp::GuitarAmp(_) => "operation.guitar-amp",
        AudioOp::GuitarCabinet(_) => "operation.guitar-cabinet",
        AudioOp::Reverb(_) | AudioOp::FdnReverb(_) | AudioOp::ReverseReverb(_) => {
            "operation.reverb"
        }
        AudioOp::Sampler(_) => "operation.pcm_source",
        AudioOp::Analyze(_) | AudioOp::AnalysisToControl { .. } | AudioOp::PeakNormalize { .. } => {
            "operation.analysis"
        }
        AudioOp::Sine(_)
        | AudioOp::Oscillator(_)
        | AudioOp::DampedSine(_)
        | AudioOp::GaborAtom(_)
        | AudioOp::ImpulseAtom(_)
        | AudioOp::Chirplet(_)
        | AudioOp::ExpChirplet(_)
        | AudioOp::VibratoAtom(_)
        | AudioOp::KarplusStrong(_)
        | AudioOp::BowedString(_)
        | AudioOp::ModalPlate(_)
        | AudioOp::NoiseBand(_)
        | AudioOp::GlottalPulse(_)
        | AudioOp::GlottalPulseLf(_)
        | AudioOp::GlottalPulseLfRd(_)
        | AudioOp::FormantSynth(_)
        | AudioOp::HarmonicStack(_)
        | AudioOp::InharmonicAdditive(_)
        | AudioOp::ControlledSine(_)
        | AudioOp::Additive(_)
        | AudioOp::Fm(_)
        | AudioOp::Pm(_)
        | AudioOp::Noise { .. } => "operation.source_synthesis",
        AudioOp::Reverse
        | AudioOp::AudioPad { .. }
        | AudioOp::ResonatorBank(_)
        | AudioOp::Resampler(_)
        | AudioOp::PolyphaseResampler(_)
        | AudioOp::PitchShift(_)
        | AudioOp::Granular(_)
        | AudioOp::SpectralFreeze(_)
        | AudioOp::PaulStretch(_)
        | AudioOp::FormantShift(_)
        | AudioOp::RotarySpeaker(_)
        | AudioOp::Convolution(_)
        | AudioOp::Vocoder(_)
        | AudioOp::Waveshaper(_)
        | AudioOp::Distortion(_)
        | AudioOp::GuitarAmp(_)
        | AudioOp::GuitarCabinet(_)
        | AudioOp::TapeSim(_)
        | AudioOp::ControlSource(_) => "operation.other",
    }
}

fn signal_type(signal: &SignalValue) -> PortType {
    match signal {
        SignalValue::Audio(_) => PortType::Audio,
        SignalValue::Control(_) => PortType::Control,
        SignalValue::Analysis(value) => PortType::Analysis(value.kind()),
    }
}

fn signal_hash(signal: &SignalValue, rate: SampleRate) -> AudioHash {
    match signal {
        SignalValue::Audio(audio) => functone_core::positioned_hash(audio, rate),
        SignalValue::Control(control) => control.canonical_hash(),
        SignalValue::Analysis(data) => data.canonical_hash(),
    }
}

fn control_arg(args: &[SignalValue], index: usize) -> Result<&ControlSignal, GraphError> {
    match args.get(index) {
        Some(SignalValue::Control(control)) => Ok(control),
        _ => Err(GraphError::TypeMismatch),
    }
}

fn audio_arg(args: &[SignalValue], index: usize) -> Result<&PositionedAudio, GraphError> {
    match args.get(index) {
        Some(SignalValue::Audio(audio)) => Ok(audio),
        _ => Err(GraphError::TypeMismatch),
    }
}

fn render_control_node(op: &AudioOp) -> Result<ControlSignal, GraphError> {
    match op {
        AudioOp::ControlSource(control) => Ok(control.clone()),
        _ => Err(GraphError::RenderFailure),
    }
}

fn render_node_outputs(
    op: &AudioOp,
    args: &[SignalValue],
    output_count: usize,
) -> Result<Vec<SignalValue>, GraphError> {
    let values = match op {
        AudioOp::Source(value) | AudioOp::SourceWithReproducibility(value, _) => {
            vec![SignalValue::Audio(value.clone())]
        }
        AudioOp::Analyze(spec) => vec![SignalValue::Analysis(Arc::new(
            spec.render(audio_arg(args, 0)?)
                .map_err(|_| GraphError::RenderFailure)?,
        ))],
        AudioOp::AnalysisToControl { channel, field, .. } => {
            let data = match args.first() {
                Some(SignalValue::Analysis(value)) => value,
                _ => return Err(GraphError::TypeMismatch),
            };
            vec![SignalValue::Control(Arc::new(
                analysis::analysis_to_control(data, *channel, *field)
                    .map_err(|_| GraphError::RenderFailure)?,
            ))]
        }
        AudioOp::PeakNormalize { target_peak } => {
            let (audio, info) = analysis::peak_normalize(audio_arg(args, 0)?, *target_peak)
                .map_err(|_| GraphError::RenderFailure)?;
            vec![
                SignalValue::Audio(Arc::new(audio)),
                SignalValue::Analysis(Arc::new(AnalysisData::PeakNormalization(info))),
            ]
        }
        AudioOp::ControlSource(_) => vec![SignalValue::Control(Arc::new(render_control_node(op)?))],
        _ => vec![SignalValue::Audio(Arc::new(render_audio_node(op, args)?))],
    };
    if values.len() == output_count {
        Ok(values)
    } else if values.len() == 1 && output_count > 1 {
        Ok(vec![values[0].clone(); output_count])
    } else {
        Err(GraphError::InvalidPort)
    }
}

fn render_audio_node(op: &AudioOp, args: &[SignalValue]) -> Result<PositionedAudio, GraphError> {
    let positioned = |buffer: AudioBuffer, start: FramePosition| {
        PositionedAudio::new(start, buffer).ok_or(GraphError::RenderFailure)
    };
    match op {
        AudioOp::Source(value) | AudioOp::SourceWithReproducibility(value, _) => {
            Ok((**value).clone())
        }
        AudioOp::Sine(spec) => positioned(
            sine(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::Oscillator(spec) => positioned(
            oscillator(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::DampedSine(spec) => positioned(
            damped_sine(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::GaborAtom(spec) => positioned(
            gabor_atom(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::ImpulseAtom(spec) => positioned(
            impulse_atom(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::Chirplet(spec) => positioned(
            chirplet(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::ExpChirplet(spec) => positioned(
            exp_chirplet(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::VibratoAtom(spec) => positioned(
            vibrato_atom(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::KarplusStrong(spec) => positioned(
            karplus_strong(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::BowedString(spec) => positioned(
            bowed_string(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::ModalPlate(spec) => positioned(
            modal_plate(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::NoiseBand(spec) => positioned(
            noise_band(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::GlottalPulse(spec) => positioned(
            glottal_pulse(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::GlottalPulseLf(spec) => positioned(
            glottal_pulse_lf(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::GlottalPulseLfRd(spec) => positioned(
            glottal_pulse_lf_rd(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::FormantSynth(spec) => positioned(
            formant_synth(spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::HarmonicStack(spec) => positioned(
            harmonic_stack(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::InharmonicAdditive(spec) => positioned(
            inharmonic_additive(*spec).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::ControlSource(_) => Err(GraphError::TypeMismatch),
        AudioOp::ControlledSine(spec) => positioned(
            controlled_sine(control_arg(args, 0)?, control_arg(args, 1)?, *spec)
                .map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::Additive(spec) => positioned(
            additive_with_amplitude(spec, control_arg(args, 0)?)
                .map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::ControlGain => {
            let input = audio_arg(args, 0)?;
            positioned(
                control_gain(input.buffer(), input.start(), control_arg(args, 1)?)
                    .map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Fm(spec) => positioned(
            fm_with_amplitude(spec, control_arg(args, 0)?, control_arg(args, 1)?)
                .map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::Pm(spec) => positioned(
            pm_with_amplitude(spec, control_arg(args, 0)?, control_arg(args, 1)?)
                .map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::Noise { seed, frames } => positioned(
            white_noise(*seed, *frames).map_err(|_| GraphError::RenderFailure)?,
            FramePosition::new(0),
        ),
        AudioOp::Sampler(spec) => sampler(
            audio_arg(args, 0)?.buffer(),
            control_arg(args, 1)?,
            control_arg(args, 2)?,
            *spec,
        )
        .map_err(|_| GraphError::RenderFailure),
        AudioOp::Biquad(spec) => {
            let input = audio_arg(args, 0)?;
            biquad(
                input,
                control_arg(args, 1)?,
                control_arg(args, 2)?,
                control_arg(args, 3)?,
                control_arg(args, 4)?,
                *spec,
            )
            .map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::Compressor(spec) => {
            let main = audio_arg(args, 0)?;
            let (sidechain, control_index) = if spec.external_sidechain {
                (Some(audio_arg(args, 1)?), 2)
            } else {
                (None, 1)
            };
            compressor(
                main,
                sidechain,
                control_arg(args, control_index)?,
                control_arg(args, control_index + 1)?,
                *spec,
            )
            .map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::Limiter(spec) => {
            limiter(audio_arg(args, 0)?, *spec).map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::Delay(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                delay(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::AudioPad { tail_frames } => pad_audio(audio_arg(args, 0)?, *tail_frames),
        AudioOp::ModulatedDelay(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                modulated_delay(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::StereoChorus(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                stereo_chorus(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Tremolo(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                tremolo(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::AutoPan(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                auto_pan(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Wah(spec) => wah(audio_arg(args, 0)?, control_arg(args, 1)?, *spec)
            .map_err(|_| GraphError::RenderFailure),
        AudioOp::AutoWah(spec) => {
            auto_wah(audio_arg(args, 0)?, *spec).map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::LfoWah(spec) => {
            lfo_wah(audio_arg(args, 0)?, *spec).map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::Reverb(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                reverb(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::FdnReverb(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                fdn_reverb(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::StereoFdnReverb(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                stereo_fdn_reverb(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::StereoFdnReverbEarlyReflections(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                stereo_fdn_reverb_with_early_reflections(input.buffer(), *spec)
                    .map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::ReverseReverb(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                reverse_reverb(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::ResonatorBank(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                resonator_bank(input.buffer(), spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Resampler(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                resampler(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::PolyphaseResampler(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                polyphase_resampler(input.buffer(), *spec)
                    .map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::PitchShift(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                pitch_shift(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Granular(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                granular(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::SpectralFreeze(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                spectral_freeze(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::PaulStretch(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                paul_stretch(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::FormantShift(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                formant_shift(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::RotarySpeaker(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                rotary_speaker(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Convolution(spec) => {
            let signal = audio_arg(args, 0)?;
            let ir = audio_arg(args, 1)?;
            positioned(
                convolution(signal.buffer(), ir.buffer(), *spec)
                    .map_err(|_| GraphError::RenderFailure)?,
                signal.start(),
            )
        }
        AudioOp::Vocoder(spec) => {
            let modulator = audio_arg(args, 0)?;
            let carrier = audio_arg(args, 1)?;
            positioned(
                vocoder(modulator.buffer(), carrier.buffer(), *spec)
                    .map_err(|_| GraphError::RenderFailure)?,
                modulator.start(),
            )
        }
        AudioOp::Waveshaper(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                waveshaper(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Distortion(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                distortion(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::GuitarAmp(spec) => {
            let input = audio_arg(args, 0)?;
            guitar_amp(input, *spec).map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::GuitarCabinet(spec) => {
            let input = audio_arg(args, 0)?;
            guitar_cabinet(input, *spec).map_err(|_| GraphError::RenderFailure)
        }
        AudioOp::TapeSim(spec) => {
            let input = audio_arg(args, 0)?;
            positioned(
                tape_sim(input.buffer(), *spec).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Analyze(_) | AudioOp::AnalysisToControl { .. } | AudioOp::PeakNormalize { .. } => {
            Err(GraphError::TypeMismatch)
        }
        AudioOp::Gain(amount) => {
            let input = audio_arg(args, 0)?;
            positioned(
                gain(input.buffer(), *amount).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Reverse => {
            let input = audio_arg(args, 0)?;
            positioned(
                reverse(input.buffer()).map_err(|_| GraphError::RenderFailure)?,
                input.start(),
            )
        }
        AudioOp::Mix { matrix } => {
            let inputs = args
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    let input = audio_arg(args, index)?;
                    Ok((input.start(), input.buffer()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            mix_positioned_refs(&inputs, matrix).map_err(|_| GraphError::RenderFailure)
        }
    }
}

fn pad_audio(
    input: &PositionedAudio,
    tail_frames: FrameCount,
) -> Result<PositionedAudio, GraphError> {
    let input_frames =
        u64::try_from(input.buffer().frame_count()).map_err(|_| GraphError::RenderFailure)?;
    let output_frames = input_frames
        .checked_add(tail_frames.get())
        .ok_or(GraphError::RenderFailure)?;
    input
        .start()
        .checked_add(FrameCount::new(output_frames))
        .ok_or(GraphError::RenderFailure)?;
    if tail_frames.get() == 0 {
        return Ok(input.clone());
    }
    let output_len = usize::try_from(output_frames).map_err(|_| GraphError::RenderFailure)?;
    let mut channels = Vec::new();
    channels
        .try_reserve_exact(input.buffer().channel_count())
        .map_err(|_| GraphError::RenderFailure)?;
    for index in 0..input.buffer().channel_count() {
        let source = input
            .buffer()
            .channel(index)
            .ok_or(GraphError::RenderFailure)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(output_len)
            .map_err(|_| GraphError::RenderFailure)?;
        output.extend_from_slice(source);
        output.resize(output_len, Sample::SILENCE);
        channels.push(output);
    }
    let buffer = AudioBuffer::from_channels(channels).map_err(|_| GraphError::RenderFailure)?;
    let positioned =
        PositionedAudio::new(input.start(), buffer).ok_or(GraphError::RenderFailure)?;
    Ok(positioned)
}

#[derive(Clone, Copy)]
struct BiquadCoefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

fn biquad_coefficients(
    kind: BiquadKind,
    frequency: f64,
    q: f64,
    gain_db: f64,
    slope: f64,
    rate: SampleRate,
) -> Result<BiquadCoefficients, DynamicsError> {
    let nyquist = rate.get() as f64 / 2.0;
    let is_shelf = matches!(kind, BiquadKind::LowShelf | BiquadKind::HighShelf);
    let uses_gain = matches!(
        kind,
        BiquadKind::Peaking | BiquadKind::LowShelf | BiquadKind::HighShelf
    );
    if !frequency.is_finite()
        || frequency <= 0.0
        || frequency >= nyquist
        || (kind != BiquadKind::LowShelf
            && kind != BiquadKind::HighShelf
            && (!q.is_finite() || q <= 0.0))
        || (uses_gain && !gain_db.is_finite())
        || (is_shelf && !(slope.is_finite() && 0.0 < slope && slope <= 1.0))
    {
        return Err(DynamicsError::InvalidParameter);
    }
    let w0 = 2.0 * std::f64::consts::PI * frequency / rate.get() as f64;
    let (cos, sin) = (w0.cos(), w0.sin());
    let alpha = if is_shelf { 0.0 } else { sin / (2.0 * q) };
    let a = if uses_gain {
        10_f64.powf(gain_db / 40.0)
    } else {
        1.0
    };
    let (b0, b1, b2, a0, a1, a2) = match kind {
        BiquadKind::LowPass => (
            (1.0 - cos) / 2.0,
            1.0 - cos,
            (1.0 - cos) / 2.0,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        ),
        BiquadKind::HighPass => (
            (1.0 + cos) / 2.0,
            -(1.0 + cos),
            (1.0 + cos) / 2.0,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        ),
        BiquadKind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        BiquadKind::Notch => (1.0, -2.0 * cos, 1.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        BiquadKind::AllPass => (
            1.0 - alpha,
            -2.0 * cos,
            1.0 + alpha,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        ),
        BiquadKind::Peaking => (
            1.0 + alpha * a,
            -2.0 * cos,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos,
            1.0 - alpha / a,
        ),
        BiquadKind::LowShelf | BiquadKind::HighShelf => {
            let alpha_s = (sin / 2.0) * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).sqrt();
            let beta = 2.0 * a.sqrt() * alpha_s;
            if kind == BiquadKind::LowShelf {
                (
                    a * ((a + 1.0) - (a - 1.0) * cos + beta),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                    a * ((a + 1.0) - (a - 1.0) * cos - beta),
                    (a + 1.0) + (a - 1.0) * cos + beta,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                    (a + 1.0) + (a - 1.0) * cos - beta,
                )
            } else {
                (
                    a * ((a + 1.0) + (a - 1.0) * cos + beta),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                    a * ((a + 1.0) + (a - 1.0) * cos - beta),
                    (a + 1.0) - (a - 1.0) * cos + beta,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos),
                    (a + 1.0) - (a - 1.0) * cos - beta,
                )
            }
        }
    };
    if ![b0, b1, b2, a0, a1, a2].iter().all(|x| x.is_finite()) || a0 == 0.0 {
        return Err(DynamicsError::NonFinite);
    }
    let coefficients = BiquadCoefficients {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    };
    if ![
        coefficients.b0,
        coefficients.b1,
        coefficients.b2,
        coefficients.a1,
        coefficients.a2,
    ]
    .iter()
    .all(|x| x.is_finite())
    {
        return Err(DynamicsError::NonFinite);
    }
    Ok(coefficients)
}

/// Applies a per-frame RBJ cookbook biquad. Inputs are frequency (Hz), Q,
/// gain (dB), and shelf slope Controls. Irrelevant controls for a filter kind
/// are ignored; all supplied values must remain finite.
pub fn biquad(
    input: &PositionedAudio,
    frequency: &ControlSignal,
    q: &ControlSignal,
    gain_db: &ControlSignal,
    slope: &ControlSignal,
    spec: BiquadSpec,
) -> Result<PositionedAudio, DynamicsError> {
    let frames = input.buffer().frame_count();
    input
        .start()
        .checked_add(FrameCount::new(
            u64::try_from(frames).map_err(|_| DynamicsError::PositionOverflow)?,
        ))
        .ok_or(DynamicsError::PositionOverflow)?;
    let mut output = silence_buffer(input.buffer().channel_count(), frames)
        .map_err(|_| DynamicsError::Allocation)?;
    for channel_index in 0..input.buffer().channel_count() {
        let source = input
            .buffer()
            .channel(channel_index)
            .ok_or(DynamicsError::Allocation)?;
        let destination = output
            .channel_mut(channel_index)
            .ok_or(DynamicsError::Allocation)?;
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        let mut previous_parameters: Option<[u64; 4]> = None;
        let mut coefficients = None;
        for (offset, (sample, out)) in source.iter().zip(destination).enumerate() {
            let frame = input
                .start()
                .get()
                .checked_add(i64::try_from(offset).map_err(|_| DynamicsError::PositionOverflow)?)
                .ok_or(DynamicsError::PositionOverflow)?;
            let values = [
                frequency.value_at(FramePosition::new(frame)),
                q.value_at(FramePosition::new(frame)),
                gain_db.value_at(FramePosition::new(frame)),
                slope.value_at(FramePosition::new(frame)),
            ];
            if values.iter().any(|x| !x.is_finite()) {
                return Err(DynamicsError::NonFinite);
            }
            let is_shelf = matches!(spec.kind, BiquadKind::LowShelf | BiquadKind::HighShelf);
            let uses_gain = matches!(
                spec.kind,
                BiquadKind::Peaking | BiquadKind::LowShelf | BiquadKind::HighShelf
            );
            let bits = [
                values[0].to_bits(),
                if is_shelf { 0 } else { values[1].to_bits() },
                if uses_gain { values[2].to_bits() } else { 0 },
                if is_shelf { values[3].to_bits() } else { 0 },
            ];
            if previous_parameters != Some(bits) {
                coefficients = Some(biquad_coefficients(
                    spec.kind,
                    values[0],
                    values[1],
                    values[2],
                    values[3],
                    spec.sample_rate,
                )?);
                previous_parameters = Some(bits);
            }
            let c = coefficients.ok_or(DynamicsError::InvalidParameter)?;
            let x = sample.to_f64();
            let y = c.b0 * x + c.b1 * x1 + c.b2 * x2 - c.a1 * y1 - c.a2 * y2;
            if !y.is_finite() {
                return Err(DynamicsError::NonFinite);
            }
            *out = Sample::from_f64(y).ok_or(DynamicsError::NonFinite)?;
            (x2, x1, y2, y1) = (x1, x, y1, y);
        }
    }
    PositionedAudio::new(input.start(), output).ok_or(DynamicsError::PositionOverflow)
}

fn db_to_linear(db: f64) -> Result<f64, DynamicsError> {
    if !db.is_finite() {
        return Err(DynamicsError::InvalidParameter);
    }
    let value = 10_f64.powf(db / 20.0);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(DynamicsError::NonFinite)
    }
}

fn attack_release_alpha(frames: FrameCount) -> f64 {
    if frames.get() == 0 {
        0.0
    } else {
        (-1.0 / frames.get() as f64).exp()
    }
}

fn linked_peaks(
    audio: &PositionedAudio,
    output_start: i64,
    output_frames: usize,
    lookahead: FrameCount,
) -> Result<Vec<f64>, DynamicsError> {
    let detector_start = audio.start().get();
    let detector_end = detector_start
        .checked_add(
            i64::try_from(audio.buffer().frame_count())
                .map_err(|_| DynamicsError::PositionOverflow)?,
        )
        .ok_or(DynamicsError::PositionOverflow)?;
    let lookahead = i64::try_from(lookahead.get()).map_err(|_| DynamicsError::PositionOverflow)?;
    let mut peaks = Vec::new();
    peaks
        .try_reserve_exact(output_frames)
        .map_err(|_| DynamicsError::Allocation)?;
    let mut candidates: VecDeque<(i64, f64)> = VecDeque::new();
    let mut next_to_add = detector_start;
    for offset in 0..output_frames {
        let frame = output_start
            .checked_add(i64::try_from(offset).map_err(|_| DynamicsError::PositionOverflow)?)
            .ok_or(DynamicsError::PositionOverflow)?;
        let end = frame
            .checked_add(lookahead)
            .ok_or(DynamicsError::PositionOverflow)?;
        while candidates.front().is_some_and(|(at, _)| *at < frame) {
            candidates.pop_front();
        }
        next_to_add = next_to_add.max(frame).max(detector_start);
        while next_to_add < detector_end && next_to_add <= end {
            let position = FramePosition::new(next_to_add);
            let mut peak = 0.0_f64;
            for channel in 0..audio.buffer().channel_count() {
                peak = peak.max(audio.sample_or_silence(channel, position).to_f64().abs());
            }
            while candidates.back().is_some_and(|(_, value)| *value <= peak) {
                candidates.pop_back();
            }
            candidates.push_back((next_to_add, peak));
            next_to_add = next_to_add
                .checked_add(1)
                .ok_or(DynamicsError::PositionOverflow)?;
        }
        peaks.push(candidates.front().map_or(0.0, |(_, value)| *value));
    }
    Ok(peaks)
}

fn compression_gain_reduction(level_db: f64, threshold_db: f64, ratio: f64, knee: Knee) -> f64 {
    if level_db == f64::NEG_INFINITY {
        return 0.0;
    }
    match knee {
        Knee::Hard => {
            if level_db <= threshold_db {
                0.0
            } else {
                threshold_db + (level_db - threshold_db) / ratio - level_db
            }
        }
        Knee::Soft { width_db } => {
            if level_db <= threshold_db - width_db / 2.0 {
                0.0
            } else if level_db >= threshold_db + width_db / 2.0 {
                threshold_db + (level_db - threshold_db) / ratio - level_db
            } else {
                (1.0 / ratio - 1.0) * (level_db - threshold_db + width_db / 2.0).powi(2)
                    / (2.0 * width_db)
            }
        }
    }
}

/// Linked peak compressor. Optional sidechain is positioned on the same
/// absolute frame timeline; threshold and makeup Controls are dBFS/dB.
pub fn compressor(
    main: &PositionedAudio,
    sidechain: Option<&PositionedAudio>,
    threshold_dbfs: &ControlSignal,
    makeup_db: &ControlSignal,
    spec: CompressorSpec,
) -> Result<PositionedAudio, DynamicsError> {
    if !spec.ratio.is_finite() || spec.ratio < 1.0 || sidechain.is_some() != spec.external_sidechain
    {
        return Err(DynamicsError::InvalidParameter);
    }
    if let Knee::Soft { width_db } = spec.knee {
        if !width_db.is_finite() || width_db <= 0.0 {
            return Err(DynamicsError::InvalidParameter);
        }
    }
    let detector = sidechain.unwrap_or(main);
    let frames = main.buffer().frame_count();
    let mut output = silence_buffer(main.buffer().channel_count(), frames)
        .map_err(|_| DynamicsError::Allocation)?;
    let peaks = linked_peaks(detector, main.start().get(), frames, spec.lookahead)?;
    let mut gain = 1.0;
    let attack_alpha = attack_release_alpha(spec.attack);
    let release_alpha = attack_release_alpha(spec.release);
    for offset in 0..frames {
        let frame = main
            .start()
            .get()
            .checked_add(i64::try_from(offset).map_err(|_| DynamicsError::PositionOverflow)?)
            .ok_or(DynamicsError::PositionOverflow)?;
        let peak = peaks[offset];
        let level_db = if peak == 0.0 {
            f64::NEG_INFINITY
        } else {
            20.0 * peak.log10()
        };
        let threshold = threshold_dbfs.value_at(FramePosition::new(frame));
        let makeup = makeup_db.value_at(FramePosition::new(frame));
        let reduction = compression_gain_reduction(level_db, threshold, spec.ratio, spec.knee);
        let target = db_to_linear(reduction)?;
        let makeup = db_to_linear(makeup)?;
        let alpha = if target < gain {
            attack_alpha
        } else {
            release_alpha
        };
        gain = alpha * gain + (1.0 - alpha) * target;
        if !gain.is_finite() || !makeup.is_finite() {
            return Err(DynamicsError::NonFinite);
        }
        for channel in 0..main.buffer().channel_count() {
            let source = main
                .buffer()
                .channel(channel)
                .ok_or(DynamicsError::Allocation)?;
            let destination = output
                .channel_mut(channel)
                .ok_or(DynamicsError::Allocation)?;
            let value = source[offset].to_f64() * gain * makeup;
            if !value.is_finite() {
                return Err(DynamicsError::NonFinite);
            }
            destination[offset] = Sample::from_f64(value).ok_or(DynamicsError::NonFinite)?;
        }
    }
    PositionedAudio::new(main.start(), output).ok_or(DynamicsError::PositionOverflow)
}

/// Linked sample-peak limiter with forward analysis lookahead and no output
/// delay. Release is measured in frames; output receives a final ceiling guard.
pub fn limiter(
    main: &PositionedAudio,
    spec: LimiterSpec,
) -> Result<PositionedAudio, DynamicsError> {
    let ceiling = db_to_linear(spec.ceiling_dbfs)?;
    let frames = main.buffer().frame_count();
    let mut output = silence_buffer(main.buffer().channel_count(), frames)
        .map_err(|_| DynamicsError::Allocation)?;
    let peaks = linked_peaks(main, main.start().get(), frames, spec.lookahead)?;
    let mut gain = 1.0;
    let release_alpha = attack_release_alpha(spec.release);
    let ceiling_raw = ((ceiling * 268_435_456.0).floor() as i128).max(0);
    let positive_limit = ceiling_raw.min(i32::MAX as i128) as i64;
    let negative_limit = (-ceiling_raw).max(i32::MIN as i128) as i64;
    for offset in 0..frames {
        let peak = peaks[offset];
        let target = if peak == 0.0 || peak <= ceiling {
            1.0
        } else {
            ceiling / peak
        };
        if target < gain {
            gain = target;
        } else {
            gain = release_alpha * gain + (1.0 - release_alpha) * target;
        }
        for channel in 0..main.buffer().channel_count() {
            let source = main
                .buffer()
                .channel(channel)
                .ok_or(DynamicsError::Allocation)?;
            let destination = output
                .channel_mut(channel)
                .ok_or(DynamicsError::Allocation)?;
            let value = source[offset].to_f64() * gain;
            if !value.is_finite() {
                return Err(DynamicsError::NonFinite);
            }
            let raw = Sample::from_f64(value)
                .ok_or(DynamicsError::NonFinite)?
                .raw() as i64;
            destination[offset] =
                Sample::from_raw(raw.clamp(negative_limit, positive_limit) as i32);
        }
    }
    PositionedAudio::new(main.start(), output).ok_or(DynamicsError::PositionOverflow)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SineSpec {
    pub frequency_hz: f64,
    pub amplitude: Sample,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    pub phase_cycles: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlledSineSpec {
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    /// Initial oscillator phase, measured in cycles at frame zero.
    pub phase_cycles: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SinePartial {
    pub frequency_hz: f64,
    pub amplitude: Sample,
    /// Initial phase in cycles at frame zero.
    pub phase_cycles: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdditiveSpec {
    pub partials: Vec<SinePartial>,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FmSpec {
    pub carrier_hz: f64,
    /// Instantaneous frequency offset per unit of modulator value, in Hz.
    pub deviation_hz: f64,
    pub amplitude: Sample,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    pub phase_cycles: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PmSpec {
    pub carrier_hz: f64,
    /// Phase offset per unit of modulator value, in cycles.
    pub depth_cycles: f64,
    pub amplitude: Sample,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    pub phase_cycles: f64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SineError {
    InvalidFrequency,
    InvalidAmplitude,
}

fn frame_len(frames: FrameCount) -> Result<usize, ControlError> {
    usize::try_from(frames.get()).map_err(|_| ControlError::Allocation)
}

fn validate_frequency(frequency: f64, sample_rate: SampleRate) -> Result<(), ControlError> {
    if !frequency.is_finite() || frequency < 0.0 || frequency >= sample_rate.get() as f64 / 2.0 {
        Err(ControlError::InvalidFrequency)
    } else {
        Ok(())
    }
}

fn validate_phase(phase: f64) -> Result<(), ControlError> {
    if phase.is_finite() {
        Ok(())
    } else {
        Err(ControlError::InvalidPhase)
    }
}

fn amplitude_sample(amplitude: f64) -> Result<Sample, ControlError> {
    Sample::from_f64(amplitude).ok_or(ControlError::InvalidAmplitude)
}

/// Samples an in-memory source into a separately positioned output. Playback
/// rate and amplitude are evaluated at each absolute output frame. The read
/// head is read before it advances for the next output frame.
pub fn sampler(
    source: &AudioBuffer,
    playback_rate: &ControlSignal,
    amplitude: &ControlSignal,
    spec: SamplerSpec,
) -> Result<PositionedAudio, SamplerError> {
    if !spec.initial_position.is_finite() {
        return Err(SamplerError::InvalidInitialPosition);
    }
    spec.output_start
        .checked_add(spec.output_frames)
        .ok_or(SamplerError::PositionOverflow)?;
    let source_frames =
        u64::try_from(source.frame_count()).map_err(|_| SamplerError::InvalidSourceRange)?;
    if spec.source_range.end() > source_frames {
        return Err(SamplerError::InvalidSourceRange);
    }
    match spec.loop_mode {
        SamplerLoop::OneShot => {}
        SamplerLoop::Forward(range) | SamplerLoop::PingPong(range) => {
            if range.is_empty()
                || range.start() < spec.source_range.start()
                || range.end() > spec.source_range.end()
            {
                return Err(SamplerError::InvalidLoopRange);
            }
        }
    }

    let frames = usize::try_from(spec.output_frames.get()).map_err(|_| SamplerError::Allocation)?;
    let mut output =
        silence_buffer(source.channel_count(), frames).map_err(|_| SamplerError::Allocation)?;
    let mut source_position = spec.initial_position;
    let rate_scale = spec.source_rate.get() as f64 / spec.output_rate.get() as f64;
    let q28 = Sample::ONE.raw() as f64;

    for offset in 0..frames {
        let frame_offset = u64::try_from(offset).map_err(|_| SamplerError::PositionOverflow)?;
        let output_frame = spec
            .output_start
            .checked_add(FrameCount::new(frame_offset))
            .ok_or(SamplerError::PositionOverflow)?;
        let rate = playback_rate.value_at(output_frame);
        let level = amplitude.value_at(output_frame);
        if !rate.is_finite() {
            return Err(SamplerError::InvalidPlaybackRate);
        }
        if !level.is_finite() {
            return Err(SamplerError::InvalidAmplitude);
        }
        let read_position = map_loop_position(source_position, spec.loop_mode);

        for channel_index in 0..source.channel_count() {
            let input = source
                .channel(channel_index)
                .ok_or(SamplerError::InvalidSourceRange)?;
            let destination = output
                .channel_mut(channel_index)
                .ok_or(SamplerError::Allocation)?;
            let raw = match spec.interpolation {
                SamplerInterpolation::NearestNeighbor => {
                    read_nearest(input, read_position, spec.source_range, spec.loop_mode)
                }
                SamplerInterpolation::Linear => {
                    read_linear(input, read_position, spec.source_range, spec.loop_mode)
                }
            };
            destination[offset] =
                Sample::from_f64((raw / q28) * level).ok_or(SamplerError::InvalidAmplitude)?;
        }

        if offset + 1 < frames {
            let step = rate * rate_scale;
            if !step.is_finite() {
                return Err(SamplerError::InvalidPlaybackRate);
            }
            source_position += step;
            if !source_position.is_finite() {
                return Err(SamplerError::PositionOverflow);
            }
        }
    }

    PositionedAudio::new(spec.output_start, output).ok_or(SamplerError::PositionOverflow)
}

fn map_loop_position(position: f64, mode: SamplerLoop) -> f64 {
    match mode {
        SamplerLoop::OneShot => position,
        SamplerLoop::Forward(range) => {
            range.start() as f64 + (position - range.start() as f64).rem_euclid(range.len() as f64)
        }
        SamplerLoop::PingPong(range) => {
            if range.len() == 1 {
                return range.start() as f64;
            }
            let endpoint = (range.len() - 1) as f64;
            let period = endpoint * 2.0;
            let phase = (position - range.start() as f64).rem_euclid(period);
            range.start() as f64
                + if phase <= endpoint {
                    phase
                } else {
                    period - phase
                }
        }
    }
}

fn read_nearest(
    channel: &[Sample],
    position: f64,
    source_range: SamplerRange,
    mode: SamplerLoop,
) -> f64 {
    let lower = position.floor();
    let fraction = position - lower;
    let rounded = if fraction < 0.5 {
        lower
    } else if fraction > 0.5 {
        lower + 1.0
    } else if (lower as i128) & 1 == 0 {
        lower
    } else {
        lower + 1.0
    };
    let rounded = match mode {
        SamplerLoop::Forward(range) if rounded >= range.end() as f64 => range.start() as f64,
        _ => rounded,
    };
    read_tap(channel, rounded, source_range, mode) as f64
}

fn read_linear(
    channel: &[Sample],
    position: f64,
    source_range: SamplerRange,
    mode: SamplerLoop,
) -> f64 {
    let left = position.floor();
    let fraction = position - left;
    let mut right = left + 1.0;
    if let SamplerLoop::Forward(range) = mode {
        if right >= range.end() as f64 {
            right = range.start() as f64;
        }
    }
    let a = read_tap(channel, left, source_range, mode) as f64;
    let b = read_tap(channel, right, source_range, mode) as f64;
    a + (b - a) * fraction
}

fn read_tap(channel: &[Sample], index: f64, source_range: SamplerRange, mode: SamplerLoop) -> i32 {
    if !index.is_finite() || index < 0.0 || index.fract() != 0.0 {
        return 0;
    }
    let Ok(index) = usize::try_from(index as u64) else {
        return 0;
    };
    let local = index as u64;
    let in_range = local >= source_range.start() && local < source_range.end();
    let in_loop = match mode {
        SamplerLoop::OneShot => true,
        SamplerLoop::Forward(range) | SamplerLoop::PingPong(range) => {
            local >= range.start() && local < range.end()
        }
    };
    if in_range && in_loop {
        channel.get(index).map_or(0, |sample| sample.raw())
    } else {
        0
    }
}

fn mono_buffer(frames: usize) -> Result<AudioBuffer, ControlError> {
    silence_buffer(1, frames)
}

fn silence_buffer(channels: usize, frames: usize) -> Result<AudioBuffer, ControlError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(channels)
        .map_err(|_| ControlError::Allocation)?;
    for _ in 0..channels {
        let mut channel = Vec::new();
        channel
            .try_reserve_exact(frames)
            .map_err(|_| ControlError::Allocation)?;
        channel.resize(frames, Sample::SILENCE);
        output.push(channel);
    }
    AudioBuffer::from_channels(output).map_err(|_| ControlError::Allocation)
}

/// Sine with per-frame frequency (Hz) and amplitude controls. Control values
/// are read at the corresponding absolute output frame starting at frame zero.
/// Phase is in cycles and advances after each sample using that frame's
/// instantaneous frequency.
pub fn controlled_sine(
    frequency: &ControlSignal,
    amplitude: &ControlSignal,
    spec: ControlledSineSpec,
) -> Result<AudioBuffer, ControlError> {
    validate_phase(spec.phase_cycles)?;
    let mut output = mono_buffer(frame_len(spec.frames)?)?;
    let channel = output.channel_mut(0).ok_or(ControlError::Allocation)?;
    let mut phase = spec.phase_cycles.rem_euclid(1.0);
    let rate = spec.sample_rate.get() as f64;
    for (index, sample) in channel.iter_mut().enumerate() {
        let position =
            FramePosition::new(i64::try_from(index).map_err(|_| ControlError::PositionOverflow)?);
        let hz = frequency.value_at(position);
        validate_frequency(hz, spec.sample_rate)?;
        let level = amplitude.value_at(position);
        if !level.is_finite() {
            return Err(ControlError::InvalidAmplitude);
        }
        *sample = amplitude_sample(level * (core::f64::consts::TAU * phase).sin())?;
        phase = (phase + hz / rate).rem_euclid(1.0);
    }
    Ok(output)
}

/// Adds arbitrary sine partials without normalization, summing in f64 and
/// quantizing/saturating once at each output sample.
pub fn additive(spec: &AdditiveSpec) -> Result<AudioBuffer, ControlError> {
    additive_with_amplitude(spec, &ControlSignal::constant(1.0).expect("finite unity"))
}

/// Additive synthesis with a sampled output amplitude control.
pub fn additive_with_amplitude(
    spec: &AdditiveSpec,
    amplitude: &ControlSignal,
) -> Result<AudioBuffer, ControlError> {
    for partial in &spec.partials {
        validate_frequency(partial.frequency_hz, spec.sample_rate)?;
        validate_phase(partial.phase_cycles)?;
    }
    let mut output = mono_buffer(frame_len(spec.frames)?)?;
    let rate = spec.sample_rate.get() as f64;
    for (index, sample) in output
        .channel_mut(0)
        .ok_or(ControlError::Allocation)?
        .iter_mut()
        .enumerate()
    {
        let mut sum = 0.0_f64;
        for partial in &spec.partials {
            let phase = (partial.phase_cycles.rem_euclid(1.0)
                + partial.frequency_hz * index as f64 / rate)
                .rem_euclid(1.0);
            sum += partial.amplitude.to_f64() * (core::f64::consts::TAU * phase).sin();
        }
        let frame =
            FramePosition::new(i64::try_from(index).map_err(|_| ControlError::PositionOverflow)?);
        let level = amplitude.value_at(frame);
        if !level.is_finite() {
            return Err(ControlError::InvalidAmplitude);
        }
        *sample = amplitude_sample(sum * level)?;
    }
    Ok(output)
}

/// Frequency modulation: `carrier_hz + deviation_hz * modulator(frame)` is
/// integrated into phase each frame. The modulator is dimensionless.
pub fn fm(spec: &FmSpec, modulator: &ControlSignal) -> Result<AudioBuffer, ControlError> {
    fm_with_amplitude(
        spec,
        modulator,
        &ControlSignal::constant(1.0).expect("finite unity"),
    )
}

/// FM with an independently sampled amplitude control, suitable for a
/// connected envelope or sample-rate modulation signal.
pub fn fm_with_amplitude(
    spec: &FmSpec,
    modulator: &ControlSignal,
    amplitude: &ControlSignal,
) -> Result<AudioBuffer, ControlError> {
    validate_phase(spec.phase_cycles)?;
    if !spec.carrier_hz.is_finite() || !spec.deviation_hz.is_finite() {
        return Err(ControlError::InvalidFrequency);
    }
    let mut output = mono_buffer(frame_len(spec.frames)?)?;
    let mut phase = spec.phase_cycles.rem_euclid(1.0);
    let rate = spec.sample_rate.get() as f64;
    for (index, sample) in output
        .channel_mut(0)
        .ok_or(ControlError::Allocation)?
        .iter_mut()
        .enumerate()
    {
        let frame =
            FramePosition::new(i64::try_from(index).map_err(|_| ControlError::PositionOverflow)?);
        let modulation = modulator.value_at(frame);
        let hz = spec.carrier_hz + spec.deviation_hz * modulation;
        validate_frequency(hz, spec.sample_rate)?;
        let level = spec.amplitude.to_f64() * amplitude.value_at(frame);
        if !level.is_finite() {
            return Err(ControlError::InvalidAmplitude);
        }
        *sample = amplitude_sample(level * (core::f64::consts::TAU * phase).sin())?;
        phase = (phase + hz / rate).rem_euclid(1.0);
    }
    Ok(output)
}

/// Phase modulation: adds `depth_cycles * modulator(frame)` to carrier phase.
/// The unmodulated carrier phase advances at constant `carrier_hz`.
pub fn pm(spec: &PmSpec, modulator: &ControlSignal) -> Result<AudioBuffer, ControlError> {
    pm_with_amplitude(
        spec,
        modulator,
        &ControlSignal::constant(1.0).expect("finite unity"),
    )
}

/// PM with an independently sampled amplitude control.
pub fn pm_with_amplitude(
    spec: &PmSpec,
    modulator: &ControlSignal,
    amplitude: &ControlSignal,
) -> Result<AudioBuffer, ControlError> {
    validate_frequency(spec.carrier_hz, spec.sample_rate)?;
    validate_phase(spec.phase_cycles)?;
    if !spec.depth_cycles.is_finite() {
        return Err(ControlError::InvalidPhase);
    }
    let mut output = mono_buffer(frame_len(spec.frames)?)?;
    let mut phase = spec.phase_cycles.rem_euclid(1.0);
    let rate = spec.sample_rate.get() as f64;
    for (index, sample) in output
        .channel_mut(0)
        .ok_or(ControlError::Allocation)?
        .iter_mut()
        .enumerate()
    {
        let frame =
            FramePosition::new(i64::try_from(index).map_err(|_| ControlError::PositionOverflow)?);
        let modulation = modulator.value_at(frame);
        let shifted_phase = phase + spec.depth_cycles * modulation;
        if !shifted_phase.is_finite() {
            return Err(ControlError::InvalidPhase);
        }
        let level = spec.amplitude.to_f64() * amplitude.value_at(frame);
        if !level.is_finite() {
            return Err(ControlError::InvalidAmplitude);
        }
        *sample = amplitude_sample(level * (core::f64::consts::TAU * shifted_phase).sin())?;
        phase = (phase + spec.carrier_hz / rate).rem_euclid(1.0);
    }
    Ok(output)
}

/// Deterministic mono white noise. SplitMix64 is seeded explicitly; each
/// output sample is the upper 32 bits of the next word interpreted as i32.
pub fn white_noise(seed: u64, frames: FrameCount) -> Result<AudioBuffer, ControlError> {
    let mut output = mono_buffer(frame_len(frames)?)?;
    let mut state = seed;
    for sample in output
        .channel_mut(0)
        .ok_or(ControlError::Allocation)?
        .iter_mut()
    {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut word = state;
        word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        word ^= word >> 31;
        *sample = Sample::from_raw((word >> 32) as u32 as i32);
    }
    Ok(output)
}

/// Generates one mono sine buffer. Floating point evaluation is classified Pure.
pub fn sine(spec: SineSpec) -> Result<AudioBuffer, SineError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite()
        || spec.frequency_hz < 0.0
        || spec.frequency_hz >= rate / 2.0
        || !spec.phase_cycles.is_finite()
    {
        return Err(SineError::InvalidFrequency);
    }
    let frames = usize::try_from(spec.frames.get()).map_err(|_| SineError::InvalidAmplitude)?;
    let mut out = AudioBuffer::silence(1, frames).map_err(|_| SineError::InvalidAmplitude)?;
    let channel = out.channel_mut(0).expect("one channel was constructed");
    for (n, sample) in channel.iter_mut().enumerate() {
        let phase =
            core::f64::consts::TAU * (spec.phase_cycles + spec.frequency_hz * n as f64 / rate);
        *sample = Sample::from_f64(spec.amplitude.to_f64() * phase.sin())
            .ok_or(SineError::InvalidAmplitude)?;
    }
    Ok(out)
}

/// Applies one Q4.28 gain per sample. Each output sample is quantized once
/// using the core's ties-to-even and saturation rules.
pub fn gain(input: &AudioBuffer, amount: Sample) -> Result<AudioBuffer, SineError> {
    let mut output = AudioBuffer::silence(input.channel_count(), input.frame_count())
        .map_err(|_| SineError::InvalidAmplitude)?;
    for channel_index in 0..input.channel_count() {
        let src = input
            .channel(channel_index)
            .ok_or(SineError::InvalidAmplitude)?;
        let dst = output
            .channel_mut(channel_index)
            .ok_or(SineError::InvalidAmplitude)?;
        for (out, sample) in dst.iter_mut().zip(src) {
            *out = amount.saturating_mul(*sample);
        }
    }
    Ok(output)
}

/// Applies a per-frame scalar control to every channel. This is an explicit
/// Audio × Control operation; it quantizes once per output sample and keeps
/// the input shape unchanged.
pub fn control_gain(
    input: &AudioBuffer,
    start: FramePosition,
    amount: &ControlSignal,
) -> Result<AudioBuffer, ControlError> {
    let mut output = silence_buffer(input.channel_count(), input.frame_count())?;
    for channel_index in 0..input.channel_count() {
        let source = input
            .channel(channel_index)
            .ok_or(ControlError::Allocation)?;
        let destination = output
            .channel_mut(channel_index)
            .ok_or(ControlError::Allocation)?;
        for (offset, (out, sample)) in destination.iter_mut().zip(source).enumerate() {
            let frame = start
                .get()
                .checked_add(i64::try_from(offset).map_err(|_| ControlError::PositionOverflow)?)
                .ok_or(ControlError::PositionOverflow)?;
            let level = amount.value_at(FramePosition::new(frame));
            if !level.is_finite() {
                return Err(ControlError::InvalidAmplitude);
            }
            *out = amplitude_sample(sample.to_f64() * level)?;
        }
    }
    Ok(output)
}

/// Reverses frame order independently in every channel.
pub fn reverse(input: &AudioBuffer) -> Result<AudioBuffer, SineError> {
    let channels = (0..input.channel_count())
        .map(|i| {
            input
                .channel(i)
                .map(|channel| channel.iter().rev().copied().collect())
                .ok_or(SineError::InvalidAmplitude)
        })
        .collect::<Result<Vec<Vec<Sample>>, _>>()?;
    AudioBuffer::from_channels(channels).map_err(|_| SineError::InvalidAmplitude)
}

/// Applies a row-major output-channel × flattened-input-channel Q4.28 matrix.
/// Columns are ordered by input slice, then by channel. Empty inputs are
/// ignored when selecting the output range; all-empty inputs yield empty audio
/// at frame zero.
pub fn mix(
    inputs: &[PositionedAudio],
    matrix: &[Vec<Sample>],
) -> Result<PositionedAudio, SineError> {
    let columns = inputs.iter().try_fold(0_usize, |sum, input| {
        sum.checked_add(input.buffer().channel_count())
            .ok_or(SineError::InvalidAmplitude)
    })?;
    if matrix.is_empty() || matrix.iter().any(|row| row.len() != columns) {
        return Err(SineError::InvalidAmplitude);
    }
    let nonempty: Vec<_> = inputs
        .iter()
        .filter(|x| x.buffer().frame_count() != 0)
        .collect();
    let start = nonempty.iter().map(|x| x.start().get()).min().unwrap_or(0);
    let end = nonempty
        .iter()
        .map(|x| {
            x.start()
                .checked_add(FrameCount::new(x.buffer().frame_count() as u64))
                .map(|p| p.get())
                .unwrap_or(i64::MAX)
        })
        .max()
        .unwrap_or(start);
    let frames =
        u64::try_from(end as i128 - start as i128).map_err(|_| SineError::InvalidAmplitude)?;
    mix_in_range(
        inputs,
        matrix,
        FramePosition::new(start),
        FrameCount::new(frames),
    )
}

/// Mixes positioned buffers by borrowing their planar payloads. This mirrors
/// [`mix`] so Runtime Graph Mix does not need to deep-clone each input first.
fn mix_positioned_refs(
    inputs: &[(FramePosition, &AudioBuffer)],
    matrix: &[Vec<Sample>],
) -> Result<PositionedAudio, SineError> {
    let columns = inputs.iter().try_fold(0_usize, |sum, (_, buffer)| {
        sum.checked_add(buffer.channel_count())
            .ok_or(SineError::InvalidAmplitude)
    })?;
    if matrix.is_empty() || matrix.iter().any(|row| row.len() != columns) {
        return Err(SineError::InvalidAmplitude);
    }

    let bounds: Option<(i64, i64)> = inputs
        .iter()
        .filter(|(_, buffer)| buffer.frame_count() != 0)
        .fold(None, |bounds, (input_start, buffer)| {
            let input_end = input_start
                .checked_add(FrameCount::new(buffer.frame_count() as u64))
                .map(|position| position.get())
                .unwrap_or(i64::MAX);
            Some(match bounds {
                Some((start, end)) => (start.min(input_start.get()), end.max(input_end)),
                None => (input_start.get(), input_end),
            })
        });
    let (start, end) = bounds.unwrap_or((0, 0));
    let frames =
        u64::try_from(end as i128 - start as i128).map_err(|_| SineError::InvalidAmplitude)?;
    mix_in_range_refs(
        inputs,
        matrix,
        FramePosition::new(start),
        FrameCount::new(frames),
    )
}

/// Mix the inputs into an explicit half-open frame range. Audio outside the
/// requested range is discarded; input samples inside it retain the same
/// accumulation, Q4.28 rounding, and saturation contract as [`mix`].
pub fn mix_in_range(
    inputs: &[PositionedAudio],
    matrix: &[Vec<Sample>],
    start: FramePosition,
    frame_count: FrameCount,
) -> Result<PositionedAudio, SineError> {
    mix_in_range_iter(
        inputs.iter().map(|input| (input.start(), input.buffer())),
        matrix,
        start,
        frame_count,
    )
}

/// Mixes borrowed planar buffers with independent frame positions.
///
/// This is the allocation-free counterpart used when immutable source buffers
/// are shared by `Arc`; accumulation order and Q4.28 conversion are identical
/// to [`mix_in_range`].
pub fn mix_in_range_refs(
    inputs: &[(FramePosition, &AudioBuffer)],
    matrix: &[Vec<Sample>],
    start: FramePosition,
    frame_count: FrameCount,
) -> Result<PositionedAudio, SineError> {
    mix_in_range_iter(inputs.iter().copied(), matrix, start, frame_count)
}

fn mix_in_range_iter<'a>(
    inputs: impl Iterator<Item = (FramePosition, &'a AudioBuffer)> + Clone,
    matrix: &[Vec<Sample>],
    start: FramePosition,
    frame_count: FrameCount,
) -> Result<PositionedAudio, SineError> {
    let columns = inputs.clone().try_fold(0_usize, |sum, (_, buffer)| {
        sum.checked_add(buffer.channel_count())
            .ok_or(SineError::InvalidAmplitude)
    })?;
    if matrix.is_empty() || matrix.iter().any(|row| row.len() != columns) {
        return Err(SineError::InvalidAmplitude);
    }
    start
        .checked_add(frame_count)
        .ok_or(SineError::InvalidAmplitude)?;
    let start_frame = start.get();
    let frames = usize::try_from(frame_count.get()).map_err(|_| SineError::InvalidAmplitude)?;
    let mut output =
        AudioBuffer::silence(matrix.len(), frames).map_err(|_| SineError::InvalidAmplitude)?;

    // Accumulate in bounded blocks. The previous frame-major implementation
    // scanned every input for every frame in the union range, even when an
    // input occupied only a short note. This keeps the same i128 sum and
    // input/channel addition order while visiting only overlapping frames.
    const MIX_BLOCK_FRAMES: usize = 2048;
    for block_start in (0..frames).step_by(MIX_BLOCK_FRAMES) {
        let block_end = block_start.saturating_add(MIX_BLOCK_FRAMES).min(frames);
        let block_len = block_end - block_start;
        let mut accumulators = vec![vec![0_i128; block_len]; matrix.len()];
        let block_absolute_start = (start_frame as i128)
            .checked_add(block_start as i128)
            .ok_or(SineError::InvalidAmplitude)?;
        let block_absolute_end = block_absolute_start
            .checked_add(block_len as i128)
            .ok_or(SineError::InvalidAmplitude)?;
        let mut column = 0_usize;
        for (input_position, input_buffer) in inputs.clone() {
            let input_start = input_position.get() as i128;
            let input_end = input_start
                .checked_add(input_buffer.frame_count() as i128)
                .ok_or(SineError::InvalidAmplitude)?;
            let overlap_start = input_start.max(block_absolute_start);
            let overlap_end = input_end.min(block_absolute_end);
            let has_overlap = overlap_start < overlap_end;
            let source_offset = usize::try_from(overlap_start - input_start)
                .map_err(|_| SineError::InvalidAmplitude)?;
            let target_offset = usize::try_from(overlap_start - block_absolute_start)
                .map_err(|_| SineError::InvalidAmplitude)?;
            let overlap_len = if has_overlap {
                usize::try_from(overlap_end - overlap_start)
                    .map_err(|_| SineError::InvalidAmplitude)?
            } else {
                0
            };
            for channel in 0..input_buffer.channel_count() {
                let source = input_buffer
                    .channel(channel)
                    .ok_or(SineError::InvalidAmplitude)?;
                if has_overlap {
                    for row in 0..matrix.len() {
                        let coefficient = matrix[row][column].raw() as i128;
                        let accumulator =
                            &mut accumulators[row][target_offset..target_offset + overlap_len];
                        for (slot, sample) in accumulator
                            .iter_mut()
                            .zip(&source[source_offset..source_offset + overlap_len])
                        {
                            *slot += sample.raw() as i128 * coefficient;
                        }
                    }
                }
                column += 1;
            }
        }
        for (row, accumulator) in accumulators.iter().enumerate() {
            let destination = output.channel_mut(row).ok_or(SineError::InvalidAmplitude)?;
            for (index, sum) in accumulator.iter().enumerate() {
                destination[block_start + index] = Sample::from_q56_accumulator(*sum);
            }
        }
    }
    PositionedAudio::new(start, output).ok_or(SineError::InvalidAmplitude)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_metadata_is_available() {
        assert_eq!(env!("CARGO_PKG_NAME"), "functone-dsp");
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
    }

    fn sampler_spec(
        source_range: SamplerRange,
        initial_position: f64,
        output_start: i64,
        output_frames: u64,
        interpolation: SamplerInterpolation,
        loop_mode: SamplerLoop,
    ) -> SamplerSpec {
        SamplerSpec {
            source_range,
            initial_position,
            output_start: FramePosition::new(output_start),
            output_frames: FrameCount::new(output_frames),
            source_rate: SampleRate::new(48_000).unwrap(),
            output_rate: SampleRate::new(48_000).unwrap(),
            interpolation,
            loop_mode,
        }
    }

    fn raw_source(channels: Vec<Vec<i32>>) -> AudioBuffer {
        AudioBuffer::from_channels(
            channels
                .into_iter()
                .map(|channel| channel.into_iter().map(Sample::from_raw).collect())
                .collect(),
        )
        .unwrap()
    }

    fn constant(value: f64) -> ControlSignal {
        ControlSignal::constant(value).unwrap()
    }

    #[test]
    fn sampler_nearest_equal_rate_preserves_pcm_and_separates_positions() {
        let source = raw_source(vec![vec![11, 22, 33], vec![-11, -22, -33]]);
        let source = PositionedAudio::new(FramePosition::new(950), source).unwrap();
        let mut spec = sampler_spec(
            SamplerRange::new(0, 3).unwrap(),
            0.0,
            -7,
            3,
            SamplerInterpolation::NearestNeighbor,
            SamplerLoop::OneShot,
        );
        spec.source_rate = SampleRate::new(48_000).unwrap();
        spec.output_rate = SampleRate::new(48_000).unwrap();
        let output = sampler(source.buffer(), &constant(1.0), &constant(1.0), spec).unwrap();
        assert_eq!(output.start(), FramePosition::new(-7));
        assert_eq!(output.buffer().channel_count(), 2);
        assert_eq!(
            output.buffer().channel(0).unwrap(),
            source.buffer().channel(0).unwrap()
        );
        assert_eq!(
            output.buffer().channel(1).unwrap(),
            source.buffer().channel(1).unwrap()
        );
    }

    #[test]
    fn sampler_rate_control_is_continuous_and_can_hold_or_reverse() {
        let source = raw_source(vec![(0..8).map(|value| value * 100).collect()]);
        let rate =
            ControlSignal::samples(FramePosition::new(-2), vec![1.0, 2.0, 0.0, -1.0]).unwrap();
        let output = sampler(
            &source,
            &rate,
            &constant(1.0),
            sampler_spec(
                SamplerRange::new(0, 8).unwrap(),
                0.0,
                -2,
                4,
                SamplerInterpolation::NearestNeighbor,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(
            output.buffer().channel(0).unwrap(),
            &[0, 100, 300, 300].map(Sample::from_raw)
        );
    }

    #[test]
    fn sampler_linear_interpolation_and_amplitude_quantize_once() {
        let source = raw_source(vec![vec![0, 100, 200]]);
        let output = sampler(
            &source,
            &constant(0.5),
            &constant(0.5),
            sampler_spec(
                SamplerRange::new(0, 3).unwrap(),
                0.0,
                0,
                3,
                SamplerInterpolation::Linear,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(
            output.buffer().channel(0).unwrap(),
            &[0, 25, 50].map(Sample::from_raw)
        );
        let edge = sampler(
            &source,
            &constant(1.0),
            &constant(1.0),
            sampler_spec(
                SamplerRange::new(0, 3).unwrap(),
                2.5,
                0,
                1,
                SamplerInterpolation::Linear,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(edge.buffer().channel(0).unwrap(), &[Sample::from_raw(100)]);

        let source = raw_source(vec![vec![100; 3]]);
        let time_varying_amplitude =
            ControlSignal::samples(FramePosition::new(4), vec![0.0, 0.5, 1.0]).unwrap();
        let controlled = sampler(
            &source,
            &constant(0.0),
            &time_varying_amplitude,
            sampler_spec(
                SamplerRange::new(0, 3).unwrap(),
                0.0,
                4,
                3,
                SamplerInterpolation::NearestNeighbor,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(
            controlled.buffer().channel(0).unwrap(),
            &[0, 50, 100].map(Sample::from_raw)
        );
    }

    #[test]
    fn sampler_nearest_neighbor_uses_ties_to_even_and_forward_loop_wraps_linear_tap() {
        let source = raw_source(vec![vec![10, 20, 30, 40]]);
        for (position, expected) in [(0.5, 10), (1.5, 30), (2.5, 30)] {
            let output = sampler(
                &source,
                &constant(0.0),
                &constant(1.0),
                sampler_spec(
                    SamplerRange::new(0, 4).unwrap(),
                    position,
                    0,
                    1,
                    SamplerInterpolation::NearestNeighbor,
                    SamplerLoop::OneShot,
                ),
            )
            .unwrap();
            assert_eq!(
                output.buffer().channel(0).unwrap(),
                &[Sample::from_raw(expected)]
            );
        }
        let edge = sampler(
            &source,
            &constant(0.0),
            &constant(1.0),
            sampler_spec(
                SamplerRange::new(0, 4).unwrap(),
                2.5,
                0,
                1,
                SamplerInterpolation::Linear,
                SamplerLoop::Forward(SamplerRange::new(1, 3).unwrap()),
            ),
        )
        .unwrap();
        assert_eq!(edge.buffer().channel(0).unwrap(), &[Sample::from_raw(25)]);
    }

    #[test]
    fn sampler_forward_and_ping_pong_loops_define_endpoints() {
        let source = raw_source(vec![vec![10, 20, 30, 40]]);
        let range = SamplerRange::new(0, 3).unwrap();
        let render = |mode, start, speed| {
            sampler(
                &source,
                &constant(speed),
                &constant(1.0),
                sampler_spec(
                    SamplerRange::new(0, 4).unwrap(),
                    start,
                    0,
                    7,
                    SamplerInterpolation::NearestNeighbor,
                    mode,
                ),
            )
            .unwrap()
        };
        let forward = render(SamplerLoop::Forward(range), 0.0, 1.0);
        assert_eq!(
            forward.buffer().channel(0).unwrap(),
            &[10, 20, 30, 10, 20, 30, 10].map(Sample::from_raw)
        );
        let reverse = render(SamplerLoop::Forward(range), 2.0, -1.0);
        assert_eq!(
            reverse.buffer().channel(0).unwrap(),
            &[30, 20, 10, 30, 20, 10, 30].map(Sample::from_raw)
        );
        let ping_pong = render(SamplerLoop::PingPong(range), 0.0, 1.0);
        assert_eq!(
            ping_pong.buffer().channel(0).unwrap(),
            &[10, 20, 30, 20, 10, 20, 30].map(Sample::from_raw)
        );
        let large_step = sampler(
            &source,
            &constant(5.0),
            &constant(1.0),
            sampler_spec(
                SamplerRange::new(0, 4).unwrap(),
                0.0,
                0,
                3,
                SamplerInterpolation::NearestNeighbor,
                SamplerLoop::Forward(range),
            ),
        )
        .unwrap();
        assert_eq!(
            large_step.buffer().channel(0).unwrap(),
            &[10, 30, 20].map(Sample::from_raw)
        );
    }

    #[test]
    fn sampler_single_frame_loop_holds_and_invalid_shapes_are_rejected() {
        let source = raw_source(vec![vec![10, 20, 30]]);
        let one = SamplerRange::new(1, 2).unwrap();
        for mode in [SamplerLoop::Forward(one), SamplerLoop::PingPong(one)] {
            let output = sampler(
                &source,
                &constant(-100.0),
                &constant(1.0),
                sampler_spec(
                    SamplerRange::new(0, 3).unwrap(),
                    -30.0,
                    0,
                    3,
                    SamplerInterpolation::Linear,
                    mode,
                ),
            )
            .unwrap();
            assert_eq!(
                output.buffer().channel(0).unwrap(),
                &[20, 20, 20].map(Sample::from_raw)
            );
        }
        assert_eq!(SamplerRange::new(2, 1), None);
        assert_eq!(
            sampler(
                &source,
                &constant(1.0),
                &constant(1.0),
                sampler_spec(
                    SamplerRange::new(0, 3).unwrap(),
                    0.0,
                    0,
                    1,
                    SamplerInterpolation::Linear,
                    SamplerLoop::Forward(SamplerRange::new(1, 1).unwrap()),
                ),
            ),
            Err(SamplerError::InvalidLoopRange)
        );
        assert_eq!(
            sampler(
                &source,
                &constant(1.0),
                &constant(1.0),
                sampler_spec(
                    SamplerRange::new(0, 4).unwrap(),
                    0.0,
                    0,
                    1,
                    SamplerInterpolation::Linear,
                    SamplerLoop::OneShot,
                ),
            ),
            Err(SamplerError::InvalidSourceRange)
        );
        assert_eq!(
            sampler(
                &source,
                &constant(1.0),
                &constant(1.0),
                sampler_spec(
                    SamplerRange::new(0, 3).unwrap(),
                    0.0,
                    0,
                    1,
                    SamplerInterpolation::Linear,
                    SamplerLoop::PingPong(SamplerRange::new(2, 4).unwrap()),
                ),
            ),
            Err(SamplerError::InvalidLoopRange)
        );
        let mut non_finite_start = sampler_spec(
            SamplerRange::new(0, 3).unwrap(),
            0.0,
            0,
            1,
            SamplerInterpolation::Linear,
            SamplerLoop::OneShot,
        );
        non_finite_start.initial_position = f64::NAN;
        assert_eq!(
            sampler(&source, &constant(1.0), &constant(1.0), non_finite_start,),
            Err(SamplerError::InvalidInitialPosition)
        );
    }

    #[test]
    fn sampler_handles_empty_source_rate_conversion_and_overflow() {
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let output = sampler(
            &empty,
            &constant(1.0),
            &constant(1.0),
            sampler_spec(
                SamplerRange::new(0, 0).unwrap(),
                0.0,
                4,
                2,
                SamplerInterpolation::Linear,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(output.buffer().channel_count(), 2);
        assert!(
            output
                .buffer()
                .channel(0)
                .unwrap()
                .iter()
                .all(|x| *x == Sample::SILENCE)
        );

        let source = raw_source(vec![(0..8).map(|value| value * 100).collect()]);
        let mut spec = sampler_spec(
            SamplerRange::new(0, 8).unwrap(),
            0.0,
            0,
            3,
            SamplerInterpolation::NearestNeighbor,
            SamplerLoop::OneShot,
        );
        spec.source_rate = SampleRate::new(96_000).unwrap();
        spec.output_rate = SampleRate::new(48_000).unwrap();
        let converted = sampler(&source, &constant(1.0), &constant(1.0), spec).unwrap();
        assert_eq!(
            converted.buffer().channel(0).unwrap(),
            &[0, 200, 400].map(Sample::from_raw)
        );

        let mut bad_position = spec;
        bad_position.output_start = FramePosition::new(i64::MAX);
        bad_position.output_frames = FrameCount::new(1);
        assert_eq!(
            sampler(&source, &constant(1.0), &constant(1.0), bad_position),
            Err(SamplerError::PositionOverflow)
        );
        assert_eq!(
            sampler(&source, &constant(f64::MAX), &constant(1.0), spec),
            Err(SamplerError::InvalidPlaybackRate)
        );
        let headroom = sampler(
            &raw_source(vec![vec![Sample::ONE.raw()]]),
            &constant(0.0),
            &constant(2.0),
            sampler_spec(
                SamplerRange::new(0, 1).unwrap(),
                0.0,
                0,
                1,
                SamplerInterpolation::NearestNeighbor,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(
            headroom.buffer().channel(0).unwrap(),
            &[Sample::ONE.saturating_add(Sample::ONE)]
        );
        let saturated = sampler(
            &raw_source(vec![vec![Sample::MAX.raw()]]),
            &constant(0.0),
            &constant(2.0),
            sampler_spec(
                SamplerRange::new(0, 1).unwrap(),
                0.0,
                0,
                1,
                SamplerInterpolation::Linear,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(saturated.buffer().channel(0).unwrap(), &[Sample::MAX]);
        let empty_output = sampler(
            &source,
            &constant(1.0),
            &constant(1.0),
            sampler_spec(
                SamplerRange::new(0, 8).unwrap(),
                0.0,
                0,
                0,
                SamplerInterpolation::NearestNeighbor,
                SamplerLoop::OneShot,
            ),
        )
        .unwrap();
        assert_eq!(empty_output.buffer().frame_count(), 0);
    }

    #[test]
    fn envelope_validation_ranges_and_interpolation_are_explicit() {
        assert_eq!(Envelope::new(vec![]), Err(ControlError::EmptyCurve));
        assert_eq!(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(2),
                    value: 0.0,
                    interpolation: Interpolation::Linear
                },
                ControlPoint {
                    position: FramePosition::new(2),
                    value: 1.0,
                    interpolation: Interpolation::Step
                },
            ]),
            Err(ControlError::UnorderedPoints)
        );
        assert_eq!(
            Envelope::new(vec![ControlPoint {
                position: FramePosition::new(0),
                value: f64::INFINITY,
                interpolation: Interpolation::Step
            }]),
            Err(ControlError::NonFiniteValue)
        );
        let curve = Envelope::new(vec![
            ControlPoint {
                position: FramePosition::new(-2),
                value: -1.0,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(2),
                value: 1.0,
                interpolation: Interpolation::Step,
            },
            ControlPoint {
                position: FramePosition::new(4),
                value: 3.0,
                interpolation: Interpolation::Linear,
            },
        ])
        .unwrap();
        assert_eq!(curve.value_at(FramePosition::new(-3)), -1.0);
        assert_eq!(curve.value_at(FramePosition::new(-2)), -1.0);
        assert_eq!(curve.value_at(FramePosition::new(0)), 0.0);
        assert_eq!(curve.value_at(FramePosition::new(2)), 1.0);
        assert_eq!(curve.value_at(FramePosition::new(3)), 1.0);
        assert_eq!(curve.value_at(FramePosition::new(5)), 3.0);
        assert!(!curve.is_exact());
        let samples = ControlSignal::samples(FramePosition::new(-1), vec![0.25, -0.5]).unwrap();
        assert_eq!(samples.value_at(FramePosition::new(-2)), 0.0);
        assert_eq!(samples.value_at(FramePosition::new(-1)), 0.25);
        assert_eq!(samples.value_at(FramePosition::new(1)), 0.0);
        assert_eq!(
            ControlSignal::samples(FramePosition::new(0), vec![f64::NAN]),
            Err(ControlError::NonFiniteValue)
        );
    }

    #[test]
    fn control_hash_and_classification_follow_canonical_values() {
        let a = ControlSignal::constant(1.5).unwrap();
        let b = ControlSignal::constant(1.5).unwrap();
        let changed = ControlSignal::constant(f64::from_bits(1.5_f64.to_bits() + 1)).unwrap();
        assert_eq!(a.canonical_hash(), b.canonical_hash());
        assert_ne!(a.canonical_hash(), changed.canonical_hash());
        assert_eq!(a.reproducibility(), Reproducibility::Exact);
        assert_eq!(
            ControlSignal::curve(
                Envelope::new(vec![
                    ControlPoint {
                        position: FramePosition::new(-1),
                        value: 0.0,
                        interpolation: Interpolation::Step
                    },
                    ControlPoint {
                        position: FramePosition::new(1),
                        value: 1.0,
                        interpolation: Interpolation::Step
                    },
                ])
                .unwrap()
            )
            .reproducibility(),
            Reproducibility::Exact
        );
        assert_eq!(
            ControlSignal::curve(
                Envelope::new(vec![
                    ControlPoint {
                        position: FramePosition::new(-1),
                        value: 0.0,
                        interpolation: Interpolation::Linear
                    },
                    ControlPoint {
                        position: FramePosition::new(1),
                        value: 1.0,
                        interpolation: Interpolation::Step
                    },
                ])
                .unwrap()
            )
            .reproducibility(),
            Reproducibility::Pure
        );
        assert_eq!(
            a.canonical_hash(),
            [
                0xe8, 0x72, 0x88, 0x20, 0xaf, 0x23, 0x0f, 0xd2, 0x05, 0x11, 0xb0, 0x70, 0x15, 0x91,
                0xb6, 0x49, 0x36, 0xfb, 0x88, 0xc2, 0xc6, 0xa8, 0x04, 0x28, 0x32, 0x4f, 0x3a, 0x82,
                0x33, 0xea, 0x3e, 0x58
            ]
        );
    }

    #[test]
    fn controlled_sine_tracks_frequency_continuously_and_validates_controls() {
        let rate = SampleRate::new(48_000).unwrap();
        let frequency =
            ControlSignal::samples(FramePosition::new(0), vec![12_000.0, 0.0, 0.0, 0.0]).unwrap();
        let amplitude = ControlSignal::constant(1.0).unwrap();
        let audio = controlled_sine(
            &frequency,
            &amplitude,
            ControlledSineSpec {
                frames: FrameCount::new(4),
                sample_rate: rate,
                phase_cycles: 0.0,
            },
        )
        .unwrap();
        let values: Vec<_> = audio
            .channel(0)
            .unwrap()
            .iter()
            .map(|sample| sample.raw())
            .collect();
        assert_eq!(values[0], 0);
        assert_eq!(values[1], Sample::ONE.raw());
        assert_eq!(values[2], Sample::ONE.raw());
        assert_eq!(values[3], Sample::ONE.raw());
        assert_eq!(
            controlled_sine(
                &ControlSignal::constant(24_000.0).unwrap(),
                &amplitude,
                ControlledSineSpec {
                    frames: FrameCount::new(2),
                    sample_rate: rate,
                    phase_cycles: 0.0
                }
            ),
            Err(ControlError::InvalidFrequency)
        );
    }

    #[test]
    fn additive_fm_pm_and_seeded_noise_have_defined_results() {
        let rate = SampleRate::new(48_000).unwrap();
        let additive_audio = additive(&AdditiveSpec {
            partials: vec![
                SinePartial {
                    frequency_hz: 100.0,
                    amplitude: Sample::from_f64(0.75).unwrap(),
                    phase_cycles: 0.25,
                },
                SinePartial {
                    frequency_hz: 200.0,
                    amplitude: Sample::from_f64(0.75).unwrap(),
                    phase_cycles: 0.25,
                },
            ],
            frames: FrameCount::new(1),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(
            additive_audio.channel(0).unwrap()[0],
            Sample::from_f64(1.5).unwrap()
        );
        let modulator =
            ControlSignal::samples(FramePosition::new(0), vec![0.0, 1.0, 0.0, -1.0]).unwrap();
        let fm_audio = fm(
            &FmSpec {
                carrier_hz: 1000.0,
                deviation_hz: 500.0,
                amplitude: Sample::ONE,
                frames: FrameCount::new(4),
                sample_rate: rate,
                phase_cycles: 0.0,
            },
            &modulator,
        )
        .unwrap();
        let pm_audio = pm(
            &PmSpec {
                carrier_hz: 1000.0,
                depth_cycles: 0.25,
                amplitude: Sample::ONE,
                frames: FrameCount::new(4),
                sample_rate: rate,
                phase_cycles: 0.0,
            },
            &modulator,
        )
        .unwrap();
        assert_eq!(fm_audio.frame_count(), 4);
        assert_eq!(pm_audio.frame_count(), 4);
        assert_ne!(fm_audio, pm_audio);
        let noise = white_noise(123, FrameCount::new(6)).unwrap();
        let raw: Vec<_> = noise
            .channel(0)
            .unwrap()
            .iter()
            .map(|sample| sample.raw())
            .collect();
        assert_eq!(
            raw,
            [
                -1_260_610_604,
                -100_516_631,
                -602_746_095,
                -1_345_190_900,
                -1_348_253_996,
                -1_429_835_134
            ]
        );
        assert_eq!(noise, white_noise(123, FrameCount::new(6)).unwrap());
        assert_ne!(noise, white_noise(124, FrameCount::new(6)).unwrap());
    }

    #[test]
    fn typed_graph_rejects_audio_control_mix_and_hashes_control_dependencies() {
        let mut graph = AudioGraph::default();
        graph
            .add_node(
                1,
                AudioOp::Sine(SineSpec {
                    frequency_hz: 440.0,
                    amplitude: Sample::ONE,
                    frames: FrameCount::new(4),
                    sample_rate: SampleRate::new(48_000).unwrap(),
                    phase_cycles: 0.0,
                }),
                0,
                1,
            )
            .unwrap();
        graph
            .add_node(
                2,
                AudioOp::ControlledSine(ControlledSineSpec {
                    frames: FrameCount::new(4),
                    sample_rate: SampleRate::new(48_000).unwrap(),
                    phase_cycles: 0.0,
                }),
                2,
                1,
            )
            .unwrap();
        assert_eq!(graph.connect(1, 0, 2, 0), Err(GraphError::TypeMismatch));

        let mut controlled = AudioGraph::default();
        controlled
            .add_node(
                1,
                AudioOp::ControlSource(ControlSignal::constant(440.0).unwrap()),
                0,
                1,
            )
            .unwrap();
        controlled
            .add_node(
                2,
                AudioOp::ControlSource(ControlSignal::constant(1.0).unwrap()),
                0,
                1,
            )
            .unwrap();
        controlled
            .add_node(
                3,
                AudioOp::ControlledSine(ControlledSineSpec {
                    frames: FrameCount::new(4),
                    sample_rate: SampleRate::new(48_000).unwrap(),
                    phase_cycles: 0.0,
                }),
                2,
                1,
            )
            .unwrap();
        controlled.connect(1, 0, 3, 0).unwrap();
        controlled.connect(2, 0, 3, 1).unwrap();
        assert_eq!(
            controlled.effective_reproducibility((3, 0)),
            Ok(Reproducibility::Pure)
        );
        let mut cache = MemoryRenderCache::default();
        controlled
            .render_cached(
                (3, 0),
                SampleRate::new(48_000).unwrap(),
                "native",
                &mut cache,
            )
            .unwrap();
        controlled
            .render_cached(
                (3, 0),
                SampleRate::new(48_000).unwrap(),
                "native",
                &mut cache,
            )
            .unwrap();
        assert_eq!(cache.stats().hits, 3);
        let mut changed = AudioGraph::default();
        changed
            .add_node(
                1,
                AudioOp::ControlSource(ControlSignal::constant(441.0).unwrap()),
                0,
                1,
            )
            .unwrap();
        changed
            .add_node(
                2,
                AudioOp::ControlSource(ControlSignal::constant(1.0).unwrap()),
                0,
                1,
            )
            .unwrap();
        changed
            .add_node(
                3,
                AudioOp::ControlledSine(ControlledSineSpec {
                    frames: FrameCount::new(4),
                    sample_rate: SampleRate::new(48_000).unwrap(),
                    phase_cycles: 0.0,
                }),
                2,
                1,
            )
            .unwrap();
        changed.connect(1, 0, 3, 0).unwrap();
        changed.connect(2, 0, 3, 1).unwrap();
        let before = cache.stats().renders;
        changed
            .render_cached(
                (3, 0),
                SampleRate::new(48_000).unwrap(),
                "native",
                &mut cache,
            )
            .unwrap();
        assert!(cache.stats().renders > before);
    }

    #[test]
    fn control_gain_uses_positioned_frames_and_preserves_audio_shape() {
        let input = AudioBuffer::from_channels(vec![
            vec![Sample::ONE, Sample::ONE, Sample::ONE],
            vec![Sample::NEG_ONE, Sample::NEG_ONE, Sample::NEG_ONE],
        ])
        .unwrap();
        let amount = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(-1),
                    value: 0.0,
                    interpolation: Interpolation::Step,
                },
                ControlPoint {
                    position: FramePosition::new(1),
                    value: 0.5,
                    interpolation: Interpolation::Step,
                },
            ])
            .unwrap(),
        );
        let output = control_gain(&input, FramePosition::new(-1), &amount).unwrap();
        assert_eq!(output.channel_count(), 2);
        assert_eq!(output.frame_count(), 3);
        assert_eq!(
            output.channel(0).unwrap(),
            &[
                Sample::SILENCE,
                Sample::SILENCE,
                Sample::from_f64(0.5).unwrap()
            ]
        );
        assert_eq!(
            output.channel(1).unwrap(),
            &[
                Sample::SILENCE,
                Sample::SILENCE,
                Sample::from_f64(-0.5).unwrap()
            ]
        );
    }

    #[test]
    fn additive_and_fm_pm_graph_nodes_accept_envelopes_and_render() {
        let rate = SampleRate::new(48_000).unwrap();
        let frames = FrameCount::new(8);
        let mut graph = AudioGraph::default();
        graph
            .add_node(
                1,
                AudioOp::ControlSource(ControlSignal::constant(0.25).unwrap()),
                0,
                1,
            )
            .unwrap();
        graph
            .add_node(
                2,
                AudioOp::Additive(AdditiveSpec {
                    partials: vec![SinePartial {
                        frequency_hz: 440.0,
                        amplitude: Sample::ONE,
                        phase_cycles: 0.25,
                    }],
                    frames,
                    sample_rate: rate,
                }),
                1,
                1,
            )
            .unwrap();
        graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(
            graph.render((2, 0)).unwrap().buffer().channel(0).unwrap()[0],
            Sample::from_f64(0.25).unwrap()
        );

        graph
            .add_node(
                3,
                AudioOp::ControlSource(ControlSignal::constant(0.0).unwrap()),
                0,
                1,
            )
            .unwrap();
        graph
            .add_node(
                4,
                AudioOp::Fm(FmSpec {
                    carrier_hz: 440.0,
                    deviation_hz: 10.0,
                    amplitude: Sample::ONE,
                    frames,
                    sample_rate: rate,
                    phase_cycles: 0.25,
                }),
                2,
                1,
            )
            .unwrap();
        graph.connect(3, 0, 4, 0).unwrap();
        graph.connect(1, 0, 4, 1).unwrap();
        assert_eq!(
            graph.render((4, 0)).unwrap().buffer().channel(0).unwrap()[0],
            Sample::from_f64(0.25).unwrap()
        );

        graph
            .add_node(
                5,
                AudioOp::Pm(PmSpec {
                    carrier_hz: 440.0,
                    depth_cycles: 0.25,
                    amplitude: Sample::ONE,
                    frames,
                    sample_rate: rate,
                    phase_cycles: 0.25,
                }),
                2,
                1,
            )
            .unwrap();
        graph.connect(3, 0, 5, 0).unwrap();
        graph.connect(1, 0, 5, 1).unwrap();
        assert_eq!(
            graph.render((5, 0)).unwrap().buffer().channel(0).unwrap()[0],
            Sample::from_f64(0.25).unwrap()
        );
    }
    #[test]
    fn render_keys_and_cache_follow_classification() {
        let rate = SampleRate::new(48_000).unwrap();
        let h = [7_u8; 32];
        let k = RenderKey::new("gain", 1, &[1, 2], &[h], rate, "runtime-A", 0);
        assert_eq!(
            k,
            RenderKey::new("gain", 1, &[1, 2], &[h], rate, "runtime-A", 0)
        );
        assert_ne!(
            k,
            RenderKey::new("gain", 2, &[1, 2], &[h], rate, "runtime-A", 0)
        );
        assert_ne!(
            k,
            RenderKey::new("gain", 1, &[2, 1], &[h], rate, "runtime-A", 0)
        );
        assert_ne!(
            k,
            RenderKey::new("gain", 1, &[1, 2], &[h], rate, "runtime-B", 0)
        );
        let audio = Arc::new(
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 0).unwrap())
                .unwrap(),
        );
        let mut cache = MemoryRenderCache::default();
        let mut count = 0;
        for _ in 0..2 {
            let _ = cache
                .get_or_render(k, Reproducibility::Exact, || {
                    count += 1;
                    Ok((*audio).clone())
                })
                .unwrap();
        }
        assert_eq!(count, 1);
        assert_eq!(
            cache.stats(),
            CacheStats {
                hits: 1,
                misses: 1,
                renders: 1
            }
        );
        for _ in 0..2 {
            let _ = cache
                .get_or_render(k, Reproducibility::Impure, || {
                    count += 1;
                    Ok((*audio).clone())
                })
                .unwrap();
        }
        assert_eq!(count, 3);
        cache.clear();
        assert_eq!(cache.stats(), CacheStats::default());
    }
    #[test]
    fn graph_cache_reuses_shared_nodes_and_impure_is_never_cached() {
        let pcm = Arc::new(
            PositionedAudio::new(
                FramePosition::new(0),
                AudioBuffer::from_channels(vec![vec![Sample::ONE]]).unwrap(),
            )
            .unwrap(),
        );
        let mut graph = AudioGraph::default();
        graph.add_node(1, AudioOp::Source(pcm), 0, 1).unwrap();
        graph.add_node(2, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
        graph.connect(1, 0, 2, 0).unwrap();
        let mut cache = MemoryRenderCache::default();
        let rate = SampleRate::new(48_000).unwrap();
        let first = graph
            .render_cached((2, 0), rate, "host", &mut cache)
            .unwrap();
        let second = graph
            .render_cached((2, 0), rate, "host", &mut cache)
            .unwrap();
        assert_eq!(first, second);
        assert_eq!(
            cache.stats(),
            CacheStats {
                hits: 2,
                misses: 2,
                renders: 2
            }
        );
        let mut changed = AudioGraph::default();
        changed
            .add_node(
                1,
                AudioOp::SourceWithReproducibility(first.clone(), Reproducibility::Impure),
                0,
                1,
            )
            .unwrap();
        changed
            .add_node(2, AudioOp::Gain(Sample::ONE), 1, 1)
            .unwrap();
        changed.connect(1, 0, 2, 0).unwrap();
        changed
            .render_cached((2, 0), rate, "host", &mut cache)
            .unwrap();
        let before = cache.stats();
        changed
            .render_cached((2, 0), rate, "host", &mut cache)
            .unwrap();
        assert!(cache.stats().renders > before.renders);
    }

    #[test]
    fn uncached_graph_skips_input_hashes_and_cached_graph_preserves_them() {
        let rate = SampleRate::new(48_000).unwrap();
        let make_graph = |sample: i32, gain: Sample| {
            let audio = Arc::new(
                PositionedAudio::new(
                    FramePosition::new(0),
                    AudioBuffer::from_channels(vec![vec![Sample::from_raw(sample)]]).unwrap(),
                )
                .unwrap(),
            );
            let mut graph = AudioGraph::default();
            graph.add_node(1, AudioOp::Source(audio), 0, 1).unwrap();
            graph.add_node(2, AudioOp::Gain(gain), 1, 1).unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
        };
        let graph = make_graph(1 << 27, Sample::from_raw(1 << 27));

        INPUT_HASHED_SIGNAL_COUNT.with(|count| count.set(0));
        let uncached = graph.render((2, 0)).unwrap();
        assert_eq!(
            uncached.buffer().channel(0).unwrap(),
            &[Sample::from_raw(1 << 26)]
        );
        INPUT_HASHED_SIGNAL_COUNT.with(|count| assert_eq!(count.get(), 0));

        let mut cache = MemoryRenderCache::default();
        let first = graph
            .render_cached((2, 0), rate, "test-host", &mut cache)
            .unwrap();
        INPUT_HASHED_SIGNAL_COUNT.with(|count| assert_eq!(count.get(), 1));
        let repeated = graph
            .render_cached((2, 0), rate, "test-host", &mut cache)
            .unwrap();
        assert_eq!(&*first, &*uncached);
        assert_eq!(&*repeated, &*uncached);
        INPUT_HASHED_SIGNAL_COUNT.with(|count| assert_eq!(count.get(), 2));
        assert_eq!(cache.stats().hits, 2);
        assert_eq!(cache.stats().misses, 2);
        assert_eq!(cache.stats().renders, 2);

        let changed = make_graph(1 << 26, Sample::from_raw(1 << 27));
        let changed_cached = changed
            .render_cached((2, 0), rate, "test-host", &mut cache)
            .unwrap();
        let changed_uncached = changed.render((2, 0)).unwrap();
        assert_eq!(&*changed_cached, &*changed_uncached);
        assert_ne!(&*changed_cached, &*uncached);
        assert_eq!(cache.stats().hits, 2);
        assert_eq!(cache.stats().misses, 4);
        assert_eq!(cache.stats().renders, 4);
        INPUT_HASHED_SIGNAL_COUNT.with(|count| assert_eq!(count.get(), 3));
    }

    #[test]
    fn sampler_graph_hashes_controls_and_reuses_only_identical_results() {
        let source = Arc::new(
            PositionedAudio::new(
                FramePosition::new(500),
                raw_source(vec![vec![10, 20, 30, 40]]),
            )
            .unwrap(),
        );
        let make_graph = |rate| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            graph.add_node(2, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
            graph
                .add_node(3, AudioOp::ControlSource(constant(rate)), 0, 1)
                .unwrap();
            graph
                .add_node(4, AudioOp::ControlSource(constant(1.0)), 0, 1)
                .unwrap();
            graph
                .add_node(
                    5,
                    AudioOp::Sampler(sampler_spec(
                        SamplerRange::new(0, 4).unwrap(),
                        0.0,
                        -5,
                        3,
                        SamplerInterpolation::NearestNeighbor,
                        SamplerLoop::OneShot,
                    )),
                    3,
                    1,
                )
                .unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph.connect(2, 0, 5, 0).unwrap();
            graph.connect(3, 0, 5, 1).unwrap();
            graph.connect(4, 0, 5, 2).unwrap();
            graph
        };
        let graph = make_graph(1.0);
        assert_eq!(
            graph.effective_reproducibility((5, 0)),
            Ok(Reproducibility::Pure)
        );
        let uncached = graph.render((5, 0)).unwrap();
        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached(
                (5, 0),
                SampleRate::new(48_000).unwrap(),
                "native",
                &mut cache,
            )
            .unwrap();
        assert_eq!(&*cached, &*uncached);
        let again = graph
            .render_cached(
                (5, 0),
                SampleRate::new(48_000).unwrap(),
                "native",
                &mut cache,
            )
            .unwrap();
        assert_eq!(&*again, &*cached);
        assert_eq!(cache.stats().hits, 6);

        let changed = make_graph(2.0);
        let output = changed
            .render_cached(
                (5, 0),
                SampleRate::new(48_000).unwrap(),
                "native",
                &mut cache,
            )
            .unwrap();
        assert_ne!(&*output, &*cached);
        assert_eq!(cache.stats().misses, 6);
    }

    #[test]
    fn sampler_render_key_parameters_cover_every_output_setting() {
        let base = sampler_spec(
            SamplerRange::new(1, 5).unwrap(),
            1.25,
            -2,
            8,
            SamplerInterpolation::Linear,
            SamplerLoop::Forward(SamplerRange::new(2, 4).unwrap()),
        );
        let base_key = op_key(&AudioOp::Sampler(base), base.output_rate);
        let mut variants = Vec::new();

        let mut changed = base;
        changed.source_range = SamplerRange::new(0, 5).unwrap();
        variants.push(changed);
        let mut changed = base;
        changed.initial_position = 1.5;
        variants.push(changed);
        let mut changed = base;
        changed.output_start = FramePosition::new(-1);
        variants.push(changed);
        let mut changed = base;
        changed.output_frames = FrameCount::new(9);
        variants.push(changed);
        let mut changed = base;
        changed.source_rate = SampleRate::new(44_100).unwrap();
        variants.push(changed);
        let mut changed = base;
        changed.output_rate = SampleRate::new(44_100).unwrap();
        variants.push(changed);
        let mut changed = base;
        changed.interpolation = SamplerInterpolation::NearestNeighbor;
        variants.push(changed);
        let mut changed = base;
        changed.loop_mode = SamplerLoop::PingPong(SamplerRange::new(2, 4).unwrap());
        variants.push(changed);

        for variant in variants {
            assert_ne!(
                op_key(&AudioOp::Sampler(variant), variant.output_rate),
                base_key
            );
        }
    }
    #[test]
    fn sine_length_amplitude_and_fractional_frequency() {
        let a = sine(SineSpec {
            frequency_hz: 440.5,
            amplitude: Sample::ONE,
            frames: FrameCount::new(100),
            sample_rate: SampleRate::new(48_000).unwrap(),
            phase_cycles: 0.25,
        })
        .unwrap();
        assert_eq!(a.frame_count(), 100);
        assert_eq!(a.channel_count(), 1);
        assert_eq!(a.channel(0).unwrap()[0], Sample::ONE);
    }
    #[test]
    fn rejects_invalid_frequency() {
        let spec = SineSpec {
            frequency_hz: f64::NAN,
            amplitude: Sample::ONE,
            frames: FrameCount::new(1),
            sample_rate: SampleRate::new(48_000).unwrap(),
            phase_cycles: 0.0,
        };
        assert_eq!(sine(spec), Err(SineError::InvalidFrequency));
    }
    #[test]
    fn gain_preserves_shape_and_saturates() {
        let input = AudioBuffer::from_channels(vec![
            vec![Sample::ONE, Sample::MAX],
            vec![Sample::NEG_ONE, Sample::MIN],
        ])
        .unwrap();
        let out = gain(&input, Sample::from_raw(2 * (1 << 28))).unwrap();
        assert_eq!(out.channel_count(), 2);
        assert_eq!(out.frame_count(), 2);
        assert_eq!(
            out.channel(0).unwrap(),
            &[Sample::from_raw(2 * (1 << 28)), Sample::MAX]
        );
        assert_eq!(
            out.channel(1).unwrap(),
            &[Sample::from_raw(-2 * (1 << 28)), Sample::MIN]
        );
    }
    #[test]
    fn reverse_is_per_channel_and_handles_empty() {
        let input = AudioBuffer::from_channels(vec![
            vec![Sample::from_raw(1), Sample::from_raw(2)],
            vec![Sample::from_raw(3), Sample::from_raw(4)],
        ])
        .unwrap();
        let out = reverse(&input).unwrap();
        assert_eq!(
            out.channel(0).unwrap(),
            &[Sample::from_raw(2), Sample::from_raw(1)]
        );
        assert_eq!(
            out.channel(1).unwrap(),
            &[Sample::from_raw(4), Sample::from_raw(3)]
        );
        assert_eq!(
            reverse(&AudioBuffer::silence(1, 0).unwrap())
                .unwrap()
                .frame_count(),
            0
        );
    }
    #[test]
    fn graph_fanout_merge_cycle_and_dead_nodes() {
        let audio = PositionedAudio::new(
            FramePosition::new(-1),
            AudioBuffer::from_channels(vec![vec![Sample::ONE, Sample::ONE]]).unwrap(),
        )
        .unwrap();
        let mut g = AudioGraph::default();
        g.add_node(1, AudioOp::Source(Arc::new(audio)), 0, 1)
            .unwrap();
        g.add_node(2, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
        g.add_node(3, AudioOp::Reverse, 1, 1).unwrap();
        g.add_node(
            4,
            AudioOp::Mix {
                matrix: vec![vec![Sample::ONE, Sample::NEG_ONE]],
            },
            2,
            1,
        )
        .unwrap();
        g.add_node(
            99,
            AudioOp::Source(Arc::new(
                PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 0).unwrap())
                    .unwrap(),
            )),
            0,
            1,
        )
        .unwrap();
        g.connect(1, 0, 2, 0).unwrap();
        g.connect(1, 0, 3, 0).unwrap();
        g.connect(2, 0, 4, 0).unwrap();
        g.connect(3, 0, 4, 1).unwrap();
        assert_eq!(
            g.render((4, 0)).unwrap().buffer().channel(0).unwrap(),
            &[Sample::SILENCE, Sample::SILENCE]
        );
        assert_eq!(g.connect(4, 0, 1, 0), Err(GraphError::InvalidPort));
        assert_eq!(
            g.connect(3, 0, 4, 0),
            Err(GraphError::InputAlreadyConnected)
        );
        let mut cyclic = AudioGraph::default();
        cyclic
            .add_node(10, AudioOp::Gain(Sample::ONE), 1, 1)
            .unwrap();
        cyclic.add_node(11, AudioOp::Reverse, 1, 1).unwrap();
        cyclic.connect(10, 0, 11, 0).unwrap();
        assert_eq!(cyclic.connect(11, 0, 10, 0), Err(GraphError::Cycle));
        assert_eq!(g.render((500, 0)).unwrap_err(), GraphError::UnknownNode);
    }

    #[test]
    fn evaluator_releases_output_bundle_after_its_last_input_edge() {
        let first = Arc::new(
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 1).unwrap())
                .unwrap(),
        );
        let second = Arc::new(
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 1).unwrap())
                .unwrap(),
        );
        let first_weak = Arc::downgrade(&first);
        let second_weak = Arc::downgrade(&second);
        let mut values = BTreeMap::from([(
            1,
            vec![
                SignalValue::Audio(first.clone()),
                SignalValue::Audio(second.clone()),
            ],
        )]);
        drop(first);
        drop(second);
        let mut remaining = BTreeMap::from([(1, 2)]);

        // One of two connected Ports has been consumed: the node-level output
        // bundle must remain available for the other Consumer.
        release_consumed_outputs(&mut values, &mut remaining, &[1], 99);
        assert!(values.contains_key(&1));
        assert!(first_weak.upgrade().is_some());
        assert!(second_weak.upgrade().is_some());

        // The final edge releases the evaluator's whole bundle.
        release_consumed_outputs(&mut values, &mut remaining, &[1], 99);
        assert!(!values.contains_key(&1));
        assert!(first_weak.upgrade().is_none());
        assert!(second_weak.upgrade().is_none());
    }

    #[test]
    fn evaluator_preserves_duplicate_inputs_requested_roots_and_cache_errors() {
        let rate = SampleRate::new(48_000).unwrap();
        let audio = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::from_f64(0.25).unwrap()]]).unwrap(),
        )
        .unwrap();
        let mut duplicate = AudioGraph::default();
        duplicate
            .add_node(1, AudioOp::Source(Arc::new(audio)), 0, 1)
            .unwrap();
        duplicate
            .add_node(
                2,
                AudioOp::Mix {
                    matrix: vec![vec![Sample::ONE, Sample::ONE]],
                },
                2,
                1,
            )
            .unwrap();
        duplicate.connect(1, 0, 2, 0).unwrap();
        duplicate.connect(1, 0, 2, 1).unwrap();
        let uncached = duplicate.render((2, 0)).unwrap();
        let mut cache = MemoryRenderCache::default();
        let cached = duplicate
            .render_cached((2, 0), rate, "native", &mut cache)
            .unwrap();
        assert_eq!(*uncached, *cached);

        // A requested root may also be an ancestor of another requested root.
        // Its caller/cache owner survives its use as an upstream input.
        let mut chain = AudioGraph::default();
        chain
            .add_node(10, AudioOp::Source(Arc::new((*uncached).clone())), 0, 1)
            .unwrap();
        chain
            .add_node(11, AudioOp::Gain(Sample::ONE), 1, 1)
            .unwrap();
        chain
            .add_node(12, AudioOp::Gain(Sample::ONE), 1, 1)
            .unwrap();
        chain.connect(10, 0, 11, 0).unwrap();
        chain.connect(11, 0, 12, 0).unwrap();
        let uncached_ancestor = chain.render((11, 0)).unwrap();
        let uncached_descendant = chain.render((12, 0)).unwrap();
        assert_eq!(*uncached_ancestor, *uncached_descendant);
        let mut chain_cache = MemoryRenderCache::default();
        let ancestor = chain
            .render_cached((11, 0), rate, "native", &mut chain_cache)
            .unwrap();
        let descendant = chain
            .render_cached((12, 0), rate, "native", &mut chain_cache)
            .unwrap();
        assert_eq!(*ancestor, *descendant);
        assert_eq!(chain_cache.stats().hits, 3);

        // Failed Consumer evaluation does not run last-use cleanup. The local
        // evaluation map still unwinds, while successful Cache entries retain
        // their pre-existing lifetime and failed nodes are not cached.
        let mut failing = AudioGraph::default();
        failing
            .add_node(20, AudioOp::Source(Arc::new((*uncached).clone())), 0, 1)
            .unwrap();
        failing
            .add_node(21, AudioOp::Mix { matrix: Vec::new() }, 1, 1)
            .unwrap();
        failing.connect(20, 0, 21, 0).unwrap();
        let mut failing_cache = MemoryRenderCache::default();
        assert_eq!(
            failing.render_cached((21, 0), rate, "native", &mut failing_cache),
            Err(GraphError::RenderFailure)
        );
        assert_eq!(failing_cache.stats().renders, 2);
        assert_eq!(
            failing.render_cached((21, 0), rate, "native", &mut failing_cache),
            Err(GraphError::RenderFailure)
        );
        assert_eq!(failing_cache.stats().hits, 1);
        assert_eq!(failing_cache.stats().renders, 3);
    }

    #[test]
    fn graph_mix_borrows_shared_duplicate_and_positioned_inputs() {
        let rate = SampleRate::new(48_000).unwrap();
        let first = Arc::new(
            PositionedAudio::new(
                FramePosition::new(-2),
                AudioBuffer::from_channels(vec![vec![
                    Sample::from_raw(1 << 27),
                    Sample::from_raw(-(1 << 27)),
                    Sample::MAX,
                ]])
                .unwrap(),
            )
            .unwrap(),
        );
        let second = Arc::new(
            PositionedAudio::new(
                FramePosition::new(1),
                AudioBuffer::from_channels(vec![
                    vec![Sample::ONE, Sample::from_raw(-3)],
                    vec![Sample::from_raw(1 << 26), Sample::from_raw(-(1 << 26))],
                ])
                .unwrap(),
            )
            .unwrap(),
        );
        let matrix = vec![
            vec![
                Sample::ONE,
                Sample::from_raw(1 << 27),
                Sample::from_raw(-(1 << 27)),
                Sample::from_raw(1 << 28),
            ],
            vec![
                Sample::from_raw(1 << 27),
                Sample::ONE,
                Sample::from_raw(1 << 26),
                Sample::from_raw(-(1 << 27)),
            ],
        ];
        let expected = mix(
            &[(*first).clone(), (*first).clone(), (*second).clone()],
            &matrix,
        )
        .unwrap();

        let mut graph = AudioGraph::default();
        graph.add_node(1, AudioOp::Source(first), 0, 1).unwrap();
        graph.add_node(2, AudioOp::Source(second), 0, 1).unwrap();
        graph.add_node(3, AudioOp::Mix { matrix }, 3, 1).unwrap();
        graph.add_node(4, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
        graph.connect(1, 0, 3, 0).unwrap();
        graph.connect(1, 0, 3, 1).unwrap();
        graph.connect(2, 0, 3, 2).unwrap();
        graph.connect(3, 0, 4, 0).unwrap();

        let uncached_mix = graph.render((3, 0)).unwrap();
        let uncached_descendant = graph.render((4, 0)).unwrap();
        assert_eq!(*uncached_mix, expected);
        assert_eq!(*uncached_descendant, expected);

        // Requesting both the Mix and its downstream node exercises the
        // multi-root Cache path while preserving the requested root output.
        let mut cache = MemoryRenderCache::default();
        let cached_mix = graph
            .render_cached((3, 0), rate, "native", &mut cache)
            .unwrap();
        let cached_descendant = graph
            .render_cached((4, 0), rate, "native", &mut cache)
            .unwrap();
        assert_eq!(*cached_mix, expected);
        assert_eq!(*cached_descendant, expected);
        assert_eq!(*cached_mix, *uncached_mix);
        assert_eq!(*cached_descendant, *uncached_descendant);
        assert_eq!(cache.stats().hits, 3);
    }

    #[test]
    fn mix_matrix_conversion_cancellation_and_time_union() {
        let a = PositionedAudio::new(
            FramePosition::new(-2),
            AudioBuffer::from_channels(vec![
                vec![Sample::ONE, Sample::ONE],
                vec![Sample::ONE, Sample::ONE],
            ])
            .unwrap(),
        )
        .unwrap();
        let mono = mix(
            &[a.clone()],
            &[vec![Sample::from_raw(1 << 27), Sample::from_raw(1 << 27)]],
        )
        .unwrap();
        assert_eq!(mono.start().get(), -2);
        assert_eq!(mono.buffer().channel_count(), 1);
        assert_eq!(mono.buffer().channel(0).unwrap(), &[Sample::ONE; 2]);
        let b = PositionedAudio::new(
            FramePosition::new(-1),
            AudioBuffer::from_channels(vec![vec![Sample::NEG_ONE]]).unwrap(),
        )
        .unwrap();
        let stereo = mix(
            &[a, b],
            &[
                vec![Sample::ONE, Sample::SILENCE, Sample::ONE],
                vec![Sample::SILENCE, Sample::ONE, Sample::SILENCE],
            ],
        )
        .unwrap();
        assert_eq!(stereo.start().get(), -2);
        assert_eq!(stereo.buffer().frame_count(), 2);
        assert_eq!(stereo.buffer().channel(0).unwrap()[1], Sample::SILENCE);
        let empty =
            PositionedAudio::new(FramePosition::new(9), AudioBuffer::silence(1, 0).unwrap())
                .unwrap();
        let out = mix(&[empty], &[vec![Sample::ONE]]).unwrap();
        assert_eq!(out.start().get(), 0);
        assert_eq!(out.buffer().frame_count(), 0);
        assert!(mix(&[], &[vec![]]).is_ok());
        assert!(mix(&[mono], &[vec![]]).is_err());
    }

    #[test]
    fn bounded_mix_matches_full_mix_inside_range_and_preserves_sparse_gaps() {
        let inputs = vec![
            PositionedAudio::new(
                FramePosition::new(-3),
                AudioBuffer::from_channels(vec![vec![
                    Sample::from_raw(1 << 27),
                    Sample::from_raw(-(1 << 27)),
                    Sample::ONE,
                ]])
                .unwrap(),
            )
            .unwrap(),
            PositionedAudio::new(
                FramePosition::new(4),
                AudioBuffer::from_channels(vec![vec![
                    Sample::ONE,
                    Sample::from_raw(-1),
                    Sample::MAX,
                ]])
                .unwrap(),
            )
            .unwrap(),
        ];
        let matrix = vec![vec![Sample::ONE, Sample::from_raw(1 << 27)]];
        let full = mix(&inputs, &matrix).unwrap();
        let range =
            mix_in_range(&inputs, &matrix, FramePosition::new(-1), FrameCount::new(7)).unwrap();
        assert_eq!(range.start().get(), -1);
        assert_eq!(range.buffer().frame_count(), 7);
        for index in 0..range.buffer().frame_count() {
            assert_eq!(
                range.buffer().channel(0).unwrap()[index],
                full.sample_or_silence(0, FramePosition::new(range.start().get() + index as i64))
            );
        }
        assert_eq!(full.buffer().channel(0).unwrap()[3], Sample::SILENCE);
        assert!(
            mix_in_range(
                &inputs,
                &matrix,
                FramePosition::new(i64::MAX),
                FrameCount::new(1)
            )
            .is_err()
        );
    }

    #[test]
    fn borrowed_positioned_mix_matches_owned_mix_exactly() {
        let inputs = vec![
            PositionedAudio::new(
                FramePosition::new(-2),
                AudioBuffer::from_channels(vec![vec![
                    Sample::from_raw(1 << 27),
                    Sample::from_raw(-(1 << 27)),
                    Sample::ONE,
                ]])
                .unwrap(),
            )
            .unwrap(),
            PositionedAudio::new(
                FramePosition::new(1),
                AudioBuffer::from_channels(vec![vec![Sample::MAX, Sample::from_raw(-3)]]).unwrap(),
            )
            .unwrap(),
        ];
        let matrix = vec![vec![Sample::ONE, Sample::from_raw(1 << 27)]];
        let borrowed = inputs
            .iter()
            .map(|input| (input.start(), input.buffer()))
            .collect::<Vec<_>>();
        let expected =
            mix_in_range(&inputs, &matrix, FramePosition::new(-1), FrameCount::new(6)).unwrap();
        let actual = mix_in_range_refs(
            &borrowed,
            &matrix,
            FramePosition::new(-1),
            FrameCount::new(6),
        )
        .unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn source_graph_output_shares_the_source_arc() {
        let source = Arc::new(
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 2).unwrap())
                .unwrap(),
        );
        let rendered = render_node_outputs(&AudioOp::Source(source.clone()), &[], 1).unwrap();
        let SignalValue::Audio(rendered) = &rendered[0] else {
            panic!("Source must produce Audio")
        };
        assert!(Arc::ptr_eq(&source, rendered));
    }

    #[test]
    fn reproducibility_is_weakest_dependency_and_demand_scoped() {
        let pcm = Arc::new(
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 1).unwrap())
                .unwrap(),
        );
        let mut g = AudioGraph::default();
        g.add_node(1, AudioOp::Source(pcm.clone()), 0, 1).unwrap();
        g.add_node(
            2,
            AudioOp::SourceWithReproducibility(pcm.clone(), Reproducibility::Pure),
            0,
            1,
        )
        .unwrap();
        g.add_node(
            3,
            AudioOp::SourceWithReproducibility(pcm.clone(), Reproducibility::Impure),
            0,
            1,
        )
        .unwrap();
        g.add_node(4, AudioOp::Gain(Sample::ONE), 1, 1).unwrap();
        g.add_node(
            5,
            AudioOp::Mix {
                matrix: vec![vec![Sample::ONE, Sample::ONE]],
            },
            2,
            1,
        )
        .unwrap();
        g.add_node(
            99,
            AudioOp::SourceWithReproducibility(pcm, Reproducibility::Impure),
            0,
            1,
        )
        .unwrap();
        g.connect(1, 0, 4, 0).unwrap();
        assert_eq!(g.intrinsic_reproducibility(4), Ok(Reproducibility::Exact));
        assert_eq!(
            g.effective_reproducibility((4, 0)),
            Ok(Reproducibility::Exact)
        );
        g.connect(4, 0, 5, 0).unwrap();
        g.connect(2, 0, 5, 1).unwrap();
        assert_eq!(
            g.effective_reproducibility((5, 0)),
            Ok(Reproducibility::Pure)
        );
        g.connect(3, 0, 5, 1).unwrap_err();
        g.add_node(
            6,
            AudioOp::Mix {
                matrix: vec![vec![Sample::ONE, Sample::ONE]],
            },
            2,
            1,
        )
        .unwrap();
        g.connect(4, 0, 6, 0).unwrap();
        g.connect(3, 0, 6, 1).unwrap();
        assert_eq!(
            g.effective_reproducibility((6, 0)),
            Ok(Reproducibility::Impure)
        );
        assert_eq!(
            g.effective_reproducibility((4, 0)),
            Ok(Reproducibility::Exact)
        );
    }
}

#[cfg(test)]
mod analysis_graph_tests {
    use super::*;
    use functone_core::Q28_SCALE;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    #[test]
    fn basic_oscillator_is_pure_and_cache_keys_cover_waveform_parameters() {
        let graph_for = |waveform| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(
                    1,
                    AudioOp::Oscillator(OscillatorSpec {
                        waveform,
                        frequency_hz: 440.0,
                        amplitude: Sample::ONE,
                        frames: FrameCount::new(128),
                        sample_rate: sample_rate(),
                        phase_cycles: 0.0,
                        duty_cycle: (waveform == OscillatorWaveform::Pulse).then_some(0.25),
                    }),
                    0,
                    1,
                )
                .unwrap();
            graph
        };

        let square = graph_for(OscillatorWaveform::Square);
        assert_eq!(
            square.intrinsic_reproducibility(1),
            Ok(Reproducibility::Pure)
        );
        let mut cache = MemoryRenderCache::default();
        let first = square
            .render_cached((1, 0), sample_rate(), "native", &mut cache)
            .unwrap();
        let first_misses = cache.stats().misses;
        let repeated = square
            .render_cached((1, 0), sample_rate(), "native", &mut cache)
            .unwrap();
        assert_eq!(*first, *repeated);
        assert!(cache.stats().hits > 0);

        let sawtooth = graph_for(OscillatorWaveform::Sawtooth);
        let changed = sawtooth
            .render_cached((1, 0), sample_rate(), "native", &mut cache)
            .unwrap();
        assert!(cache.stats().misses > first_misses);
        assert_ne!(*first, *changed);
    }

    #[test]
    fn guitar_amp_and_cabinet_are_pure_and_cache_keys_cover_their_settings() {
        let input = PositionedAudio::new(
            FramePosition::new(12),
            AudioBuffer::from_channels(vec![
                (0..512)
                    .map(|frame| {
                        Sample::from_f64(
                            0.2 * (2.0 * core::f64::consts::PI * 440.0 * frame as f64 / 48_000.0)
                                .sin(),
                        )
                        .unwrap()
                    })
                    .collect(),
            ])
            .unwrap(),
        )
        .unwrap();
        let rate = sample_rate();
        let graph_for = |operation| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(Arc::new(input.clone())), 0, 1)
                .unwrap();
            graph.add_node(2, operation, 1, 1).unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
        };
        let amp = GuitarAmpSpec {
            kind: GuitarAmpKind::Tanh,
            drive: 2.0,
            bass_db: 0.0,
            mid_db: 0.0,
            treble_db: 0.0,
            master_db: -3.0,
            oversample_factor: 2,
            sample_rate: rate,
        };
        let amp_graph = graph_for(AudioOp::GuitarAmp(amp));
        assert_eq!(
            amp_graph.intrinsic_reproducibility(2),
            Ok(Reproducibility::Pure)
        );
        let mut cache = MemoryRenderCache::default();
        let first = amp_graph
            .render_cached((2, 0), rate, "native", &mut cache)
            .unwrap();
        assert_eq!(*first, guitar_amp(&input, amp).unwrap());
        let misses = cache.stats().misses;
        let changed = graph_for(AudioOp::GuitarAmp(GuitarAmpSpec {
            master_db: -2.0,
            ..amp
        }))
        .render_cached((2, 0), rate, "native", &mut cache)
        .unwrap();
        assert!(cache.stats().misses > misses);
        assert_ne!(*first, *changed);

        let cabinet = GuitarCabinetSpec {
            low_cut_hz: 80.0,
            resonance_hz: 120.0,
            resonance_gain_db: 2.0,
            mid_hz: 2_000.0,
            mid_gain_db: 2.0,
            high_cut_hz: 5_000.0,
            sample_rate: rate,
        };
        let cabinet_graph = graph_for(AudioOp::GuitarCabinet(cabinet));
        let first = cabinet_graph
            .render_cached((2, 0), rate, "native", &mut cache)
            .unwrap();
        assert_eq!(*first, guitar_cabinet(&input, cabinet).unwrap());
        let misses = cache.stats().misses;
        let changed = graph_for(AudioOp::GuitarCabinet(GuitarCabinetSpec {
            high_cut_hz: 4_500.0,
            ..cabinet
        }))
        .render_cached((2, 0), rate, "native", &mut cache)
        .unwrap();
        assert!(cache.stats().misses > misses);
        assert_ne!(*first, *changed);
    }
    fn input() -> PositionedAudio {
        PositionedAudio::new(
            FramePosition::new(-2),
            AudioBuffer::from_channels(vec![vec![
                Sample::ONE,
                Sample::from_raw(1 << 27),
                Sample::NEG_ONE,
            ]])
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn analysis_ports_are_typed_and_can_explicitly_become_control() {
        let mut graph = AudioGraph::default();
        graph
            .add_node(1, AudioOp::Source(Arc::new(input())), 0, 1)
            .unwrap();
        graph
            .add_node(
                2,
                AudioOp::Analyze(AnalysisNodeSpec::Peaks { range: None }),
                1,
                1,
            )
            .unwrap();
        graph
            .add_node(
                3,
                AudioOp::Analyze(AnalysisNodeSpec::Levels { range: None }),
                1,
                1,
            )
            .unwrap();
        graph
            .add_node(
                4,
                AudioOp::AnalysisToControl {
                    source: AnalysisKind::Peaks,
                    channel: 0,
                    field: AnalysisControlField::PeakLinear,
                },
                1,
                1,
            )
            .unwrap();
        graph.connect(1, 0, 2, 0).unwrap();
        graph.connect(1, 0, 3, 0).unwrap();
        graph.connect(2, 0, 4, 0).unwrap();
        assert_eq!(
            graph.effective_reproducibility((2, 0)),
            Ok(Reproducibility::Exact)
        );
        assert_eq!(
            graph.effective_reproducibility((3, 0)),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.render_analysis((2, 0)).unwrap().kind(),
            AnalysisKind::Peaks
        );
        assert_eq!(
            graph
                .render_control((4, 0))
                .unwrap()
                .value_at(FramePosition::new(0)),
            1.0
        );
        let mut wrong = AudioGraph::default();
        wrong
            .add_node(1, AudioOp::Source(Arc::new(input())), 0, 1)
            .unwrap();
        wrong
            .add_node(
                2,
                AudioOp::Analyze(AnalysisNodeSpec::Peaks { range: None }),
                1,
                1,
            )
            .unwrap();
        wrong
            .add_node(
                3,
                AudioOp::AnalysisToControl {
                    source: AnalysisKind::Levels,
                    channel: 0,
                    field: AnalysisControlField::RmsLinear,
                },
                1,
                1,
            )
            .unwrap();
        wrong.connect(1, 0, 2, 0).unwrap();
        assert_eq!(wrong.connect(2, 0, 3, 0), Err(GraphError::TypeMismatch));
    }

    #[test]
    fn peak_normalization_emits_two_typed_cached_outputs_once() {
        let mut graph = AudioGraph::default();
        graph
            .add_node(1, AudioOp::Source(Arc::new(input())), 0, 1)
            .unwrap();
        graph
            .add_node(
                2,
                AudioOp::PeakNormalize {
                    target_peak: Sample::from_raw(1 << 27),
                },
                1,
                2,
            )
            .unwrap();
        graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(
            graph.effective_reproducibility((2, 1)),
            Ok(Reproducibility::Exact)
        );
        let mut cache = MemoryRenderCache::default();
        let output = graph
            .render_cached((2, 0), sample_rate(), "native-v1", &mut cache)
            .unwrap();
        assert_eq!(
            output.buffer().channel(0).unwrap(),
            &[
                Sample::from_raw(1 << 27),
                Sample::from_raw(1 << 26),
                Sample::from_raw(-(1 << 27)),
            ]
        );
        let first = graph
            .render_analysis_cached((2, 1), sample_rate(), "native-v1", &mut cache)
            .unwrap();
        assert_eq!(first.kind(), AnalysisKind::PeakNormalization);
        let info = match first.as_ref() {
            AnalysisData::PeakNormalization(info) => info,
            _ => panic!("wrong analysis output"),
        };
        assert_eq!(info.source_peak_absolute_raw, Q28_SCALE as u64);
        let stats = cache.stats();
        let repeated = graph
            .render_analysis_cached((2, 1), sample_rate(), "native-v1", &mut cache)
            .unwrap();
        assert_eq!(first.canonical_hash(), repeated.canonical_hash());
        assert_eq!(cache.stats().renders, stats.renders);
        assert!(cache.stats().hits > stats.hits);
    }

    #[test]
    fn analysis_results_are_cached_by_input_and_analysis_parameters() {
        let make_graph = |fft_size| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(Arc::new(input())), 0, 1)
                .unwrap();
            graph
                .add_node(
                    2,
                    AudioOp::Analyze(AnalysisNodeSpec::Spectrum {
                        sample_rate: sample_rate(),
                        channel: 0,
                        range: None,
                        fft_size,
                        window: AnalysisWindow::PeriodicHann,
                    }),
                    1,
                    1,
                )
                .unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
        };
        let first_graph = make_graph(8);
        let changed_graph = make_graph(4);
        assert_eq!(
            first_graph.effective_reproducibility((2, 0)),
            Ok(Reproducibility::Pure)
        );
        let uncached = first_graph.render_analysis((2, 0)).unwrap();
        let mut cache = MemoryRenderCache::default();
        let cached = first_graph
            .render_analysis_cached((2, 0), sample_rate(), "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*uncached, *cached);
        let before_repeat = cache.stats();
        first_graph
            .render_analysis_cached((2, 0), sample_rate(), "native-v1", &mut cache)
            .unwrap();
        assert!(cache.stats().hits > before_repeat.hits);
        let before_changed = cache.stats();
        let changed = changed_graph
            .render_analysis_cached((2, 0), sample_rate(), "native-v1", &mut cache)
            .unwrap();
        assert!(cache.stats().misses > before_changed.misses);
        assert_ne!(cached.canonical_hash(), changed.canonical_hash());
    }

    #[test]
    fn audio_pad_appends_exact_zeros_preserves_position_and_keys_tail_extent() {
        let source = PositionedAudio::new(
            FramePosition::new(7),
            AudioBuffer::from_channels(vec![
                vec![Sample::ONE, Sample::NEG_ONE],
                vec![Sample::from_raw(1), Sample::from_raw(-1)],
            ])
            .unwrap(),
        )
        .unwrap();
        let make_graph = |tail_frames| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(Arc::new(source.clone())), 0, 1)
                .unwrap();
            graph
                .add_node(
                    2,
                    AudioOp::AudioPad {
                        tail_frames: FrameCount::new(tail_frames),
                    },
                    1,
                    1,
                )
                .unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
        };
        let mut cache = MemoryRenderCache::default();
        let padded = make_graph(3)
            .render_cached(
                (2, 0),
                SampleRate::new(48_000).unwrap(),
                "native-v1",
                &mut cache,
            )
            .unwrap();
        assert_eq!(padded.start(), FramePosition::new(7));
        assert_eq!(padded.buffer().frame_count(), 5);
        assert_eq!(padded.buffer().channel_count(), 2);
        assert_eq!(
            padded.buffer().channel(0).unwrap(),
            &[
                Sample::ONE,
                Sample::NEG_ONE,
                Sample::SILENCE,
                Sample::SILENCE,
                Sample::SILENCE
            ]
        );
        assert_eq!(
            padded.buffer().channel(1).unwrap(),
            &[
                Sample::from_raw(1),
                Sample::from_raw(-1),
                Sample::SILENCE,
                Sample::SILENCE,
                Sample::SILENCE
            ]
        );
        let misses = cache.stats().misses;
        let zero_pad = make_graph(0)
            .render_cached(
                (2, 0),
                SampleRate::new(48_000).unwrap(),
                "native-v1",
                &mut cache,
            )
            .unwrap();
        assert_eq!(zero_pad.as_ref(), &source);
        assert!(cache.stats().misses > misses);
    }
}

#[cfg(test)]
mod m4_4_dynamics_tests {
    use super::*;

    fn rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn control(value: f64) -> ControlSignal {
        ControlSignal::constant(value).unwrap()
    }

    fn positioned(samples: &[f64], start: i64) -> PositionedAudio {
        let samples = samples
            .iter()
            .map(|value| Sample::from_f64(*value).unwrap())
            .collect();
        PositionedAudio::new(
            FramePosition::new(start),
            AudioBuffer::from_channels(vec![samples]).unwrap(),
        )
        .unwrap()
    }

    fn run_filter(
        kind: BiquadKind,
        samples: &[f64],
        frequency: f64,
        q: f64,
        gain_db: f64,
    ) -> Vec<f64> {
        biquad(
            &positioned(samples, -3),
            &control(frequency),
            &control(q),
            &control(gain_db),
            &control(1.0),
            BiquadSpec {
                kind,
                sample_rate: rate(),
            },
        )
        .unwrap()
        .buffer()
        .channel(0)
        .unwrap()
        .iter()
        .map(|sample| sample.to_f64())
        .collect()
    }

    #[test]
    fn rbj_lowpass_coefficients_and_impulse_response_match_reference() {
        let c = biquad_coefficients(
            BiquadKind::LowPass,
            6_000.0,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
            1.0,
            rate(),
        )
        .unwrap();
        assert!((c.b0 - 0.0976310729378175).abs() < 1e-14);
        assert!((c.b1 - 0.195262145875635).abs() < 1e-14);
        assert!((c.a1 + 0.942809041582063).abs() < 1e-14);
        assert!((c.a2 - 1.0 / 3.0).abs() < 1e-14);
        let impulse = run_filter(
            BiquadKind::LowPass,
            &[1.0, 0.0, 0.0, 0.0],
            6_000.0,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
        );
        assert!((impulse[0] - c.b0).abs() < 2e-8);
        assert!((impulse[1] - (c.b1 - c.a1 * c.b0)).abs() < 2e-8);
    }

    #[test]
    fn biquad_frequency_and_eq_characteristics_are_sensible() {
        let dc = vec![0.25; 256];
        let low = run_filter(BiquadKind::LowPass, &dc, 2_000.0, 0.707, 0.0);
        let high = run_filter(BiquadKind::HighPass, &dc, 2_000.0, 0.707, 0.0);
        assert!((low[255] - 0.25).abs() < 2e-4);
        assert!(high[255].abs() < 2e-4);
        let tone: Vec<_> = (0..4096)
            .map(|i| (std::f64::consts::TAU * 1_000.0 * i as f64 / 48_000.0).sin() * 0.2)
            .collect();
        let plain = run_filter(BiquadKind::Peaking, &tone, 1_000.0, 1.0, 0.0);
        let boost = run_filter(BiquadKind::Peaking, &tone, 1_000.0, 1.0, 6.0);
        let cut = run_filter(BiquadKind::Peaking, &tone, 1_000.0, 1.0, -6.0);
        let rms = |xs: &[f64]| (xs[2048..].iter().map(|x| x * x).sum::<f64>() / 2048.0).sqrt();
        assert!(rms(&boost) > rms(&plain) * 1.8);
        assert!(rms(&cut) < rms(&plain) * 0.6);
        let notch = run_filter(BiquadKind::Notch, &tone, 1_000.0, 1.0, 0.0);
        let band = run_filter(BiquadKind::BandPass, &tone, 1_000.0, 1.0, 0.0);
        assert!(rms(&notch) < rms(&plain) * 0.15);
        assert!(rms(&band) > rms(&notch) * 3.0);
        let low_shelf = run_filter(BiquadKind::LowShelf, &dc, 1_000.0, 0.707, 6.0);
        let high_shelf = run_filter(BiquadKind::HighShelf, &dc, 1_000.0, 0.707, 6.0);
        assert!((low_shelf[255] / 0.25 - 10_f64.powf(6.0 / 20.0)).abs() < 2e-4);
        assert!((high_shelf[255] / 0.25 - 1.0).abs() < 2e-4);
        let headroom_dc = run_filter(BiquadKind::LowPass, &[2.0; 256], 2_000.0, 0.707, 0.0);
        assert!((headroom_dc[255] - 2.0).abs() < 2e-4);
        let high_tone: Vec<_> = (0..4096)
            .map(|i| (std::f64::consts::TAU * 10_000.0 * i as f64 / 48_000.0).sin() * 0.2)
            .collect();
        let low_shelf_high = run_filter(BiquadKind::LowShelf, &high_tone, 1_000.0, 0.707, 6.0);
        let high_shelf_high = run_filter(BiquadKind::HighShelf, &high_tone, 1_000.0, 0.707, 6.0);
        assert!((rms(&low_shelf_high) / rms(&high_tone) - 1.0).abs() < 2e-3);
        assert!((rms(&high_shelf_high) / rms(&high_tone) - 10_f64.powf(6.0 / 20.0)).abs() < 2e-3);
    }

    #[test]
    fn biquad_modulation_channels_empty_and_invalid_values() {
        let source = PositionedAudio::new(
            FramePosition::new(10),
            AudioBuffer::from_channels(vec![vec![Sample::ONE; 8], vec![Sample::SILENCE; 8]])
                .unwrap(),
        )
        .unwrap();
        let frequency = ControlSignal::samples(
            FramePosition::new(10),
            vec![
                500.0, 800.0, 1_000.0, 1_200.0, 1_500.0, 2_000.0, 2_500.0, 3_000.0,
            ],
        )
        .unwrap();
        let out = biquad(
            &source,
            &frequency,
            &control(0.707),
            &control(0.0),
            &control(1.0),
            BiquadSpec {
                kind: BiquadKind::LowPass,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert_eq!(out.start(), source.start());
        assert_eq!(out.buffer().channel_count(), 2);
        let static_frequency = biquad(
            &source,
            &control(500.0),
            &control(0.707),
            &control(0.0),
            &control(1.0),
            BiquadSpec {
                kind: BiquadKind::LowPass,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert_ne!(out.buffer(), static_frequency.buffer());
        assert!(
            out.buffer()
                .channel(0)
                .unwrap()
                .iter()
                .any(|s| s.raw() != 0)
        );
        assert!(
            out.buffer()
                .channel(1)
                .unwrap()
                .iter()
                .all(|s| s.raw() == 0)
        );
        let empty = positioned(&[], -100);
        assert_eq!(
            biquad(
                &empty,
                &control(500.0),
                &control(0.7),
                &control(0.0),
                &control(1.0),
                BiquadSpec {
                    kind: BiquadKind::LowPass,
                    sample_rate: rate()
                }
            )
            .unwrap()
            .buffer()
            .frame_count(),
            0
        );
        assert!(
            biquad(
                &source,
                &control(24_000.0),
                &control(1.0),
                &control(0.0),
                &control(1.0),
                BiquadSpec {
                    kind: BiquadKind::LowPass,
                    sample_rate: rate()
                }
            )
            .is_err()
        );
        assert!(
            biquad(
                &source,
                &control(500.0),
                &control(0.0),
                &control(0.0),
                &control(1.0),
                BiquadSpec {
                    kind: BiquadKind::LowPass,
                    sample_rate: rate()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn compressor_static_curve_knee_sidechain_and_shape() {
        assert_eq!(
            compression_gain_reduction(-20.0, -12.0, 4.0, Knee::Hard),
            0.0
        );
        assert!((compression_gain_reduction(-6.0, -12.0, 4.0, Knee::Hard) + 4.5).abs() < 1e-12);
        assert_eq!(
            compression_gain_reduction(-24.0, -20.0, 4.0, Knee::Soft { width_db: 8.0 }),
            0.0
        );
        assert!(
            (compression_gain_reduction(-20.0, -20.0, 4.0, Knee::Soft { width_db: 8.0 }) + 0.75)
                .abs()
                < 1e-12
        );
        let main = positioned(&[0.2, 0.2, 0.2, 0.2], 10);
        let identity = compressor(
            &main,
            None,
            &control(-6.0),
            &control(0.0),
            CompressorSpec {
                ratio: 1.0,
                attack: FrameCount::new(0),
                release: FrameCount::new(0),
                knee: Knee::Hard,
                lookahead: FrameCount::new(0),
                external_sidechain: false,
            },
        )
        .unwrap();
        assert_eq!(identity, main);
        let sidechain = positioned(&[0.0, 1.0, 0.0], 11);
        let compressed = compressor(
            &main,
            Some(&sidechain),
            &control(-12.0),
            &control(0.0),
            CompressorSpec {
                ratio: 4.0,
                attack: FrameCount::new(0),
                release: FrameCount::new(0),
                knee: Knee::Hard,
                lookahead: FrameCount::new(0),
                external_sidechain: true,
            },
        )
        .unwrap();
        assert_eq!(compressed.start(), main.start());
        assert_eq!(
            compressed.buffer().frame_count(),
            main.buffer().frame_count()
        );
        assert!((compressed.buffer().channel(0).unwrap()[0].to_f64() - 0.2).abs() < 2e-8);
        assert!(compressed.buffer().channel(0).unwrap()[1].to_f64() < 0.2);
        let stereo = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![
                vec![Sample::from_f64(0.8).unwrap(); 4],
                vec![Sample::from_f64(0.4).unwrap(); 4],
            ])
            .unwrap(),
        )
        .unwrap();
        let stereo_out = compressor(
            &stereo,
            None,
            &control(-18.0),
            &control(0.0),
            CompressorSpec {
                ratio: 4.0,
                attack: FrameCount::new(0),
                release: FrameCount::new(0),
                knee: Knee::Hard,
                lookahead: FrameCount::new(0),
                external_sidechain: false,
            },
        )
        .unwrap();
        assert!(
            (stereo_out.buffer().channel(0).unwrap()[0].to_f64()
                / stereo_out.buffer().channel(1).unwrap()[0].to_f64()
                - 2.0)
                .abs()
                < 1e-7
        );
        let empty = positioned(&[], 10);
        assert_eq!(
            compressor(
                &empty,
                None,
                &control(-18.0),
                &control(0.0),
                CompressorSpec {
                    ratio: 2.0,
                    attack: FrameCount::new(0),
                    release: FrameCount::new(0),
                    knee: Knee::Hard,
                    lookahead: FrameCount::new(0),
                    external_sidechain: false,
                },
            )
            .unwrap()
            .buffer()
            .frame_count(),
            0
        );
        assert!(
            compressor(
                &main,
                None,
                &control(0.0),
                &control(0.0),
                CompressorSpec {
                    ratio: 0.5,
                    attack: FrameCount::new(0),
                    release: FrameCount::new(0),
                    knee: Knee::Hard,
                    lookahead: FrameCount::new(0),
                    external_sidechain: false
                }
            )
            .is_err()
        );
        let release_source = positioned(&[0.8, 0.0, 0.4, 0.4], 0);
        let released = compressor(
            &release_source,
            None,
            &control(-12.0),
            &control(0.0),
            CompressorSpec {
                ratio: 4.0,
                attack: FrameCount::new(0),
                release: FrameCount::new(2),
                knee: Knee::Hard,
                lookahead: FrameCount::new(0),
                external_sidechain: false,
            },
        )
        .unwrap();
        assert!(
            released.buffer().channel(0).unwrap()[3].to_f64()
                > released.buffer().channel(0).unwrap()[2].to_f64()
        );
    }

    #[test]
    fn compressor_attack_release_and_lookahead_preserve_positions() {
        let main = positioned(&[0.8, 0.0, 0.0, 0.0], -2);
        let spec = CompressorSpec {
            ratio: 8.0,
            attack: FrameCount::new(0),
            release: FrameCount::new(2),
            knee: Knee::Hard,
            lookahead: FrameCount::new(2),
            external_sidechain: false,
        };
        let output = compressor(&main, None, &control(-12.0), &control(0.0), spec).unwrap();
        assert_eq!(output.start(), FramePosition::new(-2));
        assert_eq!(output.buffer().frame_count(), 4);
        assert!(output.buffer().channel(0).unwrap()[0].to_f64() < 0.8);
        assert_eq!(output.buffer().channel(0).unwrap()[1].raw(), 0);
        let zero_release = compressor(
            &main,
            None,
            &control(-12.0),
            &control(0.0),
            CompressorSpec {
                release: FrameCount::new(0),
                ..spec
            },
        )
        .unwrap();
        assert_eq!(zero_release.buffer().channel(0).unwrap()[1].raw(), 0);
        let smoothed = compressor(
            &positioned(&[0.8, 0.8, 0.8], 0),
            None,
            &control(-12.0),
            &control(0.0),
            CompressorSpec {
                attack: FrameCount::new(2),
                lookahead: FrameCount::new(0),
                ..spec
            },
        )
        .unwrap();
        assert!(
            smoothed.buffer().channel(0).unwrap()[1].to_f64()
                > smoothed.buffer().channel(0).unwrap()[2].to_f64()
        );
        assert!(
            compressor(
                &main,
                None,
                &control(-12.0),
                &control(0.0),
                CompressorSpec {
                    lookahead: FrameCount::new(u64::MAX),
                    ..spec
                }
            )
            .is_err()
        );
    }

    #[test]
    fn limiter_enforces_sample_ceiling_without_delay_and_handles_empty() {
        let input = positioned(&[2.0, -2.0, 0.1], 55);
        let ceiling = 10_f64.powf(-6.0 / 20.0);
        let out = limiter(
            &input,
            LimiterSpec {
                ceiling_dbfs: -6.0,
                lookahead: FrameCount::new(2),
                release: FrameCount::new(0),
            },
        )
        .unwrap();
        assert_eq!(out.start(), input.start());
        assert_eq!(out.buffer().frame_count(), 3);
        assert!(
            out.buffer()
                .channel(0)
                .unwrap()
                .iter()
                .all(|s| s.to_f64().abs() <= ceiling)
        );
        let empty = positioned(&[], -5);
        assert_eq!(
            limiter(
                &empty,
                LimiterSpec {
                    ceiling_dbfs: -1.0,
                    lookahead: FrameCount::new(8),
                    release: FrameCount::new(4)
                }
            )
            .unwrap()
            .buffer()
            .frame_count(),
            0
        );
    }

    #[test]
    fn dynamics_graph_is_typed_pure_and_cache_sensitive() {
        let source_audio = Arc::new(positioned(&[0.2, 0.4, 0.1], 0));
        let mut graph = AudioGraph::default();
        graph
            .add_node(1, AudioOp::Source(source_audio), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::ControlSource(control(1_000.0)), 0, 1)
            .unwrap();
        graph
            .add_node(3, AudioOp::ControlSource(control(0.707)), 0, 1)
            .unwrap();
        graph
            .add_node(4, AudioOp::ControlSource(control(0.0)), 0, 1)
            .unwrap();
        graph
            .add_node(5, AudioOp::ControlSource(control(1.0)), 0, 1)
            .unwrap();
        graph
            .add_node(
                6,
                AudioOp::Biquad(BiquadSpec {
                    kind: BiquadKind::LowPass,
                    sample_rate: rate(),
                }),
                5,
                1,
            )
            .unwrap();
        for (source, input) in [(1, 0), (2, 1), (3, 2), (4, 3), (5, 4)] {
            graph.connect(source, 0, 6, input).unwrap();
        }
        assert_eq!(
            graph.intrinsic_reproducibility(6),
            Ok(Reproducibility::Pure)
        );
        let mut cache = MemoryRenderCache::default();
        let a = graph
            .render_cached((6, 0), rate(), "native", &mut cache)
            .unwrap();
        let initial_stats = cache.stats();
        let b = graph
            .render_cached((6, 0), rate(), "native", &mut cache)
            .unwrap();
        assert_eq!(*a, *b);
        assert!(cache.stats().hits > initial_stats.hits);
        assert!(graph.connect(1, 0, 6, 1).is_err());
    }

    #[test]
    fn compressor_limiter_graph_ports_and_parameter_cache_keys() {
        let make_graph = |threshold: f64| {
            let mut graph = AudioGraph::default();
            graph
                .add_node(
                    1,
                    AudioOp::Source(Arc::new(positioned(&[0.8, 0.0, 0.8], 4))),
                    0,
                    1,
                )
                .unwrap();
            graph
                .add_node(2, AudioOp::ControlSource(control(threshold)), 0, 1)
                .unwrap();
            graph
                .add_node(3, AudioOp::ControlSource(control(0.0)), 0, 1)
                .unwrap();
            graph
                .add_node(
                    4,
                    AudioOp::Compressor(CompressorSpec {
                        ratio: 4.0,
                        attack: FrameCount::new(0),
                        release: FrameCount::new(2),
                        knee: Knee::Hard,
                        lookahead: FrameCount::new(1),
                        external_sidechain: false,
                    }),
                    3,
                    1,
                )
                .unwrap();
            graph
                .add_node(
                    5,
                    AudioOp::Limiter(LimiterSpec {
                        ceiling_dbfs: -3.0,
                        lookahead: FrameCount::new(1),
                        release: FrameCount::new(2),
                    }),
                    1,
                    1,
                )
                .unwrap();
            graph.connect(1, 0, 4, 0).unwrap();
            graph.connect(2, 0, 4, 1).unwrap();
            graph.connect(3, 0, 4, 2).unwrap();
            graph.connect(4, 0, 5, 0).unwrap();
            graph
        };
        let mut first = make_graph(-12.0);
        let second = make_graph(-30.0);
        assert!(
            first
                .add_node(
                    99,
                    AudioOp::Compressor(CompressorSpec {
                        ratio: 2.0,
                        attack: FrameCount::new(0),
                        release: FrameCount::new(0),
                        knee: Knee::Hard,
                        lookahead: FrameCount::new(0),
                        external_sidechain: true,
                    }),
                    3,
                    1
                )
                .is_err()
        );
        assert_eq!(
            first.effective_reproducibility((5, 0)),
            Ok(Reproducibility::Pure)
        );
        let mut cache = MemoryRenderCache::default();
        let high_threshold = first
            .render_cached((5, 0), rate(), "native", &mut cache)
            .unwrap();
        let misses = cache.stats().misses;
        let low_threshold = second
            .render_cached((5, 0), rate(), "native", &mut cache)
            .unwrap();
        assert!(cache.stats().misses > misses);
        assert_ne!(*high_threshold, *low_threshold);
        let hits = cache.stats().hits;
        let repeated = first
            .render_cached((5, 0), rate(), "native", &mut cache)
            .unwrap();
        assert_eq!(*repeated, *high_threshold);
        assert!(cache.stats().hits > hits);
    }
}
