pub fn run(args: &[String]) -> Result<(), String> {
    #[cfg(feature = "plugin-wasmtime")]
    {
        run_enabled(args)
    }
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let _ = args;
        Err("plugin support is disabled; rebuild with --features plugin-wasmtime".into())
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn run_enabled(args: &[String]) -> Result<(), String> {
    use functone_core::{AudioBuffer, PcmFormat, Sample, SampleRate, encode_wav};
    use functone_plugin_host::VoiceContextV1;
    use functone_plugin_host::{
        PluginInstance, PluginKind, validate_bundle, validate_module_structure,
    };
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    let Some(subcommand) = args.get(1).map(String::as_str) else {
        return Err("usage: functone plugin <inspect|test> BUNDLE [OPTIONS]".into());
    };
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Native WASM plugin commands\n  functone plugin inspect BUNDLE [--json]\n  functone plugin test BUNDLE --sample-rate HZ --frames N --frequency HZ --velocity 0..1 --seed N -o OUTPUT.wav [--fuel N] [--json]\nBundles are explicit directories containing plugin.json and the declared module."
        );
        return Ok(());
    }
    let bundle_path = args
        .get(2)
        .ok_or_else(|| "plugin bundle path is required".to_string())?;
    let bundle = validate_bundle(bundle_path).map_err(|e| e.to_string())?;
    validate_module_structure(&bundle).map_err(|e| e.to_string())?;
    let json = args.iter().any(|a| a == "--json");
    match subcommand {
        "inspect" => {
            if args.len() > 4 || args.iter().skip(3).any(|a| a != "--json") {
                return Err("unexpected plugin inspect option".into());
            }
            let m = &bundle.manifest;
            if json {
                println!(
                    "{{\"plugin_id\":\"{}\",\"plugin_version\":\"{}\",\"abi_version\":{},\"kind\":\"{}\",\"module_sha256\":\"{}\",\"wasm_compatible\":true}}",
                    escape(&m.plugin_id),
                    escape(&m.plugin_version),
                    m.abi_version,
                    if m.kind == PluginKind::Source {
                        "source"
                    } else {
                        "effect"
                    },
                    bundle.module_sha256
                );
            } else {
                println!(
                    "{} v{} (ABI {}, {:?})\nWASM module verified: {}",
                    m.plugin_id, m.plugin_version, m.abi_version, m.kind, bundle.module_sha256
                );
            }
            Ok(())
        }
        "test" => {
            if bundle.manifest.kind != PluginKind::Source {
                return Err("plugin test currently runs Source plugins only".into());
            }
            let mut rate = 48_000_u32;
            let mut frames = 48_000_u32;
            let mut frequency = 440.0_f64;
            let mut velocity = 1.0_f64;
            let mut seed = 0_u64;
            let mut fuel = functone_plugin_host::DEFAULT_FUEL_PER_CALL;
            let mut output: Option<PathBuf> = None;
            let mut i = 3;
            while i < args.len() {
                let name = &args[i];
                if name == "--json" {
                    i += 1;
                    continue;
                }
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value for {name}"))?;
                match name.as_str() {
                    "--sample-rate" => rate = parse(value, name)?,
                    "--frames" => frames = parse(value, name)?,
                    "--frequency" => frequency = parse(value, name)?,
                    "--velocity" => velocity = parse(value, name)?,
                    "--seed" => seed = parse(value, name)?,
                    "--fuel" => fuel = parse(value, name)?,
                    "-o" | "--output" => output = Some(PathBuf::from(value)),
                    _ => return Err(format!("unknown plugin test option `{name}`")),
                }
                i += 2;
            }
            if frames == 0 || frames > 10_000_000 {
                return Err("frames must be in 1..=10000000".into());
            }
            if !frequency.is_finite() || frequency <= 0.0 || frequency >= rate as f64 / 2.0 {
                return Err("frequency must be finite, positive, and below Nyquist".into());
            }
            if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
                return Err("velocity must be finite and within 0..=1".into());
            }
            let output = output.ok_or_else(|| "-o OUTPUT.wav is required".to_string())?;
            let sample_rate =
                SampleRate::new(rate).ok_or_else(|| "sample rate must be positive".to_string())?;
            let context = VoiceContextV1 {
                sample_rate: rate,
                channel_count: 1,
                voice_start_frame: 0,
                seed,
                frequency_hz: frequency,
                velocity,
                gate_frames: frames as u64,
            };
            let mut instance =
                PluginInstance::new(&bundle, context, fuel).map_err(|e| e.to_string())?;
            let mut samples = Vec::with_capacity(frames as usize);
            let mut start = 0_u64;
            while start < frames as u64 {
                let count = ((frames as u64 - start)
                    .min(functone_plugin_host::MAX_PROCESS_BLOCK_FRAMES as u64))
                    as u32;
                samples.extend(
                    instance
                        .process_source_block(start, count)
                        .map_err(|e| e.to_string())?
                        .into_iter()
                        .map(Sample::from_raw),
                );
                start += count as u64;
            }
            instance.destroy().map_err(|e| e.to_string())?;
            let buffer = AudioBuffer::from_channels(vec![samples])
                .map_err(|e| format!("invalid plugin audio: {e:?}"))?;
            let wav = encode_wav(&buffer, sample_rate, PcmFormat::Pcm24)
                .map_err(|e| format!("WAV encoding failed: {e:?}"))?;
            let hash = format!("{:x}", Sha256::digest(&wav));
            crate::output::write_atomic_new(&output, &wav)?;
            if json {
                println!(
                    "{{\"plugin_id\":\"{}\",\"sample_rate\":{},\"frames\":{},\"channels\":1,\"wav_bytes\":{},\"sha256\":\"{}\",\"output\":\"{}\"}}",
                    escape(&bundle.manifest.plugin_id),
                    rate,
                    frames,
                    wav.len(),
                    hash,
                    escape(&output.display().to_string())
                );
            } else {
                println!(
                    "Rendered {} frames at {rate} Hz to {} (SHA-256 {hash})",
                    frames,
                    output.display()
                );
            }
            Ok(())
        }
        _ => Err(format!(
            "unknown plugin command `{subcommand}`; expected inspect or test"
        )),
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn parse<T: std::str::FromStr>(value: &str, name: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("invalid value for {name}: {value}"))
}

#[cfg(feature = "plugin-wasmtime")]
fn escape(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
