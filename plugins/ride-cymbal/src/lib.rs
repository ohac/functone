use functone_plugin_api::{
    CreateRequestV1, DestroyRequestV1, ProcessRequestV1, StatusV1, ABI_VERSION_V1,
    CREATE_REQUEST_V1_BYTES, DESTROY_REQUEST_V1_BYTES, MAX_PROCESS_BLOCK_FRAMES,
    PROCESS_REQUEST_V1_BYTES,
};
use functone_plugin_sdk::{
    decode_parameters_from, GuestMemory, OwnedParameter, Parameter, ParameterValue,
    ParameterValueOwned, SourcePlugin,
};
use std::{
    sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering},
    vec::Vec,
};

const MEMORY_BYTES: usize = 512 * 1024;
const ALLOCATIONS: usize = 64;
const ALLOC_START: u32 = 4096;
#[repr(align(16))]
struct GuestMemoryBytes([AtomicU8; MEMORY_BYTES]);
static MEMORY: GuestMemoryBytes = GuestMemoryBytes([const { AtomicU8::new(0) }; MEMORY_BYTES]);
static NEXT: AtomicU32 = AtomicU32::new(ALLOC_START);
static HANDLE: AtomicU32 = AtomicU32::new(1);
static ACTIVE_HANDLE: AtomicU32 = AtomicU32::new(0);
static ALLOCATION_DEPTH: AtomicU32 = AtomicU32::new(0);
static ALLOCATION_PREVIOUS: [AtomicU32; ALLOCATIONS] = [const { AtomicU32::new(0) }; ALLOCATIONS];
static ALLOCATION_POINTER: [AtomicU32; ALLOCATIONS] = [const { AtomicU32::new(0) }; ALLOCATIONS];
static ALLOCATION_SIZE: [AtomicU32; ALLOCATIONS] = [const { AtomicU32::new(0) }; ALLOCATIONS];
static ALLOCATION_ALIGN: [AtomicU32; ALLOCATIONS] = [const { AtomicU32::new(0) }; ALLOCATIONS];
const MODE_CAPACITY: usize = 48;
const NOISE_BANDS: usize = 2;
static NEXT_FRAME: AtomicU64 = AtomicU64::new(0);
static SAMPLE_RATE: AtomicU32 = AtomicU32::new(0);
static VOICE_SEED: AtomicU64 = AtomicU64::new(0);
static VOICE_GATE: AtomicU64 = AtomicU64::new(0);
static VOICE_START: AtomicU64 = AtomicU64::new(0);
static VOICE_VELOCITY: AtomicU64 = AtomicU64::new(0);
static VOICE_FREQUENCY: AtomicU64 = AtomicU64::new(0);
static BRIGHTNESS: AtomicU64 = AtomicU64::new(0);
static DECAY_SECONDS: AtomicU64 = AtomicU64::new(0);
static STRIKE_POSITION: AtomicU64 = AtomicU64::new(0);
static BELL_MIX: AtomicU64 = AtomicU64::new(0);
static MODE_COUNT: AtomicU32 = AtomicU32::new(0);
static MODE_A: [AtomicU64; MODE_CAPACITY] = [const { AtomicU64::new(0) }; MODE_CAPACITY];
static MODE_B: [AtomicU64; MODE_CAPACITY] = [const { AtomicU64::new(0) }; MODE_CAPACITY];
static MODE_Y: [AtomicU64; MODE_CAPACITY] = [const { AtomicU64::new(0) }; MODE_CAPACITY];
static MODE_Y_PREV: [AtomicU64; MODE_CAPACITY] = [const { AtomicU64::new(0) }; MODE_CAPACITY];
static NOISE_RNG: AtomicU64 = AtomicU64::new(1);
static NOISE_FAST: [AtomicU64; NOISE_BANDS] = [const { AtomicU64::new(0) }; NOISE_BANDS];
static NOISE_SLOW: [AtomicU64; NOISE_BANDS] = [const { AtomicU64::new(0) }; NOISE_BANDS];
static NOISE_ENV: [AtomicU64; NOISE_BANDS] =
    [const { AtomicU64::new(1.0_f64.to_bits()) }; NOISE_BANDS];
