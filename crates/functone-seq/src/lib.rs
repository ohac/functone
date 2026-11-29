//! Portable musical-time, tuning, and note-sequence utilities.
//!
//! This crate maps musical coordinates to the integer sample-frame timeline;
//! `functone-core` itself remains free of musical concepts.

use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};
use functone_dsp::{Reproducibility, mix};
use std::cmp::Ordering;

pub mod midi;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RationalError {
    ZeroDenominator,
    DivisionByZero,
    NonPositive,
    Overflow,
}

/// A normalized signed rational with a strictly positive denominator.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Rational {
    numerator: i64,
    denominator: u64,
}

impl Rational {
    pub fn new(numerator: i64, denominator: u64) -> Result<Self, RationalError> {
        if denominator == 0 {
            return Err(RationalError::ZeroDenominator);
        }
        Self::from_wide(numerator as i128, denominator as u128)
    }

    pub const fn zero() -> Self {
        Self {
            numerator: 0,
            denominator: 1,
        }
    }

    pub const fn one() -> Self {
        Self {
            numerator: 1,
            denominator: 1,
        }
    }

    pub const fn numerator(self) -> i64 {
        self.numerator
    }

    pub const fn denominator(self) -> u64 {
        self.denominator
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, RationalError> {
        let left = (self.numerator as i128)
            .checked_mul(rhs.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let right = (rhs.numerator as i128)
            .checked_mul(self.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let numerator = left.checked_add(right).ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        Self::from_wide(numerator, denominator)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, RationalError> {
        let left = (self.numerator as i128)
            .checked_mul(rhs.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let right = (rhs.numerator as i128)
            .checked_mul(self.denominator as i128)
            .ok_or(RationalError::Overflow)?;
        let numerator = left.checked_sub(right).ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        Self::from_wide(numerator, denominator)
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, RationalError> {
        let numerator = (self.numerator as i128)
            .checked_mul(rhs.numerator as i128)
            .ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        Self::from_wide(numerator, denominator)
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, RationalError> {
        if rhs.numerator == 0 {
            return Err(RationalError::DivisionByZero);
        }
        let numerator_magnitude = (self.numerator.unsigned_abs() as u128)
            .checked_mul(rhs.denominator as u128)
            .ok_or(RationalError::Overflow)?;
        let denominator = (self.denominator as u128)
            .checked_mul(rhs.numerator.unsigned_abs() as u128)
            .ok_or(RationalError::Overflow)?;
        let numerator = if (self.numerator < 0) != (rhs.numerator < 0) {
            -(i128::try_from(numerator_magnitude).map_err(|_| RationalError::Overflow)?)
        } else {
            i128::try_from(numerator_magnitude).map_err(|_| RationalError::Overflow)?
        };
        Self::from_wide(numerator, denominator)
    }

    pub fn cmp_checked(self, rhs: Self) -> Ordering {
        let left = self.numerator as i128 * rhs.denominator as i128;
        let right = rhs.numerator as i128 * self.denominator as i128;
        left.cmp(&right)
    }

    fn from_wide(numerator: i128, denominator: u128) -> Result<Self, RationalError> {
        if denominator == 0 {
            return Err(RationalError::ZeroDenominator);
        }
        if numerator == 0 {
            return Ok(Self::zero());
        }
        let divisor = gcd_u128(numerator.unsigned_abs(), denominator);
        let magnitude = numerator.unsigned_abs() / divisor;
        let reduced_numerator = if numerator < 0 {
            if magnitude == (1_u128 << 127) {
                i128::MIN
            } else {
                -i128::try_from(magnitude).map_err(|_| RationalError::Overflow)?
            }
        } else {
            i128::try_from(magnitude).map_err(|_| RationalError::Overflow)?
        };
        let reduced_denominator = denominator / divisor;
        Ok(Self {
            numerator: i64::try_from(reduced_numerator).map_err(|_| RationalError::Overflow)?,
            denominator: u64::try_from(reduced_denominator).map_err(|_| RationalError::Overflow)?,
        })
    }
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a.max(1)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct BeatPosition(Rational);

impl BeatPosition {
    pub const fn new(value: Rational) -> Self {
        Self(value)
    }

    pub const fn zero() -> Self {
        Self(Rational::zero())
    }

    pub const fn rational(self) -> Rational {
        self.0
    }

    pub fn checked_add(self, duration: BeatDuration) -> Result<Self, RationalError> {
        Ok(Self(self.0.checked_add(duration.0)?))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct BeatDuration(Rational);

impl BeatDuration {
    pub fn new(value: Rational) -> Result<Self, RationalError> {
        if value.numerator <= 0 {
            return Err(RationalError::NonPositive);
        }
        Ok(Self(value))
    }

    pub const fn rational(self) -> Rational {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Bpm(Rational);

impl Bpm {
    pub fn new(value: Rational) -> Result<Self, TempoError> {
        if value.numerator <= 0 {
            return Err(TempoError::InvalidBpm);
        }
        Ok(Self(value))
    }

    pub const fn rational(self) -> Rational {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TempoChange {
    pub at: BeatPosition,
    pub bpm: Bpm,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TempoError {
    InvalidBpm,
    UnorderedChanges,
    Arithmetic(RationalError),
    FrameOverflow,
    NegativeDuration,
}

impl From<RationalError> for TempoError {
    fn from(value: RationalError) -> Self {
        Self::Arithmetic(value)
    }
}

/// Piecewise-constant rational BPM map. The base BPM applies before the first
/// change; each change applies from its beat onward. Beat 0 is frame 0.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TempoMap {
    sample_rate: SampleRate,
    base_bpm: Bpm,
    changes: Vec<TempoChange>,
}

impl TempoMap {
    pub fn new(
        sample_rate: SampleRate,
        base_bpm: Bpm,
        changes: Vec<TempoChange>,
    ) -> Result<Self, TempoError> {
        if changes
            .windows(2)
            .any(|pair| pair[0].at.rational().cmp_checked(pair[1].at.rational()) != Ordering::Less)
        {
            return Err(TempoError::UnorderedChanges);
        }
        Ok(Self {
            sample_rate,
            base_bpm,
            changes,
        })
    }

    pub const fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    pub const fn reproducibility(&self) -> Reproducibility {
        Reproducibility::Exact
    }

    pub fn changes(&self) -> &[TempoChange] {
        &self.changes
    }

    pub const fn base_bpm(&self) -> Bpm {
        self.base_bpm
    }

    pub fn frame_at(&self, position: BeatPosition) -> Result<FramePosition, TempoError> {
        if position.rational().numerator == 0 {
            return Ok(FramePosition::new(0));
        }
        let elapsed_frames = if position.rational().numerator > 0 {
            self.integrate_forward(Rational::zero(), position.rational())?
        } else {
            let positive = self.integrate_forward(position.rational(), Rational::zero())?;
            Rational::from_wide(-(positive.numerator as i128), positive.denominator as u128)?
        };
        let rounded = round_nearest_even(elapsed_frames)?;
        let frame = i64::try_from(rounded).map_err(|_| TempoError::FrameOverflow)?;
        Ok(FramePosition::new(frame))
    }

    /// Converts an interval by independently mapping both absolute endpoints.
    pub fn frames_between(
        &self,
        start: BeatPosition,
        end: BeatPosition,
    ) -> Result<FrameCount, TempoError> {
        if end.rational().cmp_checked(start.rational()) == Ordering::Less {
            return Err(TempoError::NegativeDuration);
        }
        let start_frame = self.frame_at(start)?.get() as i128;
        let end_frame = self.frame_at(end)?.get() as i128;
        let count = end_frame
            .checked_sub(start_frame)
            .ok_or(TempoError::FrameOverflow)?;
        Ok(FrameCount::new(
            u64::try_from(count).map_err(|_| TempoError::FrameOverflow)?,
        ))
    }

    fn integrate_forward(&self, start: Rational, end: Rational) -> Result<Rational, TempoError> {
        if start.cmp_checked(end) != Ordering::Less {
            return Ok(Rational::zero());
        }
        let mut cursor = start;
        let mut total = Rational::zero();
        for change in &self.changes {
            let beat = change.at.rational();
            if beat.cmp_checked(start) != Ordering::Greater
                || beat.cmp_checked(end) != Ordering::Less
            {
                continue;
            }
            let bpm = self.bpm_at(cursor);
            total = total.checked_add(self.segment_frames(cursor, beat, bpm)?)?;
            cursor = beat;
        }
        total
            .checked_add(self.segment_frames(cursor, end, self.bpm_at(cursor))?)
            .map_err(Into::into)
    }

    fn bpm_at(&self, position: Rational) -> Bpm {
        self.changes
            .iter()
            .take_while(|change| change.at.rational().cmp_checked(position) != Ordering::Greater)
            .last()
            .map(|change| change.bpm)
            .unwrap_or(self.base_bpm)
    }

    fn segment_frames(
        &self,
        start: Rational,
        end: Rational,
        bpm: Bpm,
    ) -> Result<Rational, TempoError> {
        let beats = end.checked_sub(start)?;
        let frame_rate_per_beat = Rational::new(
            (self.sample_rate.get() as i64)
                .checked_mul(60)
                .ok_or(TempoError::FrameOverflow)?,
            1,
        )?
        .checked_div(bpm.0)?;
        beats.checked_mul(frame_rate_per_beat).map_err(Into::into)
    }
}

fn round_nearest_even(value: Rational) -> Result<i128, TempoError> {
    let numerator = value.numerator as i128;
    let denominator = value.denominator as i128;
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let twice_remainder = remainder.unsigned_abs() * 2;
    let den = denominator as u128;
    let round_away =
        twice_remainder > den || (twice_remainder == den && quotient.rem_euclid(2) != 0);
    if !round_away {
        return Ok(quotient);
    }
    if numerator < 0 {
        quotient.checked_sub(1).ok_or(TempoError::FrameOverflow)
    } else {
        quotient.checked_add(1).ok_or(TempoError::FrameOverflow)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuningError {
    InvalidReferenceFrequency,
    InvalidPeriodRatio,
    InvalidRatios,
    NoDivisions,
    Allocation,
    FrequencyOverflow,
}

/// Repeating ratio scale anchored at one absolute signed degree.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    reference_hz: f64,
    reference_degree: i64,
    ratios: Vec<f64>,
    period_ratio: f64,
}

impl Tuning {
    pub fn new(
        reference_hz: f64,
        reference_degree: i64,
        ratios: Vec<f64>,
        period_ratio: f64,
    ) -> Result<Self, TuningError> {
        if !reference_hz.is_finite() || reference_hz <= 0.0 {
            return Err(TuningError::InvalidReferenceFrequency);
        }
        if !period_ratio.is_finite() || period_ratio <= 1.0 {
            return Err(TuningError::InvalidPeriodRatio);
        }
        if ratios.is_empty()
            || ratios[0] != 1.0
            || ratios
                .iter()
                .any(|ratio| !ratio.is_finite() || *ratio <= 0.0)
            || ratios.iter().any(|ratio| *ratio >= period_ratio)
            || ratios.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(TuningError::InvalidRatios);
        }
        Ok(Self {
            reference_hz,
            reference_degree,
            ratios,
            period_ratio,
        })
    }

    pub fn equal_divisions(
        reference_hz: f64,
        reference_degree: i64,
        period_ratio: f64,
        divisions: usize,
    ) -> Result<Self, TuningError> {
        if !reference_hz.is_finite() || reference_hz <= 0.0 {
            return Err(TuningError::InvalidReferenceFrequency);
        }
        if !period_ratio.is_finite() || period_ratio <= 1.0 {
            return Err(TuningError::InvalidPeriodRatio);
        }
        if divisions == 0 {
            return Err(TuningError::NoDivisions);
        }
        let mut ratios = Vec::new();
        ratios
            .try_reserve_exact(divisions)
            .map_err(|_| TuningError::Allocation)?;
        for index in 0..divisions {
            ratios.push(period_ratio.powf(index as f64 / divisions as f64));
        }
        Self::new(reference_hz, reference_degree, ratios, period_ratio)
    }

    pub fn frequency_for_degree(&self, degree: i64) -> Result<f64, TuningError> {
        let step_count =
            i128::try_from(self.ratios.len()).map_err(|_| TuningError::FrequencyOverflow)?;
        let relative = degree as i128 - self.reference_degree as i128;
        let period = relative.div_euclid(step_count);
        let ratio_index = relative.rem_euclid(step_count) as usize;
        let frequency =
            self.reference_hz * self.period_ratio.powf(period as f64) * self.ratios[ratio_index];
        if !frequency.is_finite() || frequency <= 0.0 {
            return Err(TuningError::FrequencyOverflow);
        }
        Ok(frequency)
    }

    pub const fn reproducibility(&self) -> Reproducibility {
        Reproducibility::Pure
    }

    pub fn ratios(&self) -> &[f64] {
        &self.ratios
    }

    pub const fn period_ratio(&self) -> f64 {
        self.period_ratio
    }

    pub const fn reference_hz(&self) -> f64 {
        self.reference_hz
    }

    pub const fn reference_degree(&self) -> i64 {
        self.reference_degree
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pitch {
    ScaleDegree(i64),
    Hertz(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteEvent {
    start: BeatPosition,
    note_duration: BeatDuration,
    gate_duration: BeatDuration,
    pitch: Pitch,
    amplitude: f64,
}

impl NoteEvent {
    pub fn new(
        start: BeatPosition,
        note_duration: BeatDuration,
        gate_duration: BeatDuration,
        pitch: Pitch,
        amplitude: f64,
    ) -> Result<Self, SequenceError> {
        if gate_duration.0.cmp_checked(note_duration.0) == Ordering::Greater {
            return Err(SequenceError::GateLongerThanNote);
        }
        if !amplitude.is_finite() {
            return Err(SequenceError::InvalidAmplitude);
        }
        if let Pitch::Hertz(hz) = pitch {
            if !hz.is_finite() || hz <= 0.0 {
                return Err(SequenceError::InvalidFrequency);
            }
        }
        Ok(Self {
            start,
            note_duration,
            gate_duration,
            pitch,
            amplitude,
        })
    }

    pub const fn start(&self) -> BeatPosition {
        self.start
    }
    pub const fn note_duration(&self) -> BeatDuration {
        self.note_duration
    }
    pub const fn gate_duration(&self) -> BeatDuration {
        self.gate_duration
    }
    pub const fn pitch(&self) -> Pitch {
        self.pitch
    }
    pub const fn amplitude(&self) -> f64 {
        self.amplitude
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SequenceError {
    GateLongerThanNote,
    InvalidAmplitude,
    InvalidFrequency,
    Arithmetic(RationalError),
    Tempo(TempoError),
    Tuning(TuningError),
}

impl From<RationalError> for SequenceError {
    fn from(value: RationalError) -> Self {
        Self::Arithmetic(value)
    }
}

impl From<TempoError> for SequenceError {
    fn from(value: TempoError) -> Self {
        Self::Tempo(value)
    }
}

impl From<TuningError> for SequenceError {
    fn from(value: TuningError) -> Self {
        Self::Tuning(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScheduledNote {
    pub start_frame: FramePosition,
    pub note_end_frame: FramePosition,
    pub gate_end_frame: FramePosition,
    pub frequency_hz: f64,
    pub amplitude: f64,
    /// Includes Pure when the pitch was resolved through a floating-point tuning.
    pub reproducibility: Reproducibility,
}

impl ScheduledNote {
    pub fn note_duration_frames(self) -> FrameCount {
        FrameCount::new((self.note_end_frame.get() as i128 - self.start_frame.get() as i128) as u64)
    }

    pub fn gate_duration_frames(self) -> FrameCount {
        FrameCount::new((self.gate_end_frame.get() as i128 - self.start_frame.get() as i128) as u64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteSequence {
    events: Vec<NoteEvent>,
}

impl NoteSequence {
    pub fn new(events: Vec<NoteEvent>) -> Self {
        Self { events }
    }

    pub fn events(&self) -> &[NoteEvent] {
        &self.events
    }

    pub fn plan(
        &self,
        tempo: &TempoMap,
        tuning: &Tuning,
    ) -> Result<Vec<ScheduledNote>, SequenceError> {
        self.events
            .iter()
            .map(|event| {
                let note_end = event.start.checked_add(event.note_duration)?;
                let gate_end = event.start.checked_add(event.gate_duration)?;
                let frequency_hz = match event.pitch {
                    Pitch::ScaleDegree(degree) => tuning.frequency_for_degree(degree)?,
                    Pitch::Hertz(hz) if hz.is_finite() && hz > 0.0 => hz,
                    Pitch::Hertz(_) => return Err(SequenceError::InvalidFrequency),
                };
                Ok(ScheduledNote {
                    start_frame: tempo.frame_at(event.start)?,
                    note_end_frame: tempo.frame_at(note_end)?,
                    gate_end_frame: tempo.frame_at(gate_end)?,
                    frequency_hz,
                    amplitude: event.amplitude,
                    reproducibility: match event.pitch {
                        Pitch::ScaleDegree(_) => tuning.reproducibility(),
                        Pitch::Hertz(_) => Reproducibility::Exact,
                    },
                })
            })
            .collect()
    }

    /// Renders each event with an independent voice callback. Callback audio is
    /// positioned relative to its note onset; negative relative positions and
    /// buffers extending beyond gate/note end are retained. The final voice
    /// set is summed through the existing explicit Q4.28 Mix Matrix.
    pub fn render_with<E, F>(
        &self,
        tempo: &TempoMap,
        tuning: &Tuning,
        output_channels: usize,
        mut render_voice: F,
    ) -> Result<RenderedSequence, RenderError<E>>
    where
        F: FnMut(ScheduledNote) -> Result<RenderedVoice, E>,
    {
        if output_channels == 0 {
            return Err(RenderError::NoOutputChannels);
        }
        let plans = self.plan(tempo, tuning).map_err(RenderError::Plan)?;
        if plans.is_empty() {
            return Ok(RenderedSequence {
                audio: PositionedAudio::new(
                    FramePosition::new(0),
                    AudioBuffer::silence(output_channels, 0)
                        .map_err(|_| RenderError::MixFailure)?,
                )
                .ok_or(RenderError::MixFailure)?,
                reproducibility: Reproducibility::Exact,
            });
        }
        let mut positioned = Vec::with_capacity(plans.len());
        let mut reproducibility = Reproducibility::Exact;
        for plan in plans {
            let voice = render_voice(plan).map_err(RenderError::Voice)?;
            reproducibility = reproducibility
                .max(plan.reproducibility)
                .max(voice.reproducibility);
            let relative_audio = voice.audio;
            if relative_audio.buffer().channel_count() != output_channels {
                return Err(RenderError::ChannelMismatch);
            }
            let absolute_start =
                plan.start_frame.get() as i128 + relative_audio.start().get() as i128;
            let absolute_start =
                i64::try_from(absolute_start).map_err(|_| RenderError::FrameOverflow)?;
            positioned.push(
                PositionedAudio::new(
                    FramePosition::new(absolute_start),
                    relative_audio.buffer().clone(),
                )
                .ok_or(RenderError::FrameOverflow)?,
            );
        }
        let columns = positioned
            .len()
            .checked_mul(output_channels)
            .ok_or(RenderError::MixFailure)?;
        let mut matrix = vec![vec![Sample::SILENCE; columns]; output_channels];
        for voice in 0..positioned.len() {
            for (channel, row) in matrix.iter_mut().enumerate() {
                row[voice * output_channels + channel] = Sample::ONE;
            }
        }
        Ok(RenderedSequence {
            audio: mix(&positioned, &matrix).map_err(|_| RenderError::MixFailure)?,
            reproducibility,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenderedVoice {
    pub audio: PositionedAudio,
    pub reproducibility: Reproducibility,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenderedSequence {
    pub audio: PositionedAudio,
    pub reproducibility: Reproducibility,
}

#[derive(Debug, PartialEq)]
pub enum RenderError<E> {
    NoOutputChannels,
    Plan(SequenceError),
    Voice(E),
    ChannelMismatch,
    FrameOverflow,
    MixFailure,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(numerator: i64, denominator: u64) -> Rational {
        Rational::new(numerator, denominator).unwrap()
    }

    fn bpm(numerator: i64, denominator: u64) -> Bpm {
        Bpm::new(r(numerator, denominator)).unwrap()
    }

    fn beat(numerator: i64, denominator: u64) -> BeatPosition {
        BeatPosition::new(r(numerator, denominator))
    }

    fn duration(numerator: i64, denominator: u64) -> BeatDuration {
        BeatDuration::new(r(numerator, denominator)).unwrap()
    }

    #[test]
    fn rational_operations_normalize_and_check_invalid_inputs() {
        assert_eq!(r(2, 4), r(1, 2));
        assert_eq!(r(-6, 8), r(-3, 4));
        assert_eq!(r(1, 3).checked_add(r(1, 6)).unwrap(), r(1, 2));
        assert_eq!(r(1, 3).checked_sub(r(1, 2)).unwrap(), r(-1, 6));
        assert_eq!(r(-2, 3).checked_mul(r(9, 4)).unwrap(), r(-3, 2));
        assert_eq!(r(-3, 2).checked_div(r(9, 4)).unwrap(), r(-2, 3));
        assert_eq!(Rational::new(1, 0), Err(RationalError::ZeroDenominator));
        assert_eq!(
            r(1, 2).checked_div(Rational::zero()),
            Err(RationalError::DivisionByZero)
        );
        assert_eq!(
            r(i64::MAX, 1).checked_add(Rational::one()),
            Err(RationalError::Overflow)
        );
        assert_eq!(
            r(1, u64::MAX).checked_mul(r(1, u64::MAX)),
            Err(RationalError::Overflow)
        );
        assert_eq!(
            Rational::from_wide(i128::MIN, 1_u128 << 127).unwrap(),
            r(-1, 1)
        );
        assert!(BeatDuration::new(r(0, 1)).is_err());
        assert!(Bpm::new(r(-1, 1)).is_err());
    }

    #[test]
    fn tempo_changes_integrate_across_segments_and_support_negative_beats() {
        let tempo = TempoMap::new(
            SampleRate::new(48_000).unwrap(),
            bpm(120, 1),
            vec![
                TempoChange {
                    at: beat(1, 2),
                    bpm: bpm(60, 1),
                },
                TempoChange {
                    at: beat(2, 1),
                    bpm: bpm(90, 1),
                },
            ],
        )
        .unwrap();
        assert_eq!(tempo.frame_at(beat(0, 1)).unwrap().get(), 0);
        assert_eq!(tempo.frame_at(beat(1, 2)).unwrap().get(), 12_000);
        assert_eq!(tempo.frame_at(beat(1, 1)).unwrap().get(), 36_000);
        assert_eq!(tempo.frame_at(beat(2, 1)).unwrap().get(), 84_000);
        assert_eq!(tempo.frame_at(beat(3, 1)).unwrap().get(), 116_000);
        assert_eq!(tempo.frame_at(beat(-1, 1)).unwrap().get(), -24_000);
        assert_eq!(
            tempo.frames_between(beat(1, 2), beat(1, 1)).unwrap().get(),
            24_000
        );
        assert_eq!(
            tempo.frames_between(beat(1, 1), beat(1, 2)),
            Err(TempoError::NegativeDuration)
        );
        assert_eq!(
            TempoMap::new(
                SampleRate::new(48_000).unwrap(),
                bpm(120, 1),
                vec![
                    TempoChange {
                        at: beat(1, 1),
                        bpm: bpm(100, 1)
                    },
                    TempoChange {
                        at: beat(1, 1),
                        bpm: bpm(90, 1)
                    },
                ]
            ),
            Err(TempoError::UnorderedChanges)
        );
        let negative_change = TempoMap::new(
            SampleRate::new(48_000).unwrap(),
            bpm(120, 1),
            vec![TempoChange {
                at: beat(-1, 1),
                bpm: bpm(60, 1),
            }],
        )
        .unwrap();
        assert_eq!(
            negative_change.frame_at(beat(-1, 1)).unwrap().get(),
            -48_000
        );
        assert_eq!(
            negative_change.frame_at(beat(-2, 1)).unwrap().get(),
            -72_000
        );
    }

    #[test]
    fn absolute_tempo_mapping_rounds_nearest_even_for_both_signs() {
        let tempo = TempoMap::new(SampleRate::new(1).unwrap(), bpm(60, 1), vec![]).unwrap();
        assert_eq!(tempo.frame_at(beat(1, 2)).unwrap().get(), 0);
        assert_eq!(tempo.frame_at(beat(3, 2)).unwrap().get(), 2);
        assert_eq!(tempo.frame_at(beat(-1, 2)).unwrap().get(), 0);
        assert_eq!(tempo.frame_at(beat(-3, 2)).unwrap().get(), -2);
        assert_eq!(
            tempo.frames_between(beat(1, 3), beat(2, 3)).unwrap().get(),
            1
        );
    }

    #[test]
    fn tuning_supports_signed_degrees_equal_divisions_and_non_octave_periods() {
        let just = Tuning::new(440.0, 0, vec![1.0, 9.0 / 8.0, 5.0 / 4.0, 3.0 / 2.0], 2.0).unwrap();
        assert_eq!(just.frequency_for_degree(0).unwrap(), 440.0);
        assert_eq!(just.frequency_for_degree(4).unwrap(), 880.0);
        assert!((just.frequency_for_degree(-1).unwrap() - 440.0 * 3.0 / 4.0).abs() < 1e-10);
        let tritave = Tuning::equal_divisions(200.0, -3, 3.0, 13).unwrap();
        assert_eq!(tritave.frequency_for_degree(-3).unwrap(), 200.0);
        assert!((tritave.frequency_for_degree(10).unwrap() - 600.0).abs() < 1e-10);
        let twelve_tet = Tuning::equal_divisions(440.0, 0, 2.0, 12).unwrap();
        assert!((twelve_tet.frequency_for_degree(12).unwrap() - 880.0).abs() < 1e-10);
        assert_eq!(
            Tuning::equal_divisions(440.0, 0, 2.0, 0),
            Err(TuningError::NoDivisions)
        );
        assert!(Tuning::new(440.0, 0, vec![1.0, 0.5], 2.0).is_err());
        assert!(Tuning::new(440.0, 0, vec![1.0, 1.5, 1.25], 2.0).is_err());
        assert!(Tuning::new(440.0, 0, vec![1.0, 2.0], 2.0).is_err());
        assert!(Tuning::new(440.0, 0, vec![1.0, f64::NAN], 2.0).is_err());
        assert!(Tuning::new(440.0, 0, vec![1.0], 1.0).is_err());
        assert!(twelve_tet.frequency_for_degree(i64::MAX).is_err());
    }

    #[test]
    fn sequences_plan_polyphony_gate_and_mix_release_tails() {
        let tempo = TempoMap::new(SampleRate::new(48_000).unwrap(), bpm(120, 1), vec![]).unwrap();
        let tuning = Tuning::equal_divisions(440.0, 0, 2.0, 12).unwrap();
        let sequence = NoteSequence::new(vec![
            NoteEvent::new(
                beat(0, 1),
                duration(1, 1),
                duration(3, 4),
                Pitch::ScaleDegree(0),
                0.2,
            )
            .unwrap(),
            NoteEvent::new(
                beat(1, 2),
                duration(1, 1),
                duration(1, 1),
                Pitch::Hertz(660.0),
                0.2,
            )
            .unwrap(),
        ]);
        let plans = sequence.plan(&tempo, &tuning).unwrap();
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].start_frame.get(), 0);
        assert_eq!(plans[0].note_end_frame.get(), 24_000);
        assert_eq!(plans[0].gate_end_frame.get(), 18_000);
        assert_eq!(plans[1].start_frame.get(), 12_000);
        assert_eq!(plans[0].frequency_hz, 440.0);
        assert_eq!(plans[1].frequency_hz, 660.0);
        assert_eq!(plans[0].reproducibility, Reproducibility::Pure);
        assert_eq!(plans[1].reproducibility, Reproducibility::Exact);
        assert_eq!(
            NoteEvent::new(
                beat(0, 1),
                duration(1, 2),
                duration(3, 4),
                Pitch::Hertz(440.0),
                1.0
            ),
            Err(SequenceError::GateLongerThanNote)
        );

        let output = sequence
            .render_with(&tempo, &tuning, 1, |plan| {
                let length = plan.gate_duration_frames().get() as usize + 100;
                let buffer =
                    AudioBuffer::from_channels(vec![vec![Sample::from_raw(1 << 20); length]])?;
                Ok::<_, functone_core::BufferError>(RenderedVoice {
                    audio: PositionedAudio::new(FramePosition::new(0), buffer).unwrap(),
                    reproducibility: Reproducibility::Exact,
                })
            })
            .unwrap();
        assert_eq!(output.reproducibility, Reproducibility::Pure);
        assert_eq!(output.audio.start().get(), 0);
        assert_eq!(output.audio.buffer().frame_count(), 36_100);
        assert_eq!(
            output
                .audio
                .sample_or_silence(0, FramePosition::new(12_100)),
            Sample::from_raw(2 << 20)
        );
        assert_eq!(
            output
                .audio
                .sample_or_silence(0, FramePosition::new(36_100)),
            Sample::SILENCE
        );
    }

    #[test]
    fn note_lengths_cross_tempo_changes_by_absolute_endpoint_mapping() {
        let tempo = TempoMap::new(
            SampleRate::new(48_000).unwrap(),
            bpm(120, 1),
            vec![TempoChange {
                at: beat(1, 2),
                bpm: bpm(60, 1),
            }],
        )
        .unwrap();
        let tuning = Tuning::equal_divisions(440.0, 0, 2.0, 12).unwrap();
        let sequence = NoteSequence::new(vec![
            NoteEvent::new(
                beat(0, 1),
                duration(1, 1),
                duration(3, 4),
                Pitch::ScaleDegree(0),
                0.5,
            )
            .unwrap(),
        ]);
        let plan = sequence.plan(&tempo, &tuning).unwrap()[0];
        assert_eq!(plan.note_end_frame.get(), 36_000);
        assert_eq!(plan.gate_end_frame.get(), 24_000);
        assert_eq!(plan.note_duration_frames().get(), 36_000);
        assert_eq!(plan.gate_duration_frames().get(), 24_000);
        assert_eq!(tempo.reproducibility(), Reproducibility::Exact);
        assert_eq!(tuning.reproducibility(), Reproducibility::Pure);
    }

    #[test]
    fn rendered_voice_can_start_before_note_onset() {
        let tempo = TempoMap::new(SampleRate::new(48_000).unwrap(), bpm(120, 1), vec![]).unwrap();
        let tuning = Tuning::equal_divisions(440.0, 0, 2.0, 12).unwrap();
        let sequence = NoteSequence::new(vec![
            NoteEvent::new(
                beat(2, 1),
                duration(1, 1),
                duration(1, 1),
                Pitch::ScaleDegree(0),
                0.1,
            )
            .unwrap(),
        ]);
        let output = sequence
            .render_with(&tempo, &tuning, 1, |_| {
                let audio = AudioBuffer::from_channels(vec![vec![Sample::ONE; 4]]).unwrap();
                Ok::<_, ()>(RenderedVoice {
                    audio: PositionedAudio::new(FramePosition::new(-2), audio).unwrap(),
                    reproducibility: Reproducibility::Exact,
                })
            })
            .unwrap();
        assert_eq!(output.audio.start().get(), 47_998);
        assert_eq!(output.audio.buffer().frame_count(), 4);
        assert_eq!(output.reproducibility, Reproducibility::Pure);
    }

    #[test]
    fn rendered_sequence_propagates_impure_voice_classification() {
        let tempo = TempoMap::new(SampleRate::new(48_000).unwrap(), bpm(120, 1), vec![]).unwrap();
        let tuning = Tuning::equal_divisions(440.0, 0, 2.0, 12).unwrap();
        let sequence = NoteSequence::new(vec![
            NoteEvent::new(
                beat(0, 1),
                duration(1, 1),
                duration(1, 1),
                Pitch::Hertz(440.0),
                1.0,
            )
            .unwrap(),
        ]);
        let output = sequence
            .render_with(&tempo, &tuning, 1, |_| {
                Ok::<_, ()>(RenderedVoice {
                    audio: PositionedAudio::new(
                        FramePosition::new(0),
                        AudioBuffer::from_channels(vec![vec![Sample::SILENCE]]).unwrap(),
                    )
                    .unwrap(),
                    reproducibility: Reproducibility::Impure,
                })
            })
            .unwrap();
        assert_eq!(output.reproducibility, Reproducibility::Impure);
    }
}
