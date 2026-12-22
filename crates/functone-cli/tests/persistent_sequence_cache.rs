use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = ID.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("functone-ai8a-{}-{label}-{id}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn render(project: &Path, cache: Option<&Path>, output: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_functone"));
    command
        .arg("render")
        .arg(project)
        .arg("--json")
        .arg("-o")
        .arg(output);
    if let Some(cache) = cache {
        command.arg("--cache-dir").arg(cache);
    }
    command.output().unwrap()
}

fn render_exact(project: &Path, cache: Option<&Path>, output: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_functone"));
    command
        .arg("render")
        .arg(project)
        .arg("--range")
        .arg("1s:2s")
        .arg("--json")
        .arg("-o")
        .arg(output);
    if let Some(cache) = cache {
        command.arg("--cache-dir").arg(cache);
    }
    command.output().unwrap()
}

fn node_render(
    project: &Path,
    node: &str,
    cache: Option<&Path>,
    output: &Path,
    range: bool,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_functone"));
    command
        .arg("render")
        .arg(project)
        .arg("--node")
        .arg(node)
        .arg("--port")
        .arg("audio");
    if range {
        command.arg("--range").arg("0f:100f");
    }
    if let Some(cache) = cache {
        command.arg("--cache-dir").arg(cache);
    }
    command.arg("-o").arg(output);
    command.output().unwrap()
}

fn check_success(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn stats(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_cache_stats(output: &Output, expected: &str, renderer_count: usize) -> bool {
    let report = stats(output);
    if report.contains(expected) {
        return true;
    }
    if report.contains("persistent_sequence_cache disabled: host_runtime_identity_unavailable")
        || report.contains("persistent_sequence_cache disabled: native_binary_identity_unavailable")
    {
        return false;
    }
    let sandbox_skip = format!(
        "skips={renderer_count} bytes_read=0 bytes_written=0 reasons={{\"host_runtime_identity_unavailable\": {renderer_count}}}"
    );
    assert!(report.contains(&sandbox_skip), "{report}");
    false
}

fn write_project(directory: &Path, name: &str, json: &str) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, json).unwrap();
    path
}