static NOISE_ALPHA_FAST: [AtomicU64; NOISE_BANDS] = [const { AtomicU64::new(0) }; NOISE_BANDS];
static NOISE_ALPHA_SLOW: [AtomicU64; NOISE_BANDS] = [const { AtomicU64::new(0) }; NOISE_BANDS];
static NOISE_DECAY: [AtomicU64; NOISE_BANDS] = [const { AtomicU64::new(0) }; NOISE_BANDS];

#[no_mangle]
pub extern "C" fn functone_abi_version() -> u32 {
    ABI_VERSION_V1
}

#[no_mangle]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || align > 64 || size == 0 {
        return 0;
    }
    let depth = ALLOCATION_DEPTH.load(Ordering::Relaxed) as usize;
    if depth >= ALLOCATIONS {
        return 0;
    }
    let base = memory_base();
    let mut old = NEXT.load(Ordering::Relaxed);
    loop {
        let Some(aligned) = old.checked_add(align - 1).map(|value| value & !(align - 1)) else {
            return 0;
        };
        let Some(end) = aligned.checked_add(size) else {
            return 0;
        };
        if end as usize > MEMORY_BYTES {
            return 0;
        }
        let Some(absolute) = base.checked_add(aligned) else {
            return 0;
        };
        match NEXT.compare_exchange_weak(old, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                ALLOCATION_PREVIOUS[depth].store(old, Ordering::Relaxed);
                ALLOCATION_POINTER[depth].store(absolute, Ordering::Relaxed);
                ALLOCATION_SIZE[depth].store(size, Ordering::Relaxed);
                ALLOCATION_ALIGN[depth].store(align, Ordering::Relaxed);
                ALLOCATION_DEPTH.store((depth + 1) as u32, Ordering::Relaxed);
                return absolute;
            }
            Err(now) => old = now,
        }
    }
}

#[no_mangle]
pub extern "C" fn functone_dealloc(ptr: u32, size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || ptr % align != 0 || !range_ok(ptr, size) {
        return StatusV1::InvalidBuffer as u32;
    }
    if ALLOCATION_DEPTH.load(Ordering::Relaxed) == 0 {
        return StatusV1::InvalidBuffer as u32;
    }
    let index = ALLOCATION_DEPTH.load(Ordering::Relaxed) as usize - 1;
    if ALLOCATION_POINTER[index].load(Ordering::Relaxed) != ptr
        || ALLOCATION_SIZE[index].load(Ordering::Relaxed) != size
        || ALLOCATION_ALIGN[index].load(Ordering::Relaxed) != align
    {
        return StatusV1::InvalidBuffer as u32;
    }
    NEXT.store(
        ALLOCATION_PREVIOUS[index].load(Ordering::Relaxed),
        Ordering::Relaxed,
    );
    ALLOCATION_DEPTH.store(index as u32, Ordering::Relaxed);
    StatusV1::Ok as u32
}

#[no_mangle]
pub extern "C" fn functone_create(ptr: u32, len: u32) -> u32 {
    if len as usize != CREATE_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return 0;
    }
    let mut request_bytes = [0_u8; CREATE_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut request_bytes) {
        return 0;
    }
    let Ok(request) = CreateRequestV1::decode(&request_bytes) else {
        return 0;
    };
    let parameters = match decode_parameters_from(
        &PARAMETER_MEMORY,
        request.parameter_ptr,
        request.parameter_count,
    ) {
        Ok(values) => values,
        Err(_) => return 0,
    };
    let borrowed = borrow_parameters(&parameters);
    let state = match RideSource::create(request.context, &borrowed) {
        Ok(state) => state,
        Err(_) => return 0,
    };
    store_config(state.config);
    store_context(request.context);
    let handle = HANDLE.fetch_add(1, Ordering::Relaxed).max(1);
    ACTIVE_HANDLE.store(handle, Ordering::Relaxed);
    handle
}

