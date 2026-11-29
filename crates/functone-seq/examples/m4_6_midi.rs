use functone_core::{
    AudioBuffer, FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate,
    encode_wav,
};
use functone_dsp::{SineSpec, sine};
use functone_seq::{
    BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational, TempoMap,
    midi::{MidiNote, MidiSong, MidiTrack, export_smf, import_smf},
};
use std::fmt::Write as _;
use std::{env, fs, path::PathBuf};

fn main() -> std::io::Result<()> {
    let mut args = env::args_os().skip(1);
    let out = PathBuf::from(args.next().unwrap_or("m4_6_output".into()));
    fs::create_dir_all(&out)?;
    let rate = SampleRate::new(48_000).expect("48 kHz is valid");
    let bytes = if let Some(input) = args.next() {
        fs::read(input)?
    } else {
        let tempo = TempoMap::new(
            rate,
            Bpm::new(Rational::new(120, 1).unwrap()).unwrap(),
            vec![],
        )
        .unwrap();
        let mut notes = Vec::new();
        for (i, key) in [60u8, 64, 67, 72].into_iter().enumerate() {
            let start = BeatPosition::new(Rational::new(i as i64, 2).unwrap());
            let len = BeatDuration::new(Rational::new(1, 2).unwrap()).unwrap();
            let event = NoteEvent::new(
                start,
                len,
                len,
                Pitch::Hertz(440.0 * 2.0f64.powf((f64::from(key) - 69.0) / 12.0)),
                95.0 / 127.0,
            )
            .unwrap();
            notes.push(MidiNote {
                event,
                track: 0,
                channel: 0,
                note_number: key,
                velocity: 95,
                note_off_velocity: 64,
            });
        }
        export_smf(&MidiSong {
            ppq: 480,
            tracks: vec![MidiTrack {
                name: Some("functone demo".into()),
                notes,
            }],
            tempo,
            diagnostics: vec![],
        })
        .unwrap()
    };
    fs::write(out.join("roundtrip.mid"), &bytes)?;
    let song = import_smf(&bytes, rate).unwrap();
    let mut text = String::from("track\tchannel\tnote\tbeat_num\tbeat_den\tvelocity_linear\n");
    for n in song.tracks.iter().flat_map(|t| t.notes.iter()) {
        writeln!(
            &mut text,
            "{}\t{}\t{}\t{}\t{}\t{:.8}",
            n.track,
            n.channel,
            n.note_number,
            n.event.start().rational().numerator(),
            n.event.start().rational().denominator(),
            n.event.amplitude()
        )
        .unwrap();
    }
    fs::write(out.join("notes.tsv"), text)?;
    let events = song
        .tracks
        .iter()
        .flat_map(|t| t.notes.iter().map(|n| n.event.clone()))
        .collect();
    let seq = NoteSequence::new(events);
    let tuning = functone_seq::Tuning::equal_divisions(440.0, 69, 2.0, 12).unwrap();
    let rendered = seq
        .render_with(&song.tempo, &tuning, 1, |plan| {
            let frames = plan.note_duration_frames().get().saturating_add(4_800);
            let audio = sine(SineSpec {
                frequency_hz: plan.frequency_hz,
                amplitude: Sample::from_f64(plan.amplitude).ok_or("amp")?,
                frames: FrameCount::new(frames),
                sample_rate: rate,
                phase_cycles: 0.0,
            })
            .map_err(|_| "sine")?;
            let audio = PositionedAudio::new(FramePosition::new(0), audio).ok_or("position")?;
            Ok::<_, &str>(functone_seq::RenderedVoice {
                audio,
                reproducibility: functone_dsp::Reproducibility::Pure,
            })
        })
        .expect("MIDI demo renders");
    let wav = encode_wav(rendered.audio.buffer(), rate, PcmFormat::Pcm24).unwrap();
    fs::write(out.join("rendered.wav"), wav)?;
    println!(
        "Wrote SMF roundtrip, notes.tsv and PCM24 render to {} ({} notes, {} diagnostics)",
        out.display(),
        song.tracks.iter().map(|t| t.notes.len()).sum::<usize>(),
        song.diagnostics.len()
    );
    let _ = AudioBuffer::silence(1, 0).unwrap();
    Ok(())
}
