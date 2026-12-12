use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp4a-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn run(cwd: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn authoring_example_renders_with_encoded_wav_statistics() {
    let cwd = temp_dir();
    let project = include_str!("../../../examples/early_cli/mp4a_authoring_project.json");
    fs::write(cwd.join("song.json"), project).unwrap();
    let validate = run(&cwd, &["validate", "song.json"]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let render = run(&cwd, &["render", "song.json", "--stats"]);
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
    );
    let summary = String::from_utf8(render.stdout).unwrap();
    assert!(summary.contains("Rendered song.wav:"));
    assert!(summary.contains("frames, 2 channel(s), PCM24"));
    assert!(summary.contains("L/R correlation coefficient:"));
    let wav = fs::read(cwd.join("song.wav")).unwrap();
    assert_eq!(&wav[34..36], &24_u16.to_le_bytes());
    assert!(wav.len() > 44);

    let equivalent = project
        .replace("\"kind\": \"note_name\", \"value\": \"C4\"", "\"kind\": \"degree\", \"value\": \"60\"")
        .replace("\"kind\": \"note_name\", \"value\": \"F#4\"", "\"kind\": \"degree\", \"value\": \"66\"")
        .replace("\"kind\": \"note_name\", \"value\": \"Gb4\"", "\"kind\": \"degree\", \"value\": \"66\"")
        .replace("\"kind\": \"note_name\", \"value\": \"G4\"", "\"kind\": \"degree\", \"value\": \"67\"")
        .replace("\"gain_db\": { \"kind\": \"literal\", \"value\": -6.0 }", "\"gain\": { \"kind\": \"literal\", \"value\": 0.5011872336272722 }")
        .replace("\"op\": \"pan_mono\"", "\"op\": \"mix_matrix\"")
        .replace("\"pan\": { \"kind\": \"literal\", \"value\": -0.25 }", "\"matrix\": { \"kind\": \"literal\", \"value\": [[0.7905694150420949], [0.6123724356957945]] }")
        .replace("\"op\": \"stereo_balance\"", "\"op\": \"mix_matrix\"")
        .replace("\"balance\": { \"kind\": \"literal\", \"value\": 0.1 }", "\"matrix\": { \"kind\": \"literal\", \"value\": [[0.9, 0.0], [0.0, 1.0]] }")
        .replace(
            "\"inputs\": { \"audio\": { \"kind\": \"node_output\", \"node\": \"level\", \"port\": \"audio\" } }",
            "\"inputs\": { \"audio\": [{ \"kind\": \"node_output\", \"node\": \"level\", \"port\": \"audio\" }] }",
        )
        .replace(
            "\"inputs\": { \"audio\": { \"kind\": \"node_output\", \"node\": \"pan\", \"port\": \"audio\" } }",
            "\"inputs\": { \"audio\": [{ \"kind\": \"node_output\", \"node\": \"pan\", \"port\": \"audio\" }] }",
        );
    fs::write(cwd.join("explicit.json"), equivalent).unwrap();
    let explicit = run(&cwd, &["render", "explicit.json", "-o", "explicit.wav"]);
    assert!(
        explicit.status.success(),
        "{}",
        String::from_utf8_lossy(&explicit.stderr)
    );
    assert_eq!(wav, fs::read(cwd.join("explicit.wav")).unwrap());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn operation_cli_reports_supported_subset_and_rejects_runtime_only_ids() {
    let cwd = temp_dir();
    let list = run(&cwd, &["operations", "list", "--json"]);
    assert!(list.status.success());
    let json = String::from_utf8(list.stdout).unwrap();
    assert!(json.contains("\"id\":\"pan_mono\""));
    assert!(json.contains("\"id\":\"stereo_balance\""));
    assert!(json.contains("project_cli_supported"));
    let info = run(&cwd, &["operations", "info", "gain", "--json"]);
    assert!(info.status.success());
    let json = String::from_utf8(info.stdout).unwrap();
    assert!(json.contains("gain_db"));
    assert!(json.contains("early_cli_supported\":true"));
    let unsupported = run(&cwd, &["operations", "info", "controlled_sine"]);
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("not supported"));
    let _ = fs::remove_dir_all(cwd);
}
