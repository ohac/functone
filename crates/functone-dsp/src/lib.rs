//! Portable built-in DSP operations.

use functone_core::AudioHash;
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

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
    stats: CacheStats,
}
impl MemoryRenderCache {
    pub fn clear(&mut self) {
        self.entries.clear();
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
}

pub type NodeId = u32;
pub type PortId = u32;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Reproducibility {
    Exact,
    Pure,
    Impure,
}
#[derive(Clone)]
pub enum AudioOp {
    Source(Arc<PositionedAudio>),
    SourceWithReproducibility(Arc<PositionedAudio>, Reproducibility),
    Gain(Sample),
    Reverse,
    Mix { matrix: Vec<Vec<Sample>> },
    Sine(SineSpec),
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
    };
    (id, p)
}
#[derive(Clone)]
struct GraphNode {
    op: AudioOp,
    inputs: usize,
    outputs: usize,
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
        if output_ports == 0
            || (matches!(
                op,
                AudioOp::Source(_) | AudioOp::SourceWithReproducibility(_, _) | AudioOp::Sine(_)
            ) && input_ports != 0)
        {
            return Err(GraphError::InvalidPort);
        }
        if self
            .nodes
            .insert(
                id,
                GraphNode {
                    op,
                    inputs: input_ports,
                    outputs: output_ports,
                },
            )
            .is_some()
        {
            return Err(GraphError::DuplicateNode);
        }
        Ok(())
    }
    pub fn intrinsic_reproducibility(&self, node: NodeId) -> Result<Reproducibility, GraphError> {
        let n = self.nodes.get(&node).ok_or(GraphError::UnknownNode)?;
        Ok(match n.op {
            AudioOp::Source(_) | AudioOp::Gain(_) | AudioOp::Reverse | AudioOp::Mix { .. } => {
                Reproducibility::Exact
            }
            AudioOp::SourceWithReproducibility(_, r) => r,
            AudioOp::Sine(_) => Reproducibility::Pure,
        })
    }
    pub fn effective_reproducibility(
        &self,
        output: (NodeId, PortId),
    ) -> Result<Reproducibility, GraphError> {
        let node = self.nodes.get(&output.0).ok_or(GraphError::UnknownNode)?;
        if output.1 as usize >= node.outputs {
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
        if out as usize >= a.outputs || input as usize >= b.inputs {
            return Err(GraphError::InvalidPort);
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
        self.render_impl(requested, None)
    }
    pub fn render_cached(
        &self,
        requested: (NodeId, PortId),
        rate: SampleRate,
        environment: &str,
        cache: &mut MemoryRenderCache,
    ) -> Result<Arc<PositionedAudio>, GraphError> {
        self.render_impl(requested, Some((rate, environment, cache)))
    }
    fn render_impl(
        &self,
        requested: (NodeId, PortId),
        mut caching: Option<(SampleRate, &str, &mut MemoryRenderCache)>,
    ) -> Result<Arc<PositionedAudio>, GraphError> {
        if self
            .nodes
            .get(&requested.0)
            .ok_or(GraphError::UnknownNode)?
            .outputs
            <= requested.1 as usize
        {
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
        let mut values: BTreeMap<NodeId, Vec<Arc<PositionedAudio>>> = BTreeMap::new();
        for n in order {
            let node = &self.nodes[&n];
            let mut ins = vec![None; node.inputs];
            for &(src, op, dst, ip) in &self.edges {
                if dst == n {
                    ins[ip as usize] = Some(values[&src][op as usize].clone())
                }
            }
            if ins.iter().any(Option::is_none) {
                return Err(GraphError::MissingInput);
            }
            let args: Vec<_> = ins.into_iter().flatten().map(|x| (*x).clone()).collect();
            let (module, params) = op_key(
                &node.op,
                caching
                    .as_ref()
                    .map(|c| c.0)
                    .unwrap_or_else(|| SampleRate::new(1).unwrap()),
            );
            let input_hashes: Vec<_> = args
                .iter()
                .map(|a| {
                    functone_core::positioned_hash(
                        a,
                        caching
                            .as_ref()
                            .map(|c| c.0)
                            .unwrap_or_else(|| SampleRate::new(1).unwrap()),
                    )
                })
                .collect();
            let key = caching.as_ref().map(|(rate, env, _)| {
                RenderKey::new(
                    module,
                    1,
                    &params,
                    &input_hashes,
                    *rate,
                    if self.intrinsic_reproducibility(n) == Ok(Reproducibility::Exact) {
                        ""
                    } else {
                        env
                    },
                    0,
                )
            });
            let render_node = || -> Result<PositionedAudio, GraphError> {
                let result = match &node.op {
                    AudioOp::Source(v) | AudioOp::SourceWithReproducibility(v, _) => {
                        vec![(**v).clone()]
                    }
                    AudioOp::Sine(spec) => vec![
                        PositionedAudio::new(
                            FramePosition::new(0),
                            sine(*spec).map_err(|_| GraphError::RenderFailure)?,
                        )
                        .ok_or(GraphError::RenderFailure)?,
                    ],
                    AudioOp::Gain(g) => vec![
                        PositionedAudio::new(
                            args[0].start(),
                            gain(args[0].buffer(), *g).map_err(|_| GraphError::RenderFailure)?,
                        )
                        .ok_or(GraphError::RenderFailure)?,
                    ],
                    AudioOp::Reverse => vec![
                        PositionedAudio::new(
                            args[0].start(),
                            reverse(args[0].buffer()).map_err(|_| GraphError::RenderFailure)?,
                        )
                        .ok_or(GraphError::RenderFailure)?,
                    ],
                    AudioOp::Mix { matrix } => {
                        vec![mix(&args, matrix).map_err(|_| GraphError::RenderFailure)?]
                    }
                };
                result.into_iter().next().ok_or(GraphError::RenderFailure)
            };
            let shared = if let (Some(key), Some((_, _, cache))) = (key, caching.as_mut()) {
                cache.get_or_render(key, self.intrinsic_reproducibility(n)?, render_node)?
            } else {
                Arc::new(render_node()?)
            };
            values.insert(n, vec![shared; node.outputs]);
        }
        Ok(values
            .remove(&requested.0)
            .ok_or(GraphError::RenderFailure)?
            .remove(requested.1 as usize))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SineSpec {
    pub frequency_hz: f64,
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
    let columns: usize = inputs.iter().map(|x| x.buffer().channel_count()).sum();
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
    let frames = usize::try_from((end as i128 - start as i128) as u128)
        .map_err(|_| SineError::InvalidAmplitude)?;
    let mut output =
        AudioBuffer::silence(matrix.len(), frames).map_err(|_| SineError::InvalidAmplitude)?;
    for (row_index, row) in matrix.iter().enumerate() {
        let channel = output
            .channel_mut(row_index)
            .ok_or(SineError::InvalidAmplitude)?;
        for (offset, dst) in channel.iter_mut().enumerate() {
            let pos = FramePosition::new(
                start
                    .checked_add(offset as i64)
                    .ok_or(SineError::InvalidAmplitude)?,
            );
            let mut sum = 0_i128;
            let mut col = 0;
            for input in inputs {
                for ch in 0..input.buffer().channel_count() {
                    sum += input.sample_or_silence(ch, pos).raw() as i128 * row[col].raw() as i128;
                    col += 1;
                }
            }
            *dst = Sample::from_q56_accumulator(sum);
        }
    }
    PositionedAudio::new(FramePosition::new(start), output).ok_or(SineError::InvalidAmplitude)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_metadata_is_available() {
        assert_eq!(env!("CARGO_PKG_NAME"), "functone-dsp");
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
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