#[test]
fn persistent_cache_reuses_only_unchanged_sequence_renderers_across_processes() {
    let directory = temp_dir("edit-invalidation");
    let source = include_str!("../../../examples/early_cli/multi_part_project.json");
    let project = write_project(&directory, "project.json", source);
    let cache = directory.join("cache");
    let uncached = directory.join("uncached.wav");
    let cold = directory.join("cold.wav");
    let warm = directory.join("warm.wav");
    let baseline = render(&project, None, &uncached);
    check_success(&baseline);
    let cold_run = render(&project, Some(&cache), &cold);
    check_success(&cold_run);
    let cache_available = assert_cache_stats(&cold_run, "hits=0 misses=3", 3);
    let warm_run = render(&project, Some(&cache), &warm);
    check_success(&warm_run);
    assert_eq!(
        assert_cache_stats(&warm_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&warm_run)
    );
    assert_eq!(
        std::fs::read(&uncached).unwrap(),
        std::fs::read(&cold).unwrap()
    );
    assert_eq!(std::fs::read(&cold).unwrap(), std::fs::read(&warm).unwrap());
    let limited = Command::new(env!("CARGO_BIN_EXE_functone"))
        .arg("render")
        .arg(&project)
        .arg("--cache-dir")
        .arg(&cache)
        .arg("--limit")
        .arg("output_frames=100")
        .arg("--json")
        .arg("-o")
        .arg(directory.join("rejected.wav"))
        .output()
        .unwrap();
    assert!(!limited.status.success());
    assert!(String::from_utf8_lossy(&limited.stdout).contains("output_frames"));
    assert!(!directory.join("rejected.wav").exists());
    let exact_cached = directory.join("exact-cached.wav");
    let exact_reference = directory.join("exact-reference.wav");
    let exact_run = render_exact(&project, Some(&cache), &exact_cached);
    check_success(&exact_run);
    assert_eq!(
        assert_cache_stats(&exact_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&exact_run)
    );
    let exact_reference_run = render_exact(&project, None, &exact_reference);
    check_success(&exact_reference_run);
    assert_eq!(
        std::fs::read(exact_cached).unwrap(),
        std::fs::read(exact_reference).unwrap()
    );

    let changed_note = source.replacen(r#""amplitude": 0.16"#, r#""amplitude": 0.15"#, 1);
    assert_ne!(changed_note, source);
    let changed_project = write_project(&directory, "changed-note.json", &changed_note);
    let changed_cached = directory.join("changed-cached.wav");
    let changed_uncached = directory.join("changed-uncached.wav");
    let changed_run = render(&changed_project, Some(&cache), &changed_cached);
    check_success(&changed_run);
    assert_eq!(
        assert_cache_stats(&changed_run, "hits=2 misses=1", 3),
        cache_available,
        "{}",
        stats(&changed_run)
    );
    let changed_reference = render(&changed_project, None, &changed_uncached);
    check_success(&changed_reference);
    assert_eq!(
        std::fs::read(&changed_cached).unwrap(),
        std::fs::read(&changed_uncached).unwrap()
    );

    let voice_changed = source.replacen(r#""value": 0.7"#, r#""value": 0.65"#, 1);
    let voice_project = write_project(&directory, "changed-voice.json", &voice_changed);
    let voice_cached = directory.join("voice-cached.wav");
    let voice_uncached = directory.join("voice-uncached.wav");
    let voice_run = render(&voice_project, Some(&cache), &voice_cached);
    check_success(&voice_run);
    assert_eq!(
        assert_cache_stats(&voice_run, "hits=2 misses=1", 3),
        cache_available,
        "{}",
        stats(&voice_run)
    );
    let voice_reference = render(&voice_project, None, &voice_uncached);
    check_success(&voice_reference);
    assert_eq!(
        std::fs::read(&voice_uncached).unwrap(),
        std::fs::read(&voice_cached).unwrap()
    );

    let mix_changed = source.replacen(r#""value": 0.8"#, r#""value": 0.75"#, 1);
    let mix_project = write_project(&directory, "changed-mix.json", &mix_changed);
    let mix_cached = directory.join("mix-cached.wav");
    let mix_uncached = directory.join("mix-uncached.wav");
    let mix_run = render(&mix_project, Some(&cache), &mix_cached);
    check_success(&mix_run);
    assert_eq!(
        assert_cache_stats(&mix_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&mix_run)
    );
    let mix_reference = render(&mix_project, None, &mix_uncached);
    check_success(&mix_reference);
    assert_eq!(
        std::fs::read(&mix_uncached).unwrap(),
        std::fs::read(&mix_cached).unwrap()
    );

    let tempo_changed = source.replacen(r#""base_bpm": "120/1""#, r#""base_bpm": "121/1""#, 1);
    let tempo_project = write_project(&directory, "changed-tempo.json", &tempo_changed);
    let tempo_run = render(&tempo_project, Some(&cache), &directory.join("tempo.wav"));
    check_success(&tempo_run);
    assert_eq!(
        assert_cache_stats(&tempo_run, "hits=0 misses=3", 3),
        cache_available,
        "{}",
        stats(&tempo_run)
    );

    let rate_changed = source.replacen(r#""sample_rate": 48000"#, r#""sample_rate": 44100"#, 1);
    let rate_project = write_project(&directory, "changed-rate.json", &rate_changed);
    let rate_run = render(&rate_project, Some(&cache), &directory.join("rate.wav"));
    check_success(&rate_run);
    assert_eq!(
        assert_cache_stats(&rate_run, "hits=0 misses=3", 3),
        cache_available,
        "{}",
        stats(&rate_run)
    );

    // Corrupt one valid entry. The next render must reject it, regenerate it,
    // and still produce the same complete WAV as the uncached path.
    if cache_available {
        for entry in std::fs::read_dir(&cache).unwrap().filter_map(Result::ok) {
            if entry.path().extension().is_some_and(|ext| ext == "fsc") {
                let mut bytes = std::fs::read(entry.path()).unwrap();
                *bytes.last_mut().unwrap() ^= 0x40;
                std::fs::write(entry.path(), bytes).unwrap();
            }
        }
    }
    let recovered = directory.join("recovered.wav");
    let recovery_run = render(&changed_project, Some(&cache), &recovered);
    check_success(&recovery_run);
    assert_eq!(
        assert_cache_stats(&recovery_run, "hits=0 misses=3", 3),
        cache_available,
        "{}",
        stats(&recovery_run)
    );
    assert_eq!(
        std::fs::read(&changed_uncached).unwrap(),
        std::fs::read(&recovered).unwrap()
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn pitch_formant_and_amplitude_curves_participate_in_renderer_identity() {
    let directory = temp_dir("curves");
    let source = include_str!("../../../examples/authoring/ipa_vocalise_formant_arrangement.json");
    let project = write_project(&directory, "vocalise.json", source);
    let cache = directory.join("cache");
    let first = render(&project, Some(&cache), &directory.join("first.wav"));
    check_success(&first);
    let second = render(&project, Some(&cache), &directory.join("second.wav"));
    check_success(&second);
    let cache_available = assert_cache_stats(&second, "hits=2 misses=0", 2);

    let curve_changed = source.replacen(r#""ratio": 0.98"#, r#""ratio": 0.99"#, 1);
    assert_ne!(curve_changed, source);
    let changed = write_project(&directory, "curve-changed.json", &curve_changed);
    let changed_run = render(&changed, Some(&cache), &directory.join("curve.wav"));
    check_success(&changed_run);
    assert_eq!(
        assert_cache_stats(&changed_run, "hits=1 misses=1", 2),
        cache_available,
        "{}",
        stats(&changed_run)
    );
    let reference = render(&changed, None, &directory.join("curve-reference.wav"));
    check_success(&reference);
    assert_eq!(
        std::fs::read(directory.join("curve.wav")).unwrap(),
        std::fs::read(directory.join("curve-reference.wav")).unwrap()
    );

    let formant_changed = source.replacen(r#""frequency_hz": 445"#, r#""frequency_hz": 446"#, 1);
    assert_ne!(formant_changed, source);
    let changed = write_project(&directory, "formant-changed.json", &formant_changed);
    let formant_run = render(&changed, Some(&cache), &directory.join("formant.wav"));
    check_success(&formant_run);
    assert_eq!(
        assert_cache_stats(&formant_run, "hits=1 misses=1", 2),
        cache_available,
        "{}",
        stats(&formant_run)
    );

    let amplitude_changed = source.replacen(r#""gain": 0.65"#, r#""gain": 0.66"#, 1);
    assert_ne!(amplitude_changed, source);
    let changed = write_project(&directory, "amplitude-changed.json", &amplitude_changed);
    let amplitude_run = render(&changed, Some(&cache), &directory.join("amplitude.wav"));
    check_success(&amplitude_run);
    assert_eq!(
        assert_cache_stats(&amplitude_run, "hits=1 misses=1", 2),
        cache_available,
        "{}",
        stats(&amplitude_run)
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn gm_model_version_participates_in_persistent_renderer_identity() {
    let directory = temp_dir("gm-model-version");
    let source = include_str!("../../../examples/authoring/gm_guitar_model_versions.json");
    let project = write_project(&directory, "guitar.json", source);
    let cache = directory.join("cache");
    let cold = render(&project, Some(&cache), &directory.join("cold.wav"));
    check_success(&cold);
    let warm = render(&project, Some(&cache), &directory.join("warm.wav"));
    check_success(&warm);
    let cache_available = assert_cache_stats(&warm, "hits=4 misses=0", 4);

    let edited_source = source.replacen(
        r#""model_version": { "kind": "literal", "value": 2 }"#,
        r#""model_version": { "kind": "literal", "value": 1 }"#,
        1,
    );
    assert_ne!(edited_source, source);
    let edited_project = write_project(&directory, "guitar-model-edited.json", &edited_source);
    let edited_cached_path = directory.join("edited-cached.wav");
    let edited_run = render(&edited_project, Some(&cache), &edited_cached_path);
    check_success(&edited_run);
    assert_eq!(
        assert_cache_stats(&edited_run, "hits=3 misses=1", 4),
        cache_available,
        "{}",
        stats(&edited_run)
    );
    let edited_uncached_path = directory.join("edited-uncached.wav");
    let reference = render(&edited_project, None, &edited_uncached_path);
    check_success(&reference);
    assert_eq!(
        std::fs::read(edited_cached_path).unwrap(),
        std::fs::read(edited_uncached_path).unwrap()
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn persistent_cache_is_shared_by_full_node_stem_and_exact_range_renders() {
    let directory = temp_dir("node-stem-sharing");
    let project = write_project(
        &directory,
        "project.json",
        include_str!("../../../examples/early_cli/multi_part_project.json"),
    );
    let cache = directory.join("cache");
    let full_uncached = directory.join("full-uncached.wav");
    let full_cached = directory.join("full-cached.wav");
    check_success(&render(&project, None, &full_uncached));
    let cold = render(&project, Some(&cache), &full_cached);
    check_success(&cold);
    let cache_available = assert_cache_stats(&cold, "hits=0 misses=3", 3);

    let node_cached_path = directory.join("node-cached.wav");
    let node_run = node_render(&project, "lead", Some(&cache), &node_cached_path, false);
    check_success(&node_run);
    assert_eq!(
        assert_cache_stats(&node_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&node_run)
    );
    let node_reference_path = directory.join("node-reference.wav");
    check_success(&node_render(
        &project,
        "lead",
        None,
        &node_reference_path,
        false,
    ));
    assert_eq!(
        std::fs::read(&node_cached_path).unwrap(),
        std::fs::read(&node_reference_path).unwrap()
    );

    let request = write_project(
        &directory,
        "stems.json",
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"lead","node_id":"lead","port_id":"audio"},{"id":"bass","node_id":"bass","port_id":"audio"}]}"#,
    );
    let stems_cached = directory.join("stems-cached");
    let stem_run = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["stems", "render"])
        .arg(&project)
        .arg("--request")
        .arg(&request)
        .arg("--output-dir")
        .arg(&stems_cached)
        .arg("--cache-dir")
        .arg(&cache)
        .output()
        .unwrap();
    check_success(&stem_run);
    assert_eq!(
        assert_cache_stats(&stem_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&stem_run)
    );
    assert_eq!(
        std::fs::read(stems_cached.join("lead.wav")).unwrap(),
        std::fs::read(&node_reference_path).unwrap()
    );
    let exact_cached = directory.join("node-exact-cached.wav");
    let exact_reference = directory.join("node-exact-reference.wav");
    let exact_run = node_render(&project, "lead", Some(&cache), &exact_cached, true);
    check_success(&exact_run);
    assert_eq!(
        assert_cache_stats(&exact_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&exact_run)
    );
    check_success(&node_render(&project, "lead", None, &exact_reference, true));
    assert_eq!(
        std::fs::read(&exact_cached).unwrap(),
        std::fs::read(&exact_reference).unwrap()
    );
    let stem_range_cached = directory.join("stem-range-cached");
    let stem_range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["stems", "render"])
        .arg(&project)
        .arg("--request")
        .arg(&request)
        .arg("--output-dir")
        .arg(&stem_range_cached)
        .arg("--range")
        .arg("0f:100f")
        .arg("--cache-dir")
        .arg(&cache)
        .output()
        .unwrap();
    check_success(&stem_range);
    assert_eq!(
        assert_cache_stats(&stem_range, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&stem_range)
    );
    assert_eq!(
        std::fs::read(stem_range_cached.join("lead.wav")).unwrap(),
        std::fs::read(&exact_cached).unwrap()
    );

    let stem_first_cache = directory.join("stem-first-cache");
    let stem_first_output = directory.join("stem-first-output");
    let stem_first = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["stems", "render"])
        .arg(&project)
        .arg("--request")
        .arg(&request)
        .arg("--output-dir")
        .arg(&stem_first_output)
        .arg("--cache-dir")
        .arg(&stem_first_cache)
        .output()
        .unwrap();
    check_success(&stem_first);
    assert_eq!(
        assert_cache_stats(&stem_first, "hits=0 misses=3", 3),
        cache_available,
        "{}",
        stats(&stem_first)
    );
    let full_after_stem = directory.join("full-after-stem.wav");
    let full_after_stem_run = render(&project, Some(&stem_first_cache), &full_after_stem);
    check_success(&full_after_stem_run);
    assert_eq!(
        assert_cache_stats(&full_after_stem_run, "hits=3 misses=0", 3),
        cache_available,
        "{}",
        stats(&full_after_stem_run)
    );
    assert_eq!(
        std::fs::read(&full_uncached).unwrap(),
        std::fs::read(&full_after_stem).unwrap()
    );

    let locked_cache = directory.join("locked-cache");
    std::fs::create_dir_all(&locked_cache).unwrap();
    std::fs::write(
        locked_cache.join(".functone-cache-lock"),
        b"another process",
    )
    .unwrap();
    let locked_output = directory.join("locked-cache-fallback.wav");
    let locked_run = render(&project, Some(&locked_cache), &locked_output);
    check_success(&locked_run);
    assert!(stats(&locked_run).contains("persistent_sequence_cache disabled"));
    assert_eq!(
        std::fs::read(&full_uncached).unwrap(),
        std::fs::read(&locked_output).unwrap()
    );
    let zero_capacity_cache = directory.join("zero-capacity-cache");
    let zero_capacity_output = directory.join("zero-capacity.wav");
    let zero_capacity_run = Command::new(env!("CARGO_BIN_EXE_functone"))
        .arg("render")
        .arg(&project)
        .arg("--cache-dir")
        .arg(&zero_capacity_cache)
        .args(["--cache-max-bytes", "0", "--json", "-o"])
        .arg(&zero_capacity_output)
        .output()
        .unwrap();
    check_success(&zero_capacity_run);
    assert_eq!(
        assert_cache_stats(&zero_capacity_run, "configured_entry_limit", 3),
        cache_available,
        "{}",
        stats(&zero_capacity_run)
    );
    assert_eq!(
        std::fs::read(&full_uncached).unwrap(),
        std::fs::read(&zero_capacity_output).unwrap()
    );

    let info = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["cache", "info", "--cache-dir"])
        .arg(&cache)
        .args(["--json"])
        .output()
        .unwrap();
    check_success(&info);
    let info_json = String::from_utf8(info.stdout).unwrap();
    let expected_entries = if cache_available { 3 } else { 0 };
    assert!(
        info_json.contains(&format!("\"entries\":{expected_entries}")),
        "{info_json}"
    );
    assert!(info_json.contains("\"bytes\":"), "{info_json}");
    let prune = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["cache", "prune", "--cache-dir"])
        .arg(&cache)
        .args(["--cache-max-bytes", "0"])
        .output()
        .unwrap();
    check_success(&prune);
    let info_after_prune = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["cache", "info", "--cache-dir"])
        .arg(&cache)
        .args(["--json"])
        .output()
        .unwrap();
    check_success(&info_after_prune);
    assert!(String::from_utf8_lossy(&info_after_prune.stdout).contains("\"entries\":0"));
    let clear = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["cache", "clear", "--cache-dir"])
        .arg(&cache)
        .output()
        .unwrap();
    check_success(&clear);
    let after_clear = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["cache", "info", "--cache-dir"])
        .arg(&cache)
        .args(["--json"])
        .output()
        .unwrap();
    check_success(&after_clear);
    let after_clear_json = String::from_utf8(after_clear.stdout).unwrap();
    assert!(
        after_clear_json.contains("\"entries\":0"),
        "{after_clear_json}"
    );
    let _ = std::fs::remove_dir_all(directory);
}