#[no_mangle]
pub extern "C" fn functone_process(ptr: u32, len: u32) -> u32 {
    if len as usize != PROCESS_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return StatusV1::InvalidRequest as u32;
    }
    let mut request_bytes = [0_u8; PROCESS_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut request_bytes) {
        return StatusV1::InvalidRequest as u32;
    }
    let Ok(request) = ProcessRequestV1::decode(&request_bytes) else {
        return StatusV1::InvalidRequest as u32;
    };
    if request.handle == 0
        || request.handle != ACTIVE_HANDLE.load(Ordering::Relaxed)
        || request.frame_count == 0
        || request.frame_count > MAX_PROCESS_BLOCK_FRAMES
        || request.output_len_bytes != request.frame_count.saturating_mul(4)
        || !range_ok(request.output_ptr, request.output_len_bytes)
    {
        return StatusV1::InvalidBuffer as u32;
    }
    let parameters = match decode_parameters_from(
        &PARAMETER_MEMORY,
        request.parameter_ptr,
        request.parameter_count,
    ) {
        Ok(values) => values,
        Err(error) => return error.status() as u32,
    };
    let borrowed = borrow_parameters(&parameters);
    let mut state = RideState {
        config: load_config(),
    };
    let mut output = [0_i32; MAX_PROCESS_BLOCK_FRAMES as usize];
    if RideSource::process(
        &mut state,
        request.context,
        request.start_frame,
        &borrowed,
        &mut output[..request.frame_count as usize],
    )
    .is_err()
    {
        return StatusV1::PluginError as u32;
    }
    for (index, sample) in output[..request.frame_count as usize].iter().enumerate() {
        write_u32(request.output_ptr + (index as u32) * 4, *sample as u32);
    }
    StatusV1::Ok as u32
}

#[no_mangle]
pub extern "C" fn functone_destroy(ptr: u32, len: u32) -> u32 {
    if len as usize != DESTROY_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return StatusV1::InvalidRequest as u32;
    }
    let mut request_bytes = [0_u8; DESTROY_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut request_bytes) {
        return StatusV1::InvalidRequest as u32;
    }
    let Ok(request) = DestroyRequestV1::decode(&request_bytes) else {
        return StatusV1::InvalidRequest as u32;
    };
    if request.handle == 0 || request.handle != ACTIVE_HANDLE.load(Ordering::Relaxed) {
        StatusV1::InvalidHandle as u32
    } else {
        ACTIVE_HANDLE.store(0, Ordering::Relaxed);
        NEXT_FRAME.store(0, Ordering::Relaxed);
        StatusV1::Ok as u32
    }
}

struct ParameterMemory;
static PARAMETER_MEMORY: ParameterMemory = ParameterMemory;
impl GuestMemory for ParameterMemory {
    fn len(&self) -> u64 {
        (memory_base() as u64).saturating_add(MEMORY_BYTES as u64)
    }

    fn read(&self, ptr: u32, output: &mut [u8]) -> Result<(), functone_plugin_sdk::SdkError> {
        let len =
            u32::try_from(output.len()).map_err(|_| functone_plugin_sdk::SdkError::InvalidEntry)?;
        if !range_ok(ptr, len) {
            return Err(functone_plugin_sdk::SdkError::InvalidEntry);
        }
        for (index, byte) in output.iter_mut().enumerate() {
            *byte = read_byte(ptr + index as u32);
        }
        Ok(())
    }
}

struct RideSource;

#[derive(Clone, Copy, PartialEq)]
struct RideConfig {
    brightness: f64,
    decay_seconds: f64,
    strike_position: f64,
    bell_mix: f64,
    mode_count: u32,
}

