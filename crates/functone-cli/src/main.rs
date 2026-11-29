use functone_core::{FrameCount, PcmFormat, Sample, SampleRate, encode_wav};
use functone_dsp::{SineSpec, sine};
use std::{env, fs, process};

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("functone {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 6 || args[0] != "sine" {
        return Err(
            "usage: functone sine <frequency-hz> <amplitude> <frames> <sample-rate> <output.wav>"
                .into(),
        );
    }
    let frequency_hz = args[1].parse::<f64>().map_err(|_| "invalid frequency")?;
    let amplitude = Sample::from_f64(args[2].parse::<f64>().map_err(|_| "invalid amplitude")?)
        .ok_or("invalid amplitude")?;
    let frames = args[3].parse::<u64>().map_err(|_| "invalid frame count")?;
    let rate = SampleRate::new(args[4].parse::<u32>().map_err(|_| "invalid sample rate")?)
        .ok_or("sample rate must be positive")?;
    let buffer = sine(SineSpec {
        frequency_hz,
        amplitude,
        frames: FrameCount::new(frames),
        sample_rate: rate,
        phase_cycles: 0.0,
    })
    .map_err(|e| format!("sine generation failed: {e:?}"))?;
    let wav = encode_wav(&buffer, rate, PcmFormat::Pcm24)
        .map_err(|e| format!("WAV encoding failed: {e}"))?;
    fs::write(&args[5], wav).map_err(|e| format!("cannot write output: {e}"))?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("functone: {e}");
        process::exit(2);
    }
}
