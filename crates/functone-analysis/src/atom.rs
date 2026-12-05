//! Placed atomic sound representations and mono additive resynthesis.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};
use functone_dsp::{
    ChirpletError, ChirpletSpec, DampedSineError, DampedSineSpec, GaborAtomError, GaborAtomSpec,
    ImpulseAtomError, ImpulseAtomSpec, chirplet, damped_sine, gabor_atom, impulse_atom,
};

/// A single parametric sound atom wrapping an existing `functone-dsp` source
/// specification.
///
/// Each atom renders from its own local `t = 0`; timeline placement is stored
/// separately in [`PlacedAtom`]. Additional `functone-dsp` atom specifications
/// can be added as new variants over time.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Atom {
    DampedSine(DampedSineSpec),
    GaborAtom(GaborAtomSpec),
    Chirplet(ChirpletSpec),
    ImpulseAtom(ImpulseAtomSpec),
}

impl Atom {
    /// Returns the explicit sample rate declared by this atom's specification.
    pub const fn sample_rate(&self) -> SampleRate {
        match self {
            Self::DampedSine(spec) => spec.sample_rate,
            Self::GaborAtom(spec) => spec.sample_rate,
            Self::Chirplet(spec) => spec.sample_rate,
            Self::ImpulseAtom(spec) => spec.sample_rate,
        }
    }

    /// Returns the number of frames rendered by this atom from its local `t = 0`.
    pub const fn frames(&self) -> FrameCount {
        match self {
            Self::DampedSine(spec) => spec.frames,
            Self::GaborAtom(spec) => spec.frames,
            Self::Chirplet(spec) => spec.frames,
            Self::ImpulseAtom(spec) => spec.frames,
        }
    }

    /// Renders this atom as a mono buffer starting at local frame `0` by
    /// delegating directly to the corresponding `functone-dsp` generator.
    pub fn render(&self) -> Result<AudioBuffer, RenderError> {
        match *self {
            Self::DampedSine(spec) => damped_sine(spec).map_err(RenderError::DampedSine),
            Self::GaborAtom(spec) => gabor_atom(spec).map_err(RenderError::GaborAtom),
            Self::Chirplet(spec) => chirplet(spec).map_err(RenderError::Chirplet),
            Self::ImpulseAtom(spec) => impulse_atom(spec).map_err(RenderError::ImpulseAtom),
        }
    }
}

/// An [`Atom`] placed at an integer frame offset within a target buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedAtom {
    /// Non-negative frame offset where the atom's local frame `0` is placed.
    pub start_frame: u64,
    /// Parametric atom specification rendered from local `t = 0`.
    pub atom: Atom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RenderError {
    SampleRateMismatch,
    DampedSine(DampedSineError),
    GaborAtom(GaborAtomError),
    Chirplet(ChirpletError),
    ImpulseAtom(ImpulseAtomError),
    Allocation,
}

impl core::fmt::Display for RenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RenderError {}

/// Resynthesizes a slice of [`PlacedAtom`]s into a mono [`AudioBuffer`] of
/// length `frames` at `sample_rate`.
///
/// Each atom is rendered from its own local `t = 0` via `functone-dsp`, placed
/// at `start_frame`, truncated past `frames`, and summed into an `i64` Q4.28
/// accumulator before saturating once to signed Q4.28 [`Sample`]. Every atom's
/// `sample_rate` must match `sample_rate`.
pub fn render_atoms(
    atoms: &[PlacedAtom],
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, RenderError> {
    let total_frames = usize::try_from(frames.get()).map_err(|_| RenderError::Allocation)?;

    let mut accum = Vec::new();
    accum
        .try_reserve_exact(total_frames)
        .map_err(|_| RenderError::Allocation)?;
    accum.resize(total_frames, 0_i64);

    for placed in atoms {
        if placed.atom.sample_rate() != sample_rate {
            return Err(RenderError::SampleRateMismatch);
        }
        let rendered = placed.atom.render()?;
        let Ok(start) = usize::try_from(placed.start_frame) else {
            continue;
        };
        if start >= total_frames {
            continue;
        }
        let src = rendered.channel(0).ok_or(RenderError::Allocation)?;
        let copy_len = src.len().min(total_frames - start);
        for (dst, sample) in accum[start..start + copy_len]
            .iter_mut()
            .zip(&src[..copy_len])
        {
            *dst = dst.saturating_add(sample.raw() as i64);
        }
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(total_frames)
        .map_err(|_| RenderError::Allocation)?;
    for sum in accum {
        let clamped = sum.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        channel.push(Sample::from_raw(clamped));
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| RenderError::Allocation)
}
