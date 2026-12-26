use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-plugin-registry-config-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}

fn list(root: &PathBuf, registry: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_functone"));
    command
        .args(["plugin", "list", "--json"])
        .env("FUNCTONE_PLUGIN_DIR", root);
    if let Some(registry) = registry {
        command.env("FUNCTONE_PLUGIN_REGISTRY", registry);
    } else {
        command.env_remove("FUNCTONE_PLUGIN_REGISTRY");
    }
    command.output().unwrap()
}

#[test]
fn unset_registry_preserves_local_manager_and_invalid_settings_fail_closed() {
    let root = temp();
    let local_only = list(&root, None);
    assert!(
        local_only.status.success(),
        "{}",
        String::from_utf8_lossy(&local_only.stderr)
    );

    let empty = list(&root, Some(""));
    assert!(!empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stderr).contains("explicitly set but empty"));

    let malformed = root.join("malformed.json");
    fs::write(
        &malformed,
        r#"{"registry_version":1,"registry_version":1,"plugins":[]}"#,
    )
    .unwrap();
    let invalid = list(&root, Some(malformed.to_str().unwrap()));
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("invalid Plugin Registry JSON"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn registry_file_symlink_is_accepted_but_size_is_bounded() {
    let root = temp();
    let target = root.join("registry-target.json");
    fs::write(&target, r#"{"registry_version":1,"plugins":[]}"#).unwrap();
    #[cfg(unix)]
    {
        let link = root.join("registry-link.json");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let result = list(&root, Some(link.to_str().unwrap()));
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let large = root.join("large.json");
    fs::write(&large, vec![b' '; 1024 * 1024 + 1]).unwrap();
    let result = list(&root, Some(large.to_str().unwrap()));
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("byte limit"));
    let _ = fs::remove_dir_all(root);
}
