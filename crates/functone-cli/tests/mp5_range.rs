use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{PcmFormat, SampleRate, decode_wav};

const FIXTURE: &str =
    include_str!("../../../examples/early_cli/gm_percussion_sequence_project.json");
const SINE_FIXTURE: &str = include_str!("../../../examples/early_cli/sine_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn paths() -> (PathBuf, PathBuf) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir();
    let stem = format!("functone-mp5-range-{}-{id}", std::process::id());
    (
        root.join(format!("{stem}.json")),
        root.join(format!("{stem}.wav")),
    )
}

fn render(project: &Path, output: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "render", project.to_str().unwrap()])
        .args(args)
        .arg("-o")
        .arg(output)
        .output()
        .unwrap()
}

#[test]
fn exact_and_preview_ranges_have_expected_frames_and_pcm() {
    let (project, full_path) = paths();
    fs::write(&project, FIXTURE).unwrap();
    let full = render(&project, &full_path, &["--profile", "large"]);
    assert!(
        full.status.success(),
        "{}",
        String::from_utf8_lossy(&full.stderr)
    );
    let full_bytes = fs::read(&full_path).unwrap();
    let (full_audio, rate, format) = decode_wav(&full_bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);

    let (_, exact_path) = paths();
    let exact = render(
        &project,
        &exact_path,
        &["--profile", "large", "--range", "0.1s:0.5s"],
    );
    assert!(
        exact.status.success(),
        "{}",
        String::from_utf8_lossy(&exact.stderr)
    );
    let (exact_audio, _, _) = decode_wav(&fs::read(&exact_path).unwrap()).unwrap();
    assert_eq!(exact_audio.frame_count(), 19_200);

    let (_, preview_path) = paths();
    let preview = render(
        &project,
        &preview_path,
        &["--profile", "large", "--range", "4800f:24000f", "--preview"],
    );
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let (preview_audio, _, _) = decode_wav(&fs::read(&preview_path).unwrap()).unwrap();
    assert_eq!(preview_audio.frame_count(), 19_200);
    for channel in 0..full_audio.channel_count() {
        let expected = &full_audio.channel(channel).unwrap()[4_800..24_000];
        assert_eq!(exact_audio.channel(channel).unwrap(), expected);
        assert_eq!(preview_audio.channel(channel).unwrap(), expected);
    }

    for path in [project, full_path, exact_path, preview_path] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn invalid_range_preserves_existing_output_and_preview_requires_range() {
    let (project, output) = paths();
    fs::write(&project, FIXTURE).unwrap();
    let sentinel = b"preserve-existing-output";
    fs::write(&output, sentinel).unwrap();
    let invalid = render(&project, &output, &["--range", "0.5s:0.5s"]);
    assert!(!invalid.status.success());
    assert_eq!(fs::read(&output).unwrap(), sentinel);
    let missing_range = render(&project, &output, &["--preview"]);
    assert!(!missing_range.status.success());
    assert_eq!(fs::read(&output).unwrap(), sentinel);
    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
}

#[test]
fn preview_keeps_samples_that_begin_before_the_requested_range() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/early_cli/one_shot/functone.json");
    let (_, full_path) = paths();
    let full = render(&project, &full_path, &["--profile", "large"]);
    assert!(
        full.status.success(),
        "{}",
        String::from_utf8_lossy(&full.stderr)
    );
    let (full_audio, _, _) = decode_wav(&fs::read(&full_path).unwrap()).unwrap();
    let (_, preview_path) = paths();
    let preview = render(
        &project,
        &preview_path,
        &["--profile", "large", "--range", "0.3s:0.4s", "--preview"],
    );
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let (preview_audio, _, _) = decode_wav(&fs::read(&preview_path).unwrap()).unwrap();
    assert_eq!(preview_audio.frame_count(), 4_800);
    for channel in 0..full_audio.channel_count() {
        assert_eq!(
            preview_audio.channel(channel).unwrap(),
            &full_audio.channel(channel).unwrap()[14_400..19_200]
        );
    }
    let _ = fs::remove_file(full_path);
    let _ = fs::remove_file(preview_path);
}

#[test]
fn exact_range_falls_back_to_full_graph_render_then_crops_pcm() {
    let (project, full_path) = paths();
    fs::write(&project, SINE_FIXTURE).unwrap();
    let full = render(&project, &full_path, &["--format", "pcm16"]);
    assert!(
        full.status.success(),
        "{}",
        String::from_utf8_lossy(&full.stderr)
    );
    let (full_audio, _, _) = decode_wav(&fs::read(&full_path).unwrap()).unwrap();
    let (_, range_path) = paths();
    let range = render(
        &project,
        &range_path,
        &["--range", "1000f:2000f", "--format", "pcm16"],
    );
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (range_audio, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    assert_eq!(range_audio.frame_count(), 1_000);
    assert_eq!(
        range_audio.channel(0).unwrap(),
        &full_audio.channel(0).unwrap()[1_000..2_000]
    );
    let _ = fs::remove_file(project);
    let _ = fs::remove_file(full_path);
    let _ = fs::remove_file(range_path);
}