struct RideState {
    config: RideConfig,
}

impl SourcePlugin for RideSource {
    type State = RideState;

    fn create(
        context: functone_plugin_api::VoiceContextV1,
        parameters: &[Parameter<'_>],
    ) -> Result<Self::State, StatusV1> {
        if !(8_000..=192_000).contains(&context.sample_rate)
            || context.channel_count != 1
            || !context.frequency_hz.is_finite()
            || context.frequency_hz <= 0.0
            || context.frequency_hz >= context.sample_rate as f64 / 2.0
            || !context.velocity.is_finite()
            || !(0.0..=1.0).contains(&context.velocity)
        {
            return Err(StatusV1::InvalidRequest);
        }
        let config = parse_config(parameters)?;
        initialise_modes(context, config);
        Ok(RideState { config })
    }

    fn process(
        state: &mut Self::State,
        context: functone_plugin_api::VoiceContextV1,
        start_frame: u64,
        parameters: &[Parameter<'_>],
        output: &mut [i32],
    ) -> Result<(), StatusV1> {
        if parse_config(parameters)? != state.config || !context_matches(context) {
            return Err(StatusV1::InvalidRequest);
        }
        let expected = NEXT_FRAME.load(Ordering::Relaxed);
        if start_frame != expected {
            return Err(StatusV1::InvalidRequest);
        }
        let end = start_frame
            .checked_add(output.len() as u64)
            .ok_or(StatusV1::InvalidRequest)?;
        let mode_count = MODE_COUNT.load(Ordering::Relaxed) as usize;
        if !(24..=MODE_CAPACITY).contains(&mode_count) {
            return Err(StatusV1::PluginError);
        }

        let mut a = [0.0; MODE_CAPACITY];
        let mut b = [0.0; MODE_CAPACITY];
        let mut y = [0.0; MODE_CAPACITY];
        let mut y_prev = [0.0; MODE_CAPACITY];
        for index in 0..mode_count {
            a[index] = f64::from_bits(MODE_A[index].load(Ordering::Relaxed));
            b[index] = f64::from_bits(MODE_B[index].load(Ordering::Relaxed));
            y[index] = f64::from_bits(MODE_Y[index].load(Ordering::Relaxed));
            y_prev[index] = f64::from_bits(MODE_Y_PREV[index].load(Ordering::Relaxed));
        }
        let velocity = context.velocity;
        let mut rng = NOISE_RNG.load(Ordering::Relaxed);
        let mut fast = [0.0; NOISE_BANDS];
        let mut slow = [0.0; NOISE_BANDS];
        let mut noise_env = [0.0; NOISE_BANDS];
        let mut alpha_fast = [0.0; NOISE_BANDS];
        let mut alpha_slow = [0.0; NOISE_BANDS];
        let mut noise_decay = [0.0; NOISE_BANDS];
        let noise_gain = [0.052, 0.044];
        let brightness_gain = [
            0.75 + state.config.brightness * 0.45,
            0.65 + state.config.brightness * 0.95,
        ];
        for band in 0..NOISE_BANDS {
            fast[band] = f64::from_bits(NOISE_FAST[band].load(Ordering::Relaxed));
            slow[band] = f64::from_bits(NOISE_SLOW[band].load(Ordering::Relaxed));
            noise_env[band] = f64::from_bits(NOISE_ENV[band].load(Ordering::Relaxed));
            alpha_fast[band] = f64::from_bits(NOISE_ALPHA_FAST[band].load(Ordering::Relaxed));
            alpha_slow[band] = f64::from_bits(NOISE_ALPHA_SLOW[band].load(Ordering::Relaxed));
            noise_decay[band] = f64::from_bits(NOISE_DECAY[band].load(Ordering::Relaxed));
        }
        let level = velocity.powf(0.78);
        for sample in output {
            let mut value = 0.0;
            for index in 0..mode_count {
                value += y[index];
                let next = a[index] * y[index] + b[index] * y_prev[index];
                y_prev[index] = y[index];
                y[index] = next;
            }
            rng = xorshift64(rng);
            let white = ((rng >> 11) as f64 / 4_503_599_627_370_496.0) * 2.0 - 1.0;
            for band in 0..NOISE_BANDS {
                fast[band] += alpha_fast[band] * (white - fast[band]);
                slow[band] += alpha_slow[band] * (white - slow[band]);
                value += (fast[band] - slow[band])
                    * noise_env[band]
                    * noise_gain[band]
                    * brightness_gain[band]
                    * level;
                noise_env[band] *= noise_decay[band];
            }
            if !value.is_finite() {
                return Err(StatusV1::PluginError);
            }
            *sample = (value.clamp(-3.0, 3.0) * 268_435_456.0).round_ties_even() as i32;
        }
        for index in 0..mode_count {
            MODE_Y[index].store(y[index].to_bits(), Ordering::Relaxed);
            MODE_Y_PREV[index].store(y_prev[index].to_bits(), Ordering::Relaxed);
        }
        for band in 0..NOISE_BANDS {
            NOISE_FAST[band].store(fast[band].to_bits(), Ordering::Relaxed);
            NOISE_SLOW[band].store(slow[band].to_bits(), Ordering::Relaxed);
            NOISE_ENV[band].store(noise_env[band].to_bits(), Ordering::Relaxed);
        }
        NOISE_RNG.store(rng, Ordering::Relaxed);
        NEXT_FRAME.store(end, Ordering::Relaxed);
        Ok(())
    }
}

fn parse_config(parameters: &[Parameter<'_>]) -> Result<RideConfig, StatusV1> {
    let mut brightness = None;
    let mut decay_seconds = None;
    let mut strike_position = None;
    let mut bell_mix = None;
    let mut mode_count = None;
    for parameter in parameters {
        match (parameter.id, parameter.value) {
            ("brightness", ParameterValue::F64(value)) if brightness.replace(value).is_none() => {}
            ("decay_seconds", ParameterValue::F64(value))
                if decay_seconds.replace(value).is_none() => {}
            ("strike_position", ParameterValue::F64(value))
                if strike_position.replace(value).is_none() => {}
            ("bell_mix", ParameterValue::F64(value)) if bell_mix.replace(value).is_none() => {}
            ("mode_count", ParameterValue::I64(value)) if mode_count.replace(value).is_none() => {}
            _ => return Err(StatusV1::InvalidRequest),
        }
    }
    let config = RideConfig {
        brightness: brightness.ok_or(StatusV1::InvalidRequest)?,
        decay_seconds: decay_seconds.ok_or(StatusV1::InvalidRequest)?,
        strike_position: strike_position.ok_or(StatusV1::InvalidRequest)?,
        bell_mix: bell_mix.ok_or(StatusV1::InvalidRequest)?,
        mode_count: u32::try_from(mode_count.ok_or(StatusV1::InvalidRequest)?)
            .map_err(|_| StatusV1::InvalidRequest)?,
    };
    if !config.brightness.is_finite()
        || !(0.0..=1.0).contains(&config.brightness)
        || !config.decay_seconds.is_finite()
        || !(0.25..=12.0).contains(&config.decay_seconds)
        || !config.strike_position.is_finite()
        || !(0.05..=0.95).contains(&config.strike_position)
        || !config.bell_mix.is_finite()
        || !(0.0..=1.0).contains(&config.bell_mix)
        || !(24..=48).contains(&config.mode_count)
    {
        return Err(StatusV1::InvalidRequest);
    }
    Ok(config)
}

fn store_config(config: RideConfig) {
    BRIGHTNESS.store(config.brightness.to_bits(), Ordering::Relaxed);
    DECAY_SECONDS.store(config.decay_seconds.to_bits(), Ordering::Relaxed);
    STRIKE_POSITION.store(config.strike_position.to_bits(), Ordering::Relaxed);
    BELL_MIX.store(config.bell_mix.to_bits(), Ordering::Relaxed);
    MODE_COUNT.store(config.mode_count, Ordering::Relaxed);
}

fn load_config() -> RideConfig {
    RideConfig {
        brightness: f64::from_bits(BRIGHTNESS.load(Ordering::Relaxed)),
        decay_seconds: f64::from_bits(DECAY_SECONDS.load(Ordering::Relaxed)),
        strike_position: f64::from_bits(STRIKE_POSITION.load(Ordering::Relaxed)),
        bell_mix: f64::from_bits(BELL_MIX.load(Ordering::Relaxed)),
        mode_count: MODE_COUNT.load(Ordering::Relaxed),
    }
}

fn store_context(context: functone_plugin_api::VoiceContextV1) {
    SAMPLE_RATE.store(context.sample_rate, Ordering::Relaxed);
    VOICE_SEED.store(context.seed, Ordering::Relaxed);
    VOICE_GATE.store(context.gate_frames, Ordering::Relaxed);
    VOICE_START.store(context.voice_start_frame, Ordering::Relaxed);
    VOICE_VELOCITY.store(context.velocity.to_bits(), Ordering::Relaxed);
    VOICE_FREQUENCY.store(context.frequency_hz.to_bits(), Ordering::Relaxed);
}

fn context_matches(context: functone_plugin_api::VoiceContextV1) -> bool {
    SAMPLE_RATE.load(Ordering::Relaxed) == context.sample_rate
        && VOICE_SEED.load(Ordering::Relaxed) == context.seed
        && VOICE_GATE.load(Ordering::Relaxed) == context.gate_frames
        && VOICE_START.load(Ordering::Relaxed) == context.voice_start_frame
        && VOICE_VELOCITY.load(Ordering::Relaxed) == context.velocity.to_bits()
        && VOICE_FREQUENCY.load(Ordering::Relaxed) == context.frequency_hz.to_bits()
}

fn initialise_modes(context: functone_plugin_api::VoiceContextV1, config: RideConfig) {
    let sample_rate = context.sample_rate as f64;
    let mut rng = context.seed ^ 0x9e37_79b9_7f4a_7c15;
    let velocity_gain = context.velocity.powf(0.78);
    let count = config.mode_count as usize;
    for index in 0..count {
        let jitter = (random_unit(&mut rng) - 0.5) * 0.07;
        let position = (index as f64 + 0.5) / count as f64;
        let frequency = (205.0 * (4.12 * position + jitter).exp()).min(sample_rate * 0.47);
        let omega = core::f64::consts::TAU * frequency / sample_rate;
        let high_frequency = position;
        let tau = config.decay_seconds * (0.24 + 0.76 * (1.0 - high_frequency).powf(1.25));
        let radius = (-1.0 / (tau * sample_rate)).exp();
        let phase = random_unit(&mut rng) * core::f64::consts::TAU;
        let spatial = 0.18
            + 0.82
                * (core::f64::consts::PI
                    * config.strike_position
                    * (index as f64 + 1.0)
                    * (1.0 + jitter))
                    .sin()
                    .abs();
        let spectral = (0.18 + 0.82 * high_frequency).powf(0.55 + (1.0 - config.brightness) * 1.25);
        let bell_distance = (high_frequency - 0.14) / 0.12;
        let bell = 1.0 + config.bell_mix * 1.35 * (-bell_distance * bell_distance).exp();
        let velocity_brightness = 0.88 + 0.28 * context.velocity * high_frequency;
        let amplitude = 0.68 / (count as f64).sqrt()
            * spectral
            * spatial
            * bell
            * velocity_gain
            * velocity_brightness;
        let current = amplitude * phase.sin();
        let previous = amplitude / radius * (phase - omega).sin();
        MODE_A[index].store((2.0 * radius * omega.cos()).to_bits(), Ordering::Relaxed);
        MODE_B[index].store((-radius * radius).to_bits(), Ordering::Relaxed);
        MODE_Y[index].store(current.to_bits(), Ordering::Relaxed);
        MODE_Y_PREV[index].store(previous.to_bits(), Ordering::Relaxed);
    }
    let cutoffs = [(180.0, 1_800.0), (1_600.0, 16_000.0)];
    let decay_scale = config.decay_seconds.sqrt();
    let decay_seconds = [0.15 * decay_scale, 0.045 * decay_scale];
    for band in 0..NOISE_BANDS {
        let (low, high) = cutoffs[band];
        let alpha = |cutoff: f64| {
            1.0 - (-core::f64::consts::TAU * cutoff.min(sample_rate * 0.46) / sample_rate).exp()
        };
        NOISE_FAST[band].store(0.0_f64.to_bits(), Ordering::Relaxed);
        NOISE_SLOW[band].store(0.0_f64.to_bits(), Ordering::Relaxed);
        NOISE_ENV[band].store(1.0_f64.to_bits(), Ordering::Relaxed);
        NOISE_ALPHA_FAST[band].store(alpha(high).to_bits(), Ordering::Relaxed);
        NOISE_ALPHA_SLOW[band].store(alpha(low).to_bits(), Ordering::Relaxed);
        NOISE_DECAY[band].store(
            (-1.0 / (decay_seconds[band] * sample_rate)).exp().to_bits(),
            Ordering::Relaxed,
        );
    }
    NOISE_RNG.store(xorshift64(rng), Ordering::Relaxed);
    NEXT_FRAME.store(0, Ordering::Relaxed);
}

fn random_unit(state: &mut u64) -> f64 {
    *state = xorshift64(*state);
    (*state >> 11) as f64 / 9_007_199_254_740_992.0
}

fn xorshift64(mut value: u64) -> u64 {
    if value == 0 {
        value = 0xa076_1d64_78bd_642f;
    }
    value ^= value << 13;
    value ^= value >> 7;
    value ^= value << 17;
    value
}

fn borrow_parameters(values: &[OwnedParameter]) -> Vec<Parameter<'_>> {
    values
        .iter()
        .map(|parameter| Parameter {
            id: &parameter.id,
            value: match &parameter.value {
                ParameterValueOwned::F64(value) => ParameterValue::F64(*value),
                ParameterValueOwned::I64(value) => ParameterValue::I64(*value),
                ParameterValueOwned::Bool(value) => ParameterValue::Bool(*value),
                ParameterValueOwned::String(value) => ParameterValue::String(value),
            },
        })
        .collect()
}

fn memory_base() -> u32 {
    core::ptr::addr_of!(MEMORY.0) as u32
}
fn relative(ptr: u32) -> Option<usize> {
    ptr.checked_sub(memory_base()).map(|value| value as usize)
}
fn range_ok(ptr: u32, len: u32) -> bool {
    relative(ptr)
        .and_then(|start| start.checked_add(len as usize))
        .is_some_and(|end| end <= MEMORY_BYTES)
}
fn read_span(ptr: u32, output: &mut [u8]) -> bool {
    u32::try_from(output.len()).is_ok_and(|len| range_ok(ptr, len))
        && output.iter_mut().enumerate().all(|(index, byte)| {
            *byte = read_byte(ptr + index as u32);
            true
        })
}
fn read_byte(ptr: u32) -> u8 {
    relative(ptr)
        .filter(|index| *index < MEMORY_BYTES)
        .map_or(0, |index| MEMORY.0[index].load(Ordering::Relaxed))
}
fn write_u32(ptr: u32, value: u32) {
    if range_ok(ptr, 4) {
        if let Some(start) = relative(ptr) {
            for (index, byte) in value.to_le_bytes().into_iter().enumerate() {
                MEMORY.0[start + index].store(byte, Ordering::Relaxed);
            }
        }
    }
}
