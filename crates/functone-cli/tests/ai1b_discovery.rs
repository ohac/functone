use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai1b-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn run(cwd: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn capabilities_and_schema_discovery_are_machine_readable() {
    let cwd = temp_dir();
    let capabilities = run(&cwd, &["capabilities", "--json"]);
    assert!(capabilities.status.success());
    let capabilities = String::from_utf8(capabilities.stdout).unwrap();
    assert!(capabilities.contains("\"capabilities_version\":1"));
    assert!(capabilities.contains("\"count\":22"));
    assert!(capabilities.contains("\"total\":215"));
    assert!(!capabilities.contains("\"descriptor\":"));

    let list = run(&cwd, &["schema", "list", "--json"]);
    assert!(list.status.success());
    let list = String::from_utf8(list.stdout).unwrap();
    for id in ["project", "graph", "sequence"] {
        assert!(list.contains(&format!("\"id\":\"{id}\"")));
        let output = run(&cwd, &["schema", id]);
        assert!(output.status.success());
        let schema = String::from_utf8(output.stdout).unwrap();
        assert!(
            schema.starts_with("{\n  \"$schema\":\"https://json-schema.org/draft/2020-12/schema\"")
        );
        assert!(!schema.contains("\"schema\":\""));
    }
    assert!(!run(&cwd, &["schema", "unknown"]).status.success());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn every_discovered_example_is_embedded_and_validates_and_renders() {
    let cwd = temp_dir();
    let list = run(&cwd, &["examples", "list", "--json"]);
    assert!(list.status.success());
    let list = String::from_utf8(list.stdout).unwrap();
    for id in [
        "minimal",
        "melody",
        "polyphonic",
        "arrangement",
        "percussion",
        "effects",
        "tempo",
        "afterglow",
    ] {
        assert!(list.contains(&format!("\"id\":\"{id}\"")));
        let show = run(&cwd, &["examples", "show", id]);
        assert!(
            show.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&show.stderr)
        );
        let project_path = cwd.join(format!("{id}.json"));
        fs::write(&project_path, &show.stdout).unwrap();
        let validate = run(&cwd, &["validate", project_path.to_str().unwrap()]);
        assert!(
            validate.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&validate.stderr)
        );
        let render_path = cwd.join(format!("{id}.wav"));
        let render = run(
            &cwd,
            &[
                "render",
                project_path.to_str().unwrap(),
                "-o",
                render_path.to_str().unwrap(),
            ],
        );
        assert!(
            render.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&render.stderr)
        );
        assert!(render_path.is_file(), "{id}: missing WAV");
    }
    assert!(!run(&cwd, &["examples", "show", "missing"]).status.success());
    let _ = fs::remove_dir_all(cwd);
}
