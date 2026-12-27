#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-play-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}

fn mock_player(root: &std::path::Path, body: &str) -> PathBuf {
    let player = root.join("mock player");
    fs::write(&player, format!("#!/bin/sh\n{body}\n")).unwrap();
    let mut permissions = fs::metadata(&player).unwrap().permissions();
    permissions.set_mode(0o700);
    fs::set_permissions(&player, permissions).unwrap();
    player
}

fn play(
    project: &str,
    player: &std::path::Path,
    cache: &std::path::Path,
    envs: &[(&str, &str)],
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_functone"));
    command
        .args(["play", project, "--player"])
        .arg(player)
        .arg("--play-cache-dir")
        .arg(cache);
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().unwrap()
}

const PROJECT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/early_cli/scale_project.json"
);

#[test]
fn play_retains_unique_wavs_for_edited_projects_and_cache_clear_is_explicit() {
    let root = root();
    let log = root.join("player-args.txt");
    let cache = root.join("play-cache");
    let player = mock_player(
        &root,
        "\
        test -f \"$1\" || exit 20\n\
        \"$FUNCTONE_BIN\" info \"$1\" >/dev/null || exit 21\n\
        printf '%s\\n' \"$1\" >> \"$MOCK_LOG\"\n\
        exit 0",
    );
    let first = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "play",
            PROJECT,
            "--range",
            "0:0.1",
            "--profile",
            "large",
            "--cache-dir",
        ])
        .arg(root.join("renderer-cache"))
        .arg("--player")
        .arg(&player)
        .arg("--play-cache-dir")
        .arg(&cache)
        .env("FUNCTONE_BIN", env!("CARGO_BIN_EXE_functone"))
        .env("MOCK_LOG", &log)
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let first_path = PathBuf::from(fs::read_to_string(&log).unwrap().lines().next().unwrap());
    assert!(first_path.ends_with("render.wav"));
    assert!(first_path.is_file());

    let changed_project = root.join("edited-project.json");
    let contents = fs::read_to_string(PROJECT).unwrap().replace("0.18", "0.24");
    fs::write(&changed_project, contents).unwrap();
    let second = play(
        changed_project.to_str().unwrap(),
        &player,
        &cache,
        &[
            ("FUNCTONE_BIN", env!("CARGO_BIN_EXE_functone")),
            ("MOCK_LOG", log.to_str().unwrap()),
        ],
    );
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let logged_paths = fs::read_to_string(&log).unwrap();
    let mut paths = logged_paths.lines().map(PathBuf::from);
    let first_path = paths.next().unwrap();
    let second_path = paths.next().unwrap();
    assert_ne!(first_path, second_path);
    assert!(first_path.is_file());
    assert!(second_path.is_file());

    let info = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", "--cache-info", "--play-cache-dir"])
        .arg(&cache)
        .output()
        .unwrap();
    assert!(info.status.success());
    assert!(String::from_utf8_lossy(&info.stdout).contains("Entries: 2"));
    let unrelated = cache.join("user-file.txt");
    fs::write(&unrelated, "keep me").unwrap();
    let link = cache.join("unrelated-link");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let clear = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", "--cache-clear", "--play-cache-dir"])
        .arg(&cache)
        .output()
        .unwrap();
    assert!(clear.status.success());
    assert!(!first_path.exists());
    assert!(!second_path.exists());
    assert!(cache.exists());
    assert_eq!(fs::read_to_string(unrelated).unwrap(), "keep me");
    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn player_failure_keeps_the_rendered_wav() {
    let root = root();
    let log = root.join("player-arg.txt");
    let cache = root.join("play-cache");
    let player = mock_player(
        &root,
        "test -f \"$1\" || exit 20\nprintf '%s' \"$1\" > \"$MOCK_LOG\"\nexit 7",
    );
    let output = play(
        PROJECT,
        &player,
        &cache,
        &[("MOCK_LOG", log.to_str().unwrap())],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("exited unsuccessfully"));
    let wav = PathBuf::from(fs::read_to_string(&log).unwrap());
    assert!(wav.is_file());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn render_failure_does_not_start_player_or_publish_an_entry_and_json_is_rejected() {
    let root = root();
    let log = root.join("player-started");
    let cache = root.join("play-cache");
    let player = mock_player(&root, "touch \"$MOCK_LOG\"");
    let missing = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", "missing-project.json", "--player"])
        .arg(&player)
        .arg("--play-cache-dir")
        .arg(&cache)
        .env("MOCK_LOG", &log)
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(!log.exists());
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    let json = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", PROJECT, "--json", "--player"])
        .arg(&player)
        .env("MOCK_LOG", &log)
        .output()
        .unwrap();
    assert!(!json.status.success());
    assert!(String::from_utf8_lossy(&json.stderr).contains("--json is not supported by play"));
    assert!(!log.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn parallel_play_commands_publish_distinct_cache_entries() {
    let root = root();
    let cache = root.join("play-cache");
    let player = mock_player(&root, "test -f \"$1\" || exit 20");
    let mut children = Vec::new();
    for _ in 0..3 {
        children.push(
            Command::new(env!("CARGO_BIN_EXE_functone"))
                .args(["play", PROJECT, "--player"])
                .arg(&player)
                .arg("--play-cache-dir")
                .arg(&cache)
                .spawn()
                .unwrap(),
        );
    }
    for child in children {
        assert!(child.wait_with_output().unwrap().status.success());
    }
    let info = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", "--cache-info", "--play-cache-dir"])
        .arg(&cache)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&info.stdout).contains("Entries: 3"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn player_argument_is_not_interpreted_by_a_shell() {
    let root = root();
    let marker = root.join("shell-was-used");
    let command_text = format!(
        "{}/missing-player;touch {}",
        root.display(),
        marker.display()
    );
    let cache = root.join("play-cache");
    let output = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "play",
            PROJECT,
            "--player",
            &command_text,
            "--play-cache-dir",
        ])
        .arg(&cache)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!marker.exists());
    let info = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", "--cache-info", "--play-cache-dir"])
        .arg(&cache)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&info.stdout).contains("Entries: 1"));
    let _ = fs::remove_dir_all(root);
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn play_forwards_explicit_plugin_authorization_and_rejects_missing_bundle() {
    let root = root();
    let log = root.join("plugin-player-started");
    let cache = root.join("play-cache");
    let player = mock_player(&root, "test -f \"$1\" || exit 20\ntouch \"$MOCK_LOG\"");
    let project = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/early_cli/plugin_source_project.json"
    );
    let missing = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", project, "--player"])
        .arg(&player)
        .arg("--play-cache-dir")
        .arg(&cache)
        .env("FUNCTONE_PLUGIN_DIR", root.join("empty-plugin-store"))
        .env("MOCK_LOG", &log)
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(!log.exists());

    let bundle = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle");
    let bundle_arg = format!("org.functone.test-sine={}", bundle.display());
    let authorized = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", project, "--plugin-bundle"])
        .arg(bundle_arg)
        .arg("--player")
        .arg(&player)
        .arg("--play-cache-dir")
        .arg(&cache)
        .env("FUNCTONE_PLUGIN_DIR", root.join("empty-plugin-store"))
        .env("MOCK_LOG", &log)
        .output()
        .unwrap();
    assert!(
        authorized.status.success(),
        "{}",
        String::from_utf8_lossy(&authorized.stderr)
    );
    assert!(log.exists());
    let _ = fs::remove_dir_all(root);
}
