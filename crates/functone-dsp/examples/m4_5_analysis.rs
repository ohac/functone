use functone_core::{
    AudioBuffer, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate, encode_wav,
};
use functone_dsp::analysis::{
    AnalysisWindow, LoudnessLayout, amplitude_distribution, level_statistics, loudness,
    peak_normalize, peak_statistics, spectrogram, spectrum, waveform_reduce,
};
use std::{env, fs, path::PathBuf};

const RATE_HZ: u32 = 48_000;
const SECONDS: usize = 6;

fn voice(frequency: f64, phase: f64) -> f64 {
    (std::f64::consts::TAU * frequency * phase).sin()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("m4_5_output"));
    fs::create_dir_all(&output)?;
    let rate = SampleRate::new(RATE_HZ).expect("nonzero sample rate");
    let mut left = Vec::with_capacity(RATE_HZ as usize * SECONDS);
    let mut right = Vec::with_capacity(RATE_HZ as usize * SECONDS);

    for frame in 0..RATE_HZ as usize * SECONDS {
        let seconds = frame as f64 / f64::from(RATE_HZ);
        let melody = if seconds < 2.0 {
            let note = ((seconds / 0.5) as usize).min(3);
            let frequencies = [261.625_565, 293.664_768, 329.627_557, 391.995_436];
            let local = seconds % 0.5;
            let envelope = (local / 0.015).min(1.0) * ((0.5 - local) / 0.08).clamp(0.0, 1.0);
            0.32 * envelope * voice(frequencies[note], seconds)
        } else {
            0.0
        };
        let equal_chord = if (2.0..6.0).contains(&seconds) {
            let local = seconds % 2.0;
            let envelope = (local / 0.04).min(1.0) * ((2.0 - local) / 0.12).clamp(0.0, 1.0);
            let frequencies = [261.625_565, 329.627_557, 391.995_436];
            0.13 * envelope
                * frequencies
                    .iter()
                    .map(|hz| voice(*hz, seconds))
                    .sum::<f64>()
        } else {
            0.0
        };
        let just_chord = if seconds >= 4.0 {
            let local = seconds % 2.0;
            let envelope = (local / 0.04).min(1.0) * ((2.0 - local) / 0.12).clamp(0.0, 1.0);
            let root = 261.625_565;
            [root, root * 5.0 / 4.0, root * 3.0 / 2.0]
                .iter()
                .map(|hz| voice(*hz, seconds))
                .sum::<f64>()
                * 0.13
                * envelope
        } else {
            0.0
        };
        let common = melody + equal_chord;
        left.push(Sample::from_f64(common).ok_or("non-finite sample")?);
        right.push(
            Sample::from_f64(if seconds >= 4.0 { just_chord } else { common })
                .ok_or("non-finite sample")?,
        );
    }

    let source = PositionedAudio::new(
        FramePosition::new(-240),
        AudioBuffer::from_channels(vec![left, right])?,
    )
    .ok_or("frame range overflow")?;
    fs::write(
        output.join("melody-chords-before-normalization.wav"),
        encode_wav(source.buffer(), rate, PcmFormat::Pcm24)?,
    )?;

    let target = Sample::from_f64(0.8).ok_or("invalid normalization target")?;
    let (audio, normalize_record) = peak_normalize(&source, target)?;
    fs::write(
        output.join("melody-chords.wav"),
        encode_wav(audio.buffer(), rate, PcmFormat::Pcm24)?,
    )?;

    let peaks = peak_statistics(&audio, None)?;
    let levels = level_statistics(&audio, None)?;
    let waveform = waveform_reduce(&audio, 0, None, 240)?;
    let fft_range = functone_core::FrameRange::new(
        audio.start(),
        audio
            .start()
            .checked_add(functone_core::FrameCount::new(4096))
            .ok_or("frame range overflow")?,
    )
    .ok_or("invalid range")?;
    let spectrum = spectrum(
        &audio,
        rate,
        0,
        Some(fft_range),
        4096,
        AnalysisWindow::PeriodicHann,
    )?;
    let spectrogram = spectrogram(
        &audio,
        rate,
        0,
        None,
        1024,
        480,
        AnalysisWindow::PeriodicHann,
    )?;
    let distribution = amplitude_distribution(&audio, rate, None)?;
    let loudness = loudness(&audio, rate, None, LoudnessLayout::Stereo)?;

    let mut stats = String::from(
        "channel,min_raw,max_raw,peak_abs_raw,peak_frame,above_1fs,internal_min,internal_max,pcm16_clamp,pcm24_clamp,mean_raw,rms_raw,rms_linear,rms_dbfs\n",
    );
    for (channel, peak) in peaks.channels.iter().enumerate() {
        let level = &levels.channels[channel];
        stats.push_str(&format!(
            "{channel},{},{},{},{},{},{},{},{},{},{:?},{:?},{:?},{:?}\n",
            peak.minimum
                .map_or_else(String::new, |s| s.raw().to_string()),
            peak.maximum
                .map_or_else(String::new, |s| s.raw().to_string()),
            peak.maximum_absolute_raw
                .map_or_else(String::new, |v| v.to_string()),
            peak.first_peak_frame
                .map_or_else(String::new, |v| v.get().to_string()),
            peak.above_nominal_full_scale_samples,
            peak.internal_min_endpoint_samples,
            peak.internal_max_endpoint_samples,
            peak.pcm16_saturation_samples,
            peak.pcm24_saturation_samples,
            level.mean_raw,
            level.rms_raw,
            level.rms_linear,
            level.rms_dbfs,
        ));
    }
    fs::write(output.join("statistics.csv"), stats)?;

    let mut waveform_csv = String::from("channel,start_frame,end_frame,min_raw,max_raw\n");
    for bin in waveform.bins.iter() {
        waveform_csv.push_str(&format!(
            "0,{},{},{},{}\n",
            bin.range.start().get(),
            bin.range.end().get(),
            bin.minimum.raw(),
            bin.maximum.raw()
        ));
    }
    fs::write(output.join("waveform.csv"), waveform_csv)?;

    let mut spectrum_csv = String::from("bin,frequency_hz,normalized_linear_magnitude\n");
    for (bin, value) in spectrum.magnitudes.iter().enumerate() {
        spectrum_csv.push_str(&format!(
            "{bin},{:.9},{value:.12}\n",
            spectrum.frequency_hz(bin).unwrap_or(0.0)
        ));
    }
    fs::write(output.join("spectrum.csv"), spectrum_csv)?;

    let mut spectrogram_csv = String::from(
        "window_start_frame,window_center_frame,bin,frequency_hz,normalized_linear_magnitude\n",
    );
    for (window, start) in spectrogram.window_starts.iter().enumerate() {
        for bin in 0..spectrogram.bins_per_window {
            spectrogram_csv.push_str(&format!(
                "{},{},{},{:.9},{:.12}\n",
                start.get(),
                spectrogram
                    .window_center(window)
                    .ok_or("center overflow")?
                    .get(),
                bin,
                spectrogram.frequency_hz(bin).unwrap_or(0.0),
                spectrogram.magnitude(window, bin).unwrap_or(0.0)
            ));
        }
    }
    fs::write(output.join("spectrogram.csv"), spectrogram_csv)?;

    let mut noise_csv = String::from(
        "channel,start_frame,end_frame,sample_count,p10_linear,p95_linear,noise_floor_dbfs,dynamic_range_ratio,dynamic_range_db\n",
    );
    for (channel, blocks) in distribution.channels.iter().enumerate() {
        for block in blocks.iter() {
            noise_csv.push_str(&format!(
                "{channel},{},{},{},{:?},{:?},{:?},{:?},{:?}\n",
                block.range.start().get(),
                block.range.end().get(),
                block.sample_count,
                block.percentile_10_linear,
                block.percentile_95_linear,
                block.noise_floor_dbfs,
                block.dynamic_range_ratio,
                block.dynamic_range_db
            ));
        }
    }
    fs::write(output.join("noise-floor-dynamic-range.csv"), noise_csv)?;

    let mut loudness_csv = String::from("metric,frame_end,value_lufs\n");
    loudness_csv.push_str(&format!(
        "Integrated,,{:?}\nLoudnessRange,,{:?}\nTruePeak,,{:?}\n",
        loudness.integrated_lufs, loudness.loudness_range_lu, loudness.true_peak_dbtp
    ));
    for (name, points) in [
        ("Momentary", &loudness.momentary),
        ("ShortTerm", &loudness.short_term),
    ] {
        for point in points.iter() {
            loudness_csv.push_str(&format!(
                "{name},{},{:?}\n",
                point.window_end.get(),
                point.value_lufs
            ));
        }
    }
    fs::write(output.join("loudness.csv"), loudness_csv)?;

    fs::write(
        output.join("normalization.csv"),
        format!(
            "source_peak_absolute_raw,target_peak_raw,scale_numerator,scale_denominator\n{},{},{},{}\n",
            normalize_record.source_peak_absolute_raw,
            normalize_record.target_peak.raw(),
            normalize_record.scale_numerator,
            normalize_record.scale_denominator
        ),
    )?;
    println!(
        "Wrote M4.5 PCM24 and CSV analysis files to {}",
        output.display()
    );
    println!(
        "ET and just-intonation triads are in the final 2 seconds, left and right channels respectively."
    );
    Ok(())
}
