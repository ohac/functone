use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "functone-aa3c2-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> std::path::PathBuf {
        self.0.join(name)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn project_v1_v2_and_unknown_versions_fail_at_all_render_entry_points() {
    let scratch = Scratch::new();
    let project = scratch.path("project.json");
    let protected = scratch.path("protected.wav");
    fs::write(&protected, b"preserve").unwrap();
    for version in [1, 2, 99] {
        fs::write(&project,format!(r#"{{"format_version":{version},"settings":{{"sample_rate":48000,"output_frames":16}},"nodes":[],"connections":[],"outputs":[],"data_bindings":[]}}"#)).unwrap();
        for args in [
            vec!["validate", project.to_str().unwrap()],
            vec!["project", "validate", project.to_str().unwrap()],
            vec![
                "render",
                project.to_str().unwrap(),
                "-o",
                protected.to_str().unwrap(),
            ],
            vec![
                "project",
                "render",
                project.to_str().unwrap(),
                "-o",
                protected.to_str().unwrap(),
            ],
            vec![
                "stems",
                "render",
                project.to_str().unwrap(),
                "--output-dir",
                scratch.path("stems").to_str().unwrap(),
            ],
            vec![
                "play",
                project.to_str().unwrap(),
                "--player",
                "not-a-player",
            ],
        ] {
            let output = invoke(&args);
            assert!(
                !output.status.success(),
                "accepted {:?}: {}",
                args,
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(fs::read(&protected).unwrap(), b"preserve");
        }
    }
}

#[test]
fn legacy_project_authoring_commands_are_not_available() {
    for command in [
        "info",
        "inspect",
        "references",
        "edit",
        "timeline",
        "import-midi",
        "export-midi",
    ] {
        let output = invoke(&["project", command]);
        assert!(
            !output.status.success(),
            "project {command} remained available"
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("retired"));
    }
    assert!(!invoke(&["init"]).status.success());
    assert!(!invoke(&["cache", "info"]).status.success());
}
