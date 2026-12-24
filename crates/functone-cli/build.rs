use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn collect_rust_files(directory: &Path, output: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut entries = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_rust_files(&path, output);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            output.push(path);
        }
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let workspace = manifest
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let mut files = Vec::new();
    let mut hash = Sha256::new();
    for crate_name in [
        "functone-cli",
        "functone-analysis",
        "functone-core",
        "functone-dsp",
        "functone-math",
        "functone-project",
        "functone-seq",
        "functone-plugin-api",
        "functone-plugin-host",
    ] {
        let source_directory = workspace.join("crates").join(crate_name).join("src");
        // Watching the directory itself makes additions/removals of Rust
        // source files rerun this build script so the implementation digest
        // cannot silently omit a newly created module.
        println!("cargo:rerun-if-changed={}", source_directory.display());
        collect_rust_files(&source_directory, &mut files);
        let crate_manifest = workspace.join("crates").join(crate_name).join("Cargo.toml");
        println!("cargo:rerun-if-changed={}", crate_manifest.display());
        hash_file(&mut hash, workspace, &crate_manifest);
    }
    files.sort();
    let build_script = manifest.join("build.rs");
    println!("cargo:rerun-if-changed={}", build_script.display());
    hash_file(&mut hash, workspace, &build_script);
    let lockfile = workspace.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lockfile.display());
    hash_file(&mut hash, workspace, &lockfile);
    let workspace_manifest = workspace.join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", workspace_manifest.display());
    hash_file(&mut hash, workspace, &workspace_manifest);
    let cargo_config = workspace.join(".cargo/config.toml");
    if cargo_config.is_file() {
        println!("cargo:rerun-if-changed={}", cargo_config.display());
        hash_file(&mut hash, workspace, &cargo_config);
    }
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        hash_file(&mut hash, workspace, file);
    }
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let rustc_version = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_else(|| "rustc-version-unknown".into());
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_else(|_| "unknown".into());
    let target_features = std::env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "unknown".into());
    let optimization = std::env::var("OPT_LEVEL").unwrap_or_else(|_| "unknown".into());
    let debug = std::env::var("DEBUG").unwrap_or_else(|_| "unknown".into());
    let rustflags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let mut cargo_features = std::env::vars()
        .filter(|(name, _)| name.starts_with("CARGO_FEATURE_"))
        .collect::<Vec<_>>();
    cargo_features.sort();
    let feature_set = cargo_features
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join(";");
    println!(
        "cargo:rustc-env=FUNCTONE_RENDER_IMPLEMENTATION_ID={:x}",
        hash.finalize()
    );
    println!("cargo:rustc-env=FUNCTONE_BUILD_RUSTC_VERSION={rustc_version}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_TARGET_ENV={target_env}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_TARGET_FEATURES={target_features}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_PROFILE={profile}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_OPT_LEVEL={optimization}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_DEBUG={debug}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_RUSTFLAGS={rustflags}");
    println!("cargo:rustc-env=FUNCTONE_BUILD_FEATURE_SET={feature_set}");
    println!("cargo:rerun-if-env-changed=RUSTC");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_FEATURE");
    println!("cargo:rerun-if-env-changed=PROFILE");
    println!("cargo:rerun-if-env-changed=OPT_LEVEL");
    println!("cargo:rerun-if-env-changed=DEBUG");
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");
}

fn hash_file(hash: &mut Sha256, workspace: &Path, file: &Path) {
    let relative = file.strip_prefix(workspace).expect("file under workspace");
    hash.update(relative.to_string_lossy().as_bytes());
    hash.update([0]);
    hash.update(std::fs::read(file).expect("read source for render fingerprint"));
    hash.update([0]);
}
