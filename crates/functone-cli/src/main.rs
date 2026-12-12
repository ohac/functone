use functone_core::{FrameCount, PcmFormat, Sample, SampleRate, encode_wav, inspect_wav};
use functone_dsp::{SineSpec, sine};
use std::{env, fs, process};

mod preset_catalog;
mod project_render;
mod sequence_render;

fn fail(message: impl ToString) -> String {
    message.to_string()
}
fn info(path: &str, json: bool) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("{e:?}"))?;
    let info = inspect_wav(&bytes).map_err(|e| format!("{e:?}"))?;
    if json {
        println!(
            "{{\"sample_rate\":{},\"channels\":{},\"frames\":{},\"pcm_bits\":{}}}",
            info.sample_rate.get(),
            info.channels,
            info.frames,
            info.format.bits_per_sample()
        );
    } else {
        println!(
            "sample rate: {} Hz\nchannels: {}\nframes: {}\nformat: PCM{}",
            info.sample_rate.get(),
            info.channels,
            info.frames,
            info.format.bits_per_sample()
        );
    }
    Ok(())
}
fn sine_command(args: &[String]) -> Result<(), String> {
    // Retain the original positional form: sine HZ AMPLITUDE FRAMES RATE OUTPUT.
    let (frequency, amplitude, frames, rate, output) = if args.len() == 6
        && !args[1].starts_with("--")
    {
        (
            args[1].parse::<f64>().map_err(fail)?,
            Sample::from_f64(args[2].parse::<f64>().map_err(fail)?).ok_or("invalid amplitude")?,
            args[3].parse::<u64>().map_err(fail)?,
            args[4].parse::<u32>().map_err(fail)?,
            args[5].clone(),
        )
    } else {
        let mut freq = None;
        let mut amp = None;
        let mut raw = None;
        let mut count = None;
        let mut sr = None;
        let mut out = None;
        let mut i = 1;
        while i < args.len() {
            if i + 1 >= args.len() {
                return Err(format!("missing value for {}", args[i]));
            }
            let k = args[i].as_str();
            let v = &args[i + 1];
            match k {
                "--frequency" => freq = Some(v.parse::<f64>().map_err(fail)?),
                "--amplitude" => amp = Some(v.parse::<f64>().map_err(fail)?),
                "--amplitude-raw" => raw = Some(v.parse::<i32>().map_err(fail)?),
                "--frames" => count = Some(v.parse::<u64>().map_err(fail)?),
                "--sample-rate" => sr = Some(v.parse::<u32>().map_err(fail)?),
                "--output" => out = Some(v.clone()),
                _ => return Err(format!("unknown option: {k}")),
            }
            i += 2;
        }
        if amp.is_some() && raw.is_some() {
            return Err("--amplitude and --amplitude-raw are mutually exclusive".into());
        }
        let amplitude = if let Some(v) = raw {
            Sample::from_raw(v)
        } else {
            let v = amp.ok_or("missing --amplitude or --amplitude-raw")?;
            if !v.is_finite() || !(-8.0..8.0).contains(&v) {
                return Err("amplitude must be finite and in [-8, 8)".into());
            }
            Sample::from_f64(v).ok_or("invalid amplitude")?
        };
        (
            freq.ok_or("missing --frequency")?,
            amplitude,
            count.ok_or("missing --frames")?,
            sr.ok_or("missing --sample-rate")?,
            out.ok_or("missing --output")?,
        )
    };
    if !frequency.is_finite() {
        return Err("frequency must be finite".into());
    }
    let rate = SampleRate::new(rate).ok_or("sample rate must be positive")?;
    let audio = sine(SineSpec {
        frequency_hz: frequency,
        amplitude,
        frames: FrameCount::new(frames),
        sample_rate: rate,
        phase_cycles: 0.0,
    })
    .map_err(|e| format!("{e:?}"))?;
    let wav = encode_wav(&audio, rate, PcmFormat::Pcm24).map_err(|e| format!("{e:?}"))?;
    fs::write(output, wav).map_err(fail)
}
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version")|Some("-V")=>{println!("functone {}",env!("CARGO_PKG_VERSION"));Ok(())},
        Some("info") if args.len()==2=>info(&args[1],false),
        Some("info") if args.len()==3 && args[2]=="--json"=>info(&args[1],true),
        Some("sine")=>sine_command(&args),
        Some("presets") => preset_catalog::run(&args),
        Some("project") => project_command(&args),
        _=>Err("usage: functone --version | info FILE [--json] | presets list [--json] | presets info ID [--json] | sine HZ AMPLITUDE FRAMES RATE OUTPUT | sine --frequency HZ (--amplitude VALUE | --amplitude-raw I32) --frames N --sample-rate HZ --output FILE | project render PROJECT.json --graph GRAPH_ID --output OUTPUT_ID -o OUTPUT.wav".into())
    }
}

fn project_command(args: &[String]) -> Result<(), String> {
    if args.get(1).map(String::as_str) != Some("render") {
        return Err("usage: functone project render PROJECT.json --graph GRAPH_ID --output OUTPUT_ID -o OUTPUT.wav".into());
    }
    let input = args.get(2).ok_or("missing Project JSON path")?;
    let mut graph = None;
    let mut output = None;
    let mut wav = None;
    let mut index = 3;
    while index < args.len() {
        let key = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--graph" => graph = Some(value.as_str()),
            "--output" => output = Some(value.as_str()),
            "-o" | "--output-file" => wav = Some(value.as_str()),
            _ => return Err(format!("unknown project render option: {key}")),
        }
        index += 2;
    }
    project_render::render_file(
        input,
        graph.ok_or("missing --graph GRAPH_ID")?,
        output.ok_or("missing --output OUTPUT_ID")?,
        wav.ok_or("missing -o OUTPUT.wav")?,
    )
}
fn main() {
    if let Err(e) = run() {
        eprintln!("functone: {e}");
        process::exit(2);
    }
}
