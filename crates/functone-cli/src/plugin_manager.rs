use sha2::Digest;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static STAGE_ID: AtomicU64 = AtomicU64::new(0);

pub(crate) fn plugin_root() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("FUNCTONE_PLUGIN_DIR") {
        if path.is_empty() {
            return Err("FUNCTONE_PLUGIN_DIR is empty".into());
        }
        return Ok(PathBuf::from(path));
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(path) = std::env::var_os("XDG_DATA_HOME") {
            if path.is_empty() {
                return Err("XDG_DATA_HOME is empty".into());
            }
            return Ok(PathBuf::from(path).join("functone/plugins"));
        }
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        return Ok(PathBuf::from(home).join(".local/share/functone/plugins"));
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        return Ok(PathBuf::from(home).join("Library/Application Support/functone/plugins"));
    }
    #[cfg(target_os = "windows")]
    {
        let data = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
        return Ok(PathBuf::from(data).join("functone/plugins"));
    }
    #[allow(unreachable_code)]
    Err("no default Plugin data directory is defined for this platform".into())
}

fn validate_segment(value: &str, version: bool) -> Result<(), String> {
    let valid = if version {
        let mut parts = value.split('.');
        (0..3).all(|_| {
            parts.next().is_some_and(|part| {
                !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
            })
        }) && parts.next().is_none()
    } else {
        !value.is_empty()
            && value.len() <= 64
            && value.bytes().enumerate().all(|(index, byte)| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || (index > 0 && matches!(byte, b'.' | b'_' | b'-'))
            })
    };
    if valid {
        Ok(())
    } else {
        Err(format!(
            "invalid Plugin {} `{value}`",
            if version { "version" } else { "ID" }
        ))
    }
}

pub(super) fn validate_id_version(id: &str, version: &str) -> Result<(), String> {
    validate_segment(id, false)?;
    validate_segment(version, true)
}

fn installed_path(root: &Path, id: &str, version: &str) -> Result<PathBuf, String> {
    validate_segment(id, false)?;
    validate_segment(version, true)?;
    Ok(root.join(id).join(version))
}

fn ensure_real_directory(path: &Path, create: bool) -> Result<(), String> {
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => current.push(prefix.as_os_str()),
            Component::RootDir => current.push(component.as_os_str()),
            Component::Normal(name) => {
                current.push(name);
                match fs::symlink_metadata(&current) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        return Err(format!(
                            "Plugin directory path contains a symlink: {}",
                            current.display()
                        ));
                    }
                    Ok(metadata) if !metadata.is_dir() => {
                        return Err(format!(
                            "Plugin path component is not a directory: {}",
                            current.display()
                        ));
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound && create => {
                        match fs::create_dir(&current) {
                            Ok(()) => {}
                            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                                let metadata = fs::symlink_metadata(&current).map_err(|error| {
                                    format!(
                                        "cannot inspect Plugin directory {}: {error}",
                                        current.display()
                                    )
                                })?;
                                if !metadata.is_dir() || metadata.file_type().is_symlink() {
                                    return Err(format!(
                                        "Plugin directory path is not a real directory: {}",
                                        current.display()
                                    ));
                                }
                            }
                            Err(error) => {
                                return Err(format!(
                                    "cannot create Plugin directory {}: {error}",
                                    current.display()
                                ));
                            }
                        }
                    }
                    Err(error) => {
                        return Err(format!(
                            "cannot access Plugin directory {}: {error}",
                            current.display()
                        ));
                    }
                }
            }
            Component::CurDir => {}
            Component::ParentDir => return Err("Plugin directory must not contain `..`".into()),
        }
    }
    Ok(())
}

fn stage_directory(parent: &Path) -> Result<PathBuf, String> {
    for _ in 0..64 {
        let serial = STAGE_ID.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".install-{}-{serial}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot create Plugin staging directory: {error}")),
        }
    }
    Err("cannot allocate a unique Plugin staging directory".into())
}

struct StagingDirectory {
    path: PathBuf,
    published: bool,
}
impl Drop for StagingDirectory {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct InstallLock(PathBuf);
impl Drop for InstallLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn install(source: &Path) -> Result<(), String> {
    match functone_plugin_host::validate_bundle_versioned(source)
        .map_err(|error| format!("invalid source Plugin Bundle: {error}"))?
    {
        functone_plugin_host::ValidatedBundleVersioned::V1(_) => {
            install_to(source, &plugin_root()?)
        }
        functone_plugin_host::ValidatedBundleVersioned::V2(_) => {
            install_v2_to(source, &plugin_root()?)
        }
        functone_plugin_host::ValidatedBundleVersioned::V3(_) => {
            install_v3_to(source, &plugin_root()?)
        }
    }
}

fn install_v3_to(source: &Path, root: &Path) -> Result<(), String> {
    let bundle = functone_plugin_host::validate_bundle_v3(source)
        .map_err(|error| format!("invalid source Plugin Bundle: {error}"))?;
    let bundle_data_files = read_v3_bundle_data_files(&bundle)?;
    if let Some(declarative) =
        registry_entry(&bundle.manifest.plugin_id, &bundle.manifest.plugin_version)?
    {
        if declarative.manifest_version != 3
            || !bundle
                .module_sha256
                .eq_ignore_ascii_case(&declarative.module_sha256)
            || !bundle
                .manifest_sha256
                .eq_ignore_ascii_case(&declarative.manifest_sha256)
        {
            return Err(format!(
                "Plugin Store conflict for {} v{}: refusing to install a different local Module or Manifest than the declarative Registry",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            ));
        }
    }
    ensure_real_directory(root, true)?;
    let id_dir = root.join(&bundle.manifest.plugin_id);
    ensure_real_directory(&id_dir, true)?;
    let destination = installed_path(
        root,
        &bundle.manifest.plugin_id,
        &bundle.manifest.plugin_version,
    )?;
    let lock_path = id_dir.join(format!(".install-{}.lock", bundle.manifest.plugin_version));
    let lock = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "Plugin {} v{} installation is already in progress; retry after it finishes",
                    bundle.manifest.plugin_id, bundle.manifest.plugin_version
                )
            } else {
                format!("cannot acquire Plugin install lock: {error}")
            }
        })?;
    let _lock = InstallLock(lock_path);
    drop(lock);
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            return Err(format!(
                "Plugin {} v{} already exists; refusing overwrite",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect install destination: {error}")),
    }
    let staging = StagingDirectory {
        path: stage_directory(&id_dir)?,
        published: false,
    };
    let module_name = Path::new(&bundle.manifest.module);
    let staged_module = staging.path.join(module_name);
    if let Some(parent) = staged_module.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create staged module path: {error}"))?;
    }
    copy_new(
        &bundle.root.join("plugin.json"),
        &staging.path.join("plugin.json"),
    )?;
    copy_new(&bundle.root.join(module_name), &staged_module)?;
    for (relative, bytes) in &bundle_data_files {
        let staged = staging.path.join(relative);
        if let Some(parent) = staged.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create staged Bundle data directory: {error}"))?;
        }
        write_new_bytes(&staged, bytes)?;
    }
    let checked = functone_plugin_host::validate_bundle_v3(&staging.path)
        .map_err(|error| format!("staged Plugin verification failed: {error}"))?;
    if checked.manifest.plugin_id != bundle.manifest.plugin_id
        || checked.manifest.plugin_version != bundle.manifest.plugin_version
        || checked.module_sha256 != bundle.module_sha256
        || checked.manifest_sha256 != bundle.manifest_sha256
    {
        return Err("staged Plugin identity changed during installation".into());
    }
    read_v3_bundle_data_files(&checked)?;
    fs::rename(&staging.path, &destination)
        .map_err(|error| format!("cannot publish installed Plugin Bundle: {error}"))?;
    let mut staging = staging;
    staging.published = true;
    println!(
        "Installed {} v{}",
        bundle.manifest.plugin_id, bundle.manifest.plugin_version
    );
    Ok(())
}

pub(crate) fn read_v3_bundle_data_files(
    bundle: &functone_plugin_host::ValidatedBundleV3,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut total = 0usize;
    let mut files = Vec::new();
    for declaration in &bundle.manifest.data_assets {
        let Some(relative) = &declaration.bundle_file else {
            continue;
        };
        let remaining = (bundle.manifest.resources.max_assets_bytes as usize)
            .min(functone_plugin_api::v2::MAX_ASSET_BYTES as usize)
            .checked_sub(total)
            .ok_or("Bundle static data exceeds aggregate byte limit")?;
        let bytes = crate::plugin_data::read_bounded_regular_file(
            &bundle.root,
            relative,
            remaining.min(declaration.max_bytes as usize),
        )
        .map_err(|error| format!("invalid Manifest v3 Bundle data file: {error}"))?;
        let actual = format!("{:x}", sha2::Sha256::digest(&bytes));
        let expected = declaration.sha256.as_deref().ok_or_else(|| {
            format!(
                "Bundle data `{}` is missing its Manifest hash",
                declaration.id
            )
        })?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "Bundle data `{}` SHA-256 does not match Manifest",
                declaration.id
            ));
        }
        total = total
            .checked_add(bytes.len())
            .ok_or("Bundle static data byte count overflow")?;
        files.push((relative.clone(), bytes));
    }
    Ok(files)
}

fn write_new_bytes(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|error| format!("cannot create staged Bundle data file: {error}"))?;
    output
        .write_all(bytes)
        .map_err(|error| format!("cannot stage Bundle data file: {error}"))?;
    output
        .sync_all()
        .map_err(|error| format!("cannot sync staged Bundle data file: {error}"))
}

fn install_v2_to(source: &Path, root: &Path) -> Result<(), String> {
    let bundle = functone_plugin_host::validate_bundle_v2(source)
        .map_err(|error| format!("invalid source Plugin Bundle: {error}"))?;
    if let Some(declarative) =
        registry_entry(&bundle.manifest.plugin_id, &bundle.manifest.plugin_version)?
    {
        if declarative.manifest_version != 2
            || !bundle
                .module_sha256
                .eq_ignore_ascii_case(&declarative.module_sha256)
            || !bundle
                .manifest_sha256
                .eq_ignore_ascii_case(&declarative.manifest_sha256)
        {
            return Err(format!(
                "Plugin Store conflict for {} v{}: refusing to install a different local Module or Manifest than the declarative Registry",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            ));
        }
    }
    ensure_real_directory(root, true)?;
    let id_dir = root.join(&bundle.manifest.plugin_id);
    ensure_real_directory(&id_dir, true)?;
    let destination = installed_path(
        root,
        &bundle.manifest.plugin_id,
        &bundle.manifest.plugin_version,
    )?;
    let lock_path = id_dir.join(format!(".install-{}.lock", bundle.manifest.plugin_version));
    let lock = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "Plugin {} v{} installation is already in progress; retry after it finishes",
                    bundle.manifest.plugin_id, bundle.manifest.plugin_version
                )
            } else {
                format!("cannot acquire Plugin install lock: {error}")
            }
        })?;
    let _lock = InstallLock(lock_path);
    drop(lock);
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            return Err(format!(
                "Plugin {} v{} already exists; refusing overwrite",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect install destination: {error}")),
    }
    let staging = StagingDirectory {
        path: stage_directory(&id_dir)?,
        published: false,
    };
    let module_name = Path::new(&bundle.manifest.module);
    let staged_module = staging.path.join(module_name);
    if let Some(parent) = staged_module.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create staged module path: {error}"))?;
    }
    copy_new(
        &bundle.root.join("plugin.json"),
        &staging.path.join("plugin.json"),
    )?;
    copy_new(&bundle.root.join(module_name), &staged_module)?;
    let checked = functone_plugin_host::validate_bundle_v2(&staging.path)
        .map_err(|error| format!("staged Plugin verification failed: {error}"))?;
    if checked.manifest.plugin_id != bundle.manifest.plugin_id
        || checked.manifest.plugin_version != bundle.manifest.plugin_version
        || checked.module_sha256 != bundle.module_sha256
        || checked.manifest_sha256 != bundle.manifest_sha256
    {
        return Err("staged Plugin identity changed during installation".into());
    }
    fs::rename(&staging.path, &destination)
        .map_err(|error| format!("cannot publish installed Plugin Bundle: {error}"))?;
    let mut staging = staging;
    staging.published = true;
    println!(
        "Installed {} v{} at {}",
        bundle.manifest.plugin_id,
        bundle.manifest.plugin_version,
        destination.display()
    );
    Ok(())
}

fn install_to(source: &Path, root: &Path) -> Result<(), String> {
    let bundle = functone_plugin_host::validate_bundle(source)
        .map_err(|error| format!("invalid source Plugin Bundle: {error}"))?;
    if let Some(declarative) =
        registry_entry(&bundle.manifest.plugin_id, &bundle.manifest.plugin_version)?
    {
        if !bundle
            .module_sha256
            .eq_ignore_ascii_case(&declarative.module_sha256)
            || !bundle
                .manifest_sha256
                .eq_ignore_ascii_case(&declarative.manifest_sha256)
        {
            return Err(format!(
                "Plugin Store conflict for {} v{}: refusing to install a different local Module or Manifest than the declarative Registry",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            ));
        }
    }
    ensure_real_directory(root, true)?;
    let id_dir = root.join(&bundle.manifest.plugin_id);
    ensure_real_directory(&id_dir, true)?;
    let destination = installed_path(
        root,
        &bundle.manifest.plugin_id,
        &bundle.manifest.plugin_version,
    )?;
    let lock_path = id_dir.join(format!(".install-{}.lock", bundle.manifest.plugin_version));
    let mut lock = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "Plugin {} v{} installation is already in progress; retry after it finishes",
                    bundle.manifest.plugin_id, bundle.manifest.plugin_version
                )
            } else {
                format!("cannot acquire Plugin install lock: {error}")
            }
        })?;
    let _lock = InstallLock(lock_path);
    writeln!(lock, "{}", std::process::id())
        .map_err(|error| format!("cannot write Plugin install lock: {error}"))?;
    lock.sync_all()
        .map_err(|error| format!("cannot sync Plugin install lock: {error}"))?;
    drop(lock);
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            let existing =
                functone_plugin_host::validate_bundle(&destination).map_err(|error| {
                    format!(
                        "Plugin {} v{} already exists but is invalid: {error}",
                        bundle.manifest.plugin_id, bundle.manifest.plugin_version
                    )
                })?;
            return Err(format!(
                "Plugin {} v{} is already installed (SHA-256 {}); refusing overwrite",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version, existing.module_sha256
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect install destination: {error}")),
    }
    let staging = StagingDirectory {
        path: stage_directory(&id_dir)?,
        published: false,
    };
    let module_name = Path::new(&bundle.manifest.module);
    let staged_module = staging.path.join(module_name);
    if let Some(parent) = staged_module.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create staged module path: {error}"))?;
    }
    copy_new(
        &bundle.root.join("plugin.json"),
        &staging.path.join("plugin.json"),
    )?;
    copy_new(&bundle.root.join(module_name), &staged_module)?;
    let checked = functone_plugin_host::validate_bundle(&staging.path)
        .map_err(|error| format!("staged Plugin verification failed: {error}"))?;
    if checked.manifest.plugin_id != bundle.manifest.plugin_id
        || checked.manifest.plugin_version != bundle.manifest.plugin_version
        || !checked
            .module_sha256
            .eq_ignore_ascii_case(&bundle.module_sha256)
    {
        return Err("staged Plugin identity changed during installation".into());
    }
    fs::rename(&staging.path, &destination).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists || destination.exists() {
            format!(
                "Plugin {} v{} was installed concurrently; refusing overwrite",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            )
        } else {
            format!("cannot publish installed Plugin Bundle: {error}")
        }
    })?;
    let mut staging = staging;
    staging.published = true;
    println!(
        "Installed {} v{} at {}",
        bundle.manifest.plugin_id,
        bundle.manifest.plugin_version,
        destination.display()
    );
    Ok(())
}

fn copy_new(source: &Path, destination: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|error| format!("cannot inspect Bundle file {}: {error}", source.display()))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(format!(
            "Bundle file must be regular and not a symlink: {}",
            source.display()
        ));
    }
    let bytes = fs::read(source)
        .map_err(|error| format!("cannot read Bundle file {}: {error}", source.display()))?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|error| format!("cannot create staged Bundle file: {error}"))?;
    output
        .write_all(&bytes)
        .map_err(|error| format!("cannot copy Bundle file: {error}"))?;
    output
        .sync_all()
        .map_err(|error| format!("cannot sync staged Bundle file: {error}"))?;
    Ok(())
}

#[cfg(any(feature = "plugin-wasmtime", test))]
pub(crate) fn resolve(root: &Path, id: &str, version: &str) -> Result<PathBuf, String> {
    let local = resolve_local_optional(root, id, version)?;
    let registry = registry_entry(id, version)?;
    match (local, registry) {
        (Some(local), Some(declarative)) => {
            if declarative.manifest_version != 1 {
                return Err(format!(
                    "Plugin Store identity {id} v{version} is Manifest v{}; ABI v1 resolution requires Manifest v1",
                    declarative.manifest_version
                ));
            }
            let local_bundle = functone_plugin_host::validate_bundle(&local)
                .map_err(|error| format!("local Plugin {id} v{version} is invalid: {error}"))?;
            compare_store_identity(
                id,
                version,
                &local_bundle.module_sha256,
                &local_bundle.manifest_sha256,
                &declarative.module_sha256,
                &declarative.manifest_sha256,
            )?;
            Ok(declarative.bundle_path)
        }
        (Some(local), None) => Ok(local),
        (None, Some(declarative)) if declarative.manifest_version == 1 => {
            Ok(declarative.bundle_path)
        }
        (None, Some(declarative)) => Err(format!(
            "Plugin Store identity {id} v{version} is Manifest v{}; ABI v1 resolution requires Manifest v1",
            declarative.manifest_version
        )),
        (None, None) => Err(format!(
            "Plugin {id} v{version} is not installed or registered"
        )),
    }
}

/// Resolve and revalidate an ABI v2 bundle. An explicit path has strict
/// precedence: an identity mismatch never falls back to the installed Store.
#[cfg(feature = "plugin-wasmtime")]
pub(crate) fn resolve_v2(
    root: &Path,
    id: &str,
    version: &str,
    module_sha256: &str,
    explicit: Option<&Path>,
) -> Result<functone_plugin_host::ValidatedBundleV2, String> {
    validate_segment(id, false)?;
    validate_segment(version, true)?;
    let validate = |path: &Path| -> Result<functone_plugin_host::ValidatedBundleV2, String> {
        let bundle = functone_plugin_host::validate_bundle_v2(path)
            .map_err(|error| format!("invalid ABI v2 Plugin Bundle {}: {error}", path.display()))?;
        if bundle.manifest.plugin_id != id || bundle.manifest.plugin_version != version {
            return Err(format!(
                "ABI v2 Bundle identity mismatch: Project requires {id} v{version}, found {} v{}",
                bundle.manifest.plugin_id, bundle.manifest.plugin_version
            ));
        }
        if !bundle.module_sha256.eq_ignore_ascii_case(module_sha256) {
            return Err(format!(
                "ABI v2 Module SHA-256 mismatch for {id} v{version}: Project requires {module_sha256}, Bundle is {}",
                bundle.module_sha256
            ));
        }
        Ok(bundle)
    };
    if let Some(path) = explicit {
        return validate(path);
    }

    let local_path = resolve_local_path(root, id, version)?;
    let declarative = registry_entry(id, version)?;
    if let Some(entry) = declarative.as_ref() {
        if entry.manifest_version != 2 {
            return Err(format!(
                "Plugin Registry identity {id} v{version} uses Manifest v{}; ABI v2 resolution requires Manifest v2",
                entry.manifest_version
            ));
        }
    }
    match (local_path, declarative) {
        (Some(local_path), Some(entry)) => {
            let local = validate(&local_path)?;
            if !local
                .module_sha256
                .eq_ignore_ascii_case(&entry.module_sha256)
                || !local
                    .manifest_sha256
                    .eq_ignore_ascii_case(&entry.manifest_sha256)
            {
                return Err(format!(
                    "Plugin Store conflict for {id} v{version}: local and declarative Module or Manifest hashes differ"
                ));
            }
            validate(&entry.bundle_path)
        }
        (Some(path), None) => validate(&path),
        (None, Some(entry)) => validate(&entry.bundle_path),
        (None, None) => Err(format!(
            "ABI v2 Plugin {id} v{version} is not installed or registered"
        )),
    }
}

/// Resolve a Project v2/v3 audio node without weakening Manifest dispatch.
/// Project v3 may use an ABI v2 Manifest v2 bundle when no static data is
/// supplied, or a Manifest v3 bundle when static declarations are required.
#[cfg(feature = "plugin-wasmtime")]
pub(crate) fn resolve_project_v3(
    root: &Path,
    id: &str,
    version: &str,
    module_sha256: &str,
    explicit: Option<&Path>,
) -> Result<functone_plugin_host::ValidatedBundleVersioned, String> {
    validate_segment(id, false)?;
    validate_segment(version, true)?;
    let validate = |path: &Path| -> Result<functone_plugin_host::ValidatedBundleVersioned, String> {
        let bundle = functone_plugin_host::validate_bundle_versioned(path).map_err(|error| {
            format!(
                "invalid Project v3 Plugin Bundle {}: {error}",
                path.display()
            )
        })?;
        let (found_id, found_version, found_module, _, manifest_version) =
            versioned_bundle_identity(&bundle);
        if !matches!(manifest_version, 2 | 3) {
            return Err(format!(
                "Project v3 requires ABI v2 Manifest v2 or v3, found Manifest v{manifest_version}"
            ));
        }
        if found_id != id || found_version != version {
            return Err(format!(
                "Project v3 Plugin identity mismatch: requires {id} v{version}, found {found_id} v{found_version}"
            ));
        }
        if !found_module.eq_ignore_ascii_case(module_sha256) {
            return Err(format!(
                "Project v3 Module SHA-256 mismatch for {id} v{version}"
            ));
        }
        Ok(bundle)
    };
    if let Some(path) = explicit {
        return validate(path);
    }
    let local_path = resolve_local_path(root, id, version)?;
    let declarative = registry_entry(id, version)?;
    if let Some(entry) = &declarative {
        if !matches!(entry.manifest_version, 2 | 3) {
            return Err(format!(
                "Plugin Registry identity {id} v{version} uses Manifest v{}; Project v3 requires Manifest v2 or v3",
                entry.manifest_version
            ));
        }
    }
    match (local_path, declarative) {
        (Some(local_path), Some(entry)) => {
            let local = validate(&local_path)?;
            let (_, _, local_module, local_manifest, local_version) =
                versioned_bundle_identity(&local);
            compare_discovery_identity(
                id,
                version,
                local_module,
                local_manifest,
                local_version,
                &entry,
            )?;
            validate(&entry.bundle_path)
        }
        (Some(path), None) => validate(&path),
        (None, Some(entry)) => validate(&entry.bundle_path),
        (None, None) => Err(format!(
            "Project v3 Plugin {id} v{version} is not installed or registered"
        )),
    }
}

fn resolve_local_path(root: &Path, id: &str, version: &str) -> Result<Option<PathBuf>, String> {
    match fs::symlink_metadata(root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot inspect Plugin Store: {error}")),
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
            return Err("Plugin Store must be a real directory, not a symlink".into());
        }
        Ok(_) => {}
    }
    ensure_real_directory(root, false)?;
    let path = installed_path(root, id, version)?;
    let id_dir = path.parent().ok_or("invalid installed Plugin path")?;
    match fs::symlink_metadata(id_dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot inspect Plugin ID directory: {error}")),
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
            return Err(format!(
                "installed Plugin ID path `{id}` is not a real directory"
            ));
        }
        Ok(_) => {}
    }
    ensure_real_directory(id_dir, false)?;
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "cannot inspect installed Plugin {id} v{version}: {error}"
        )),
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => Err(format!(
            "installed Plugin {id} v{version} path is not a real directory"
        )),
        Ok(_) => Ok(Some(path)),
    }
}

fn resolve_for_discovery(
    root: &Path,
    id: &str,
    version: &str,
) -> Result<(PathBuf, &'static str), String> {
    validate_segment(id, false)?;
    validate_segment(version, true)?;
    let local = resolve_local_path(root, id, version)?;
    let declarative = registry_entry(id, version)?;
    match (local, declarative) {
        (Some(local_path), Some(entry)) => {
            let local_bundle = functone_plugin_host::validate_bundle_versioned(&local_path)
                .map_err(|error| format!("local Plugin {id} v{version} is invalid: {error}"))?;
            let (local_id, local_version, local_module, local_manifest, local_manifest_version) =
                versioned_bundle_identity(&local_bundle);
            if local_id != id || local_version != version {
                return Err(format!(
                    "installed Plugin directory identity does not match its Manifest: {}",
                    local_path.display()
                ));
            }
            compare_discovery_identity(
                id,
                version,
                local_module,
                local_manifest,
                local_manifest_version,
                &entry,
            )?;
            Ok((entry.bundle_path, "declarative"))
        }
        (Some(path), None) => Ok((path, "local")),
        (None, Some(entry)) => Ok((entry.bundle_path, "declarative")),
        (None, None) => Err(format!(
            "Plugin {id} v{version} is not installed or registered"
        )),
    }
}

fn versioned_bundle_identity(
    bundle: &functone_plugin_host::ValidatedBundleVersioned,
) -> (&str, &str, &str, &str, u32) {
    match bundle {
        functone_plugin_host::ValidatedBundleVersioned::V1(bundle) => (
            &bundle.manifest.plugin_id,
            &bundle.manifest.plugin_version,
            &bundle.module_sha256,
            &bundle.manifest_sha256,
            bundle.manifest.manifest_version,
        ),
        functone_plugin_host::ValidatedBundleVersioned::V2(bundle) => (
            &bundle.manifest.plugin_id,
            &bundle.manifest.plugin_version,
            &bundle.module_sha256,
            &bundle.manifest_sha256,
            bundle.manifest.manifest_version,
        ),
        functone_plugin_host::ValidatedBundleVersioned::V3(bundle) => (
            &bundle.manifest.plugin_id,
            &bundle.manifest.plugin_version,
            &bundle.module_sha256,
            &bundle.manifest_sha256,
            bundle.manifest.manifest_version,
        ),
    }
}

fn compare_store_identity(
    id: &str,
    version: &str,
    local_module: &str,
    local_manifest: &str,
    declarative_module: &str,
    declarative_manifest: &str,
) -> Result<(), String> {
    if !local_module.eq_ignore_ascii_case(declarative_module)
        || !local_manifest.eq_ignore_ascii_case(declarative_manifest)
    {
        return Err(format!(
            "Plugin Store conflict for {id} v{version}: local and declarative Module or Manifest hashes differ"
        ));
    }
    Ok(())
}

fn compare_discovery_identity(
    id: &str,
    version: &str,
    local_module: &str,
    local_manifest: &str,
    local_manifest_version: u32,
    declarative: &crate::plugin_registry::CheckedEntry,
) -> Result<(), String> {
    compare_store_identity(
        id,
        version,
        local_module,
        local_manifest,
        &declarative.module_sha256,
        &declarative.manifest_sha256,
    )?;
    if local_manifest_version != declarative.manifest_version {
        return Err(format!(
            "Plugin Store conflict for {id} v{version}: local and declarative Manifest versions differ"
        ));
    }
    Ok(())
}

#[cfg(any(feature = "plugin-wasmtime", test))]
fn resolve_local_optional(root: &Path, id: &str, version: &str) -> Result<Option<PathBuf>, String> {
    match fs::symlink_metadata(root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot inspect Plugin store: {error}")),
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
            return Err("Plugin store must be a real directory, not a symlink".into());
        }
        Ok(_) => {}
    }
    ensure_real_directory(root, false)?;
    let path = installed_path(root, id, version)?;
    let id_dir = path.parent().ok_or("invalid installed Plugin path")?;
    match fs::symlink_metadata(id_dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot inspect Plugin ID directory: {error}")),
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
            return Err(format!("Plugin ID path `{id}` is not a real directory"));
        }
        Ok(_) => {}
    }
    ensure_real_directory(id_dir, false)?;
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "cannot inspect installed Plugin {id} v{version}: {error}"
            ));
        }
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
            return Err(format!(
                "installed Plugin {id} v{version} path is not a real directory"
            ));
        }
        Ok(_) => {}
    }
    let bundle = functone_plugin_host::validate_bundle(&path)
        .map_err(|error| format!("installed Plugin {id} v{version} is invalid: {error}"))?;
    if bundle.manifest.plugin_id != id || bundle.manifest.plugin_version != version {
        return Err(format!(
            "installed Plugin directory identity does not match its Manifest: {}",
            path.display()
        ));
    }
    Ok(Some(path))
}

fn registry_entry(
    id: &str,
    version: &str,
) -> Result<Option<crate::plugin_registry::CheckedEntry>, String> {
    let Some(registry) = crate::plugin_registry::read()? else {
        return Ok(None);
    };
    let Some(entry) = registry
        .plugins
        .iter()
        .find(|entry| entry.id == id && entry.version == version)
    else {
        return Ok(None);
    };
    crate::plugin_registry::checked(entry).map(Some)
}

fn choose_version(root: &Path, id: &str, requested: Option<&str>) -> Result<String, String> {
    validate_segment(id, false)?;
    if let Some(version) = requested {
        validate_segment(version, true)?;
        return Ok(version.to_owned());
    }
    let mut versions = std::collections::BTreeSet::new();
    if root.exists() {
        ensure_real_directory(root, false)?;
        let id_dir = root.join(id);
        match fs::symlink_metadata(&id_dir) {
            Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
                return Err(format!(
                    "installed Plugin ID path is not a real directory: {}",
                    id_dir.display()
                ));
            }
            Ok(_) => {
                for entry in fs::read_dir(&id_dir)
                    .map_err(|error| format!("cannot list Plugin versions: {error}"))?
                {
                    let entry = entry
                        .map_err(|error| format!("cannot read Plugin version entry: {error}"))?;
                    let metadata = entry
                        .file_type()
                        .map_err(|error| format!("cannot inspect Plugin version entry: {error}"))?;
                    if metadata.is_dir() && !metadata.is_symlink() {
                        let version = entry.file_name().to_string_lossy().into_owned();
                        if validate_segment(&version, true).is_ok() {
                            versions.insert(version);
                        }
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot inspect Plugin ID directory: {error}")),
        }
    }
    if let Some(registry) = crate::plugin_registry::read()? {
        versions.extend(
            registry
                .plugins
                .into_iter()
                .filter(|entry| entry.id == id)
                .map(|entry| entry.version),
        );
    }
    choose_from_versions(id, versions)
}

fn choose_from_versions(
    id: &str,
    versions: std::collections::BTreeSet<String>,
) -> Result<String, String> {
    match versions.len() {
        0 => Err(format!("Plugin `{id}` is not installed or registered")),
        1 => Ok(versions.into_iter().next().unwrap()),
        _ => Err(format!(
            "Plugin `{id}` has multiple available versions ({}); specify --version VERSION",
            versions.into_iter().collect::<Vec<_>>().join(", ")
        )),
    }
}

#[derive(serde::Serialize)]
struct ListedPlugin {
    id: String,
    version: String,
    manifest_version: Option<u32>,
    abi_version: Option<u32>,
    module_sha256: Option<String>,
    kind: Option<&'static str>,
    status: String,
    path: String,
    origin: &'static str,
    manifest_sha256: Option<String>,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Plugin commands\n  functone plugin install PATH\n  functone plugin list [--json]\n  functone plugin info ID [--version VERSION] [--json]\n  functone plugin verify ID [--version VERSION] [--json]\n  functone plugin path ID [--version VERSION]\n  functone plugin remove ID --version VERSION\n  functone plugin inspect BUNDLE [--json]\n  functone plugin test BUNDLE [OPTIONS]\nDiscovery validates Manifest v1, v2, or v3 by its explicit manifest_version; unknown versions fail closed. Inspect reports declared capabilities separately from current Host executability and never runs Guest DSP. Manifest v3 declares ABI v2 Create-time static data, but Project v2 and standalone test do not bind those data assets. ABI v1 `plugin test` remains a Source smoke test; ABI v2 `plugin test` runs one persistent Instrument instance with an optional strict Project-v2-shaped Event JSON file, finite block/Fuel settings and PCM24 output. Effects and Resonators are not standalone-testable. Installed bundles are stored below FUNCTONE_PLUGIN_DIR, then XDG_DATA_HOME/functone/plugins on Linux or the platform user data directory. Set FUNCTONE_PLUGIN_REGISTRY to one read-only Nix Store registry JSON; an unset variable preserves local-only resolution. Same-identity paths prefer the declarative bundle after both hashes match. Declarative bundles cannot be removed. Project Source execution uses an explicit --plugin-bundle first, otherwise matching local/declarative bundles; explicit identity mismatch and store conflicts are errors. Tiny builds support management but not execution."
        );
        return Ok(());
    }
    // An explicitly configured Registry is authoritative input. Never ignore
    // an empty, malformed, or unsupported Registry during manager operations.
    let _ = crate::plugin_registry::read()?;
    let root = plugin_root()?;
    match args.get(1).map(String::as_str) {
        Some("install") => {
            if args.len() != 3 { return Err("usage: functone plugin install PATH".into()); }
            install(Path::new(&args[2]))
        }
        Some("list") => list(&root, args),
        Some("info") | Some("verify") | Some("path") => inspect_installed(&root, args),
        Some("remove") => remove(&root, args),
        _ => Err("usage: functone plugin <install PATH|list [--json]|info ID [--version VERSION] [--json]|verify ID [--version VERSION] [--json]|path ID [--version VERSION]|remove ID --version VERSION|inspect PATH|test PATH>".into()),
    }
}

fn list(root: &Path, args: &[String]) -> Result<(), String> {
    if args.len() > 3 || args.get(2).is_some_and(|arg| arg != "--json") {
        return Err("usage: functone plugin list [--json]".into());
    }
    if root.exists() {
        ensure_real_directory(root, false)?;
    }
    let mut entries = Vec::new();
    match fs::read_dir(root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot list Plugin directory: {error}")),
        Ok(ids) => {
            for id_entry in ids {
                let id_entry =
                    id_entry.map_err(|error| format!("cannot read Plugin ID entry: {error}"))?;
                let id_meta = id_entry
                    .file_type()
                    .map_err(|error| format!("cannot inspect Plugin ID entry: {error}"))?;
                if !id_meta.is_dir() || id_meta.is_symlink() {
                    continue;
                }
                let id = id_entry.file_name().to_string_lossy().into_owned();
                if validate_segment(&id, false).is_err() {
                    continue;
                }
                for version_entry in fs::read_dir(id_entry.path())
                    .map_err(|error| format!("cannot list versions for {id}: {error}"))?
                {
                    let version_entry = version_entry
                        .map_err(|error| format!("cannot read Plugin version entry: {error}"))?;
                    let metadata = version_entry
                        .file_type()
                        .map_err(|error| format!("cannot inspect Plugin version entry: {error}"))?;
                    if !metadata.is_dir() || metadata.is_symlink() {
                        continue;
                    }
                    let version = version_entry.file_name().to_string_lossy().into_owned();
                    if validate_segment(&version, true).is_err() {
                        continue;
                    }
                    let path = version_entry.path();
                    let record = match functone_plugin_host::validate_bundle_versioned(&path) {
                        Ok(functone_plugin_host::ValidatedBundleVersioned::V1(bundle)) => {
                            let identity_matches = bundle.manifest.plugin_id == id
                                && bundle.manifest.plugin_version == version;
                            ListedPlugin {
                                id: id.clone(),
                                version,
                                manifest_version: Some(bundle.manifest.manifest_version),
                                abi_version: Some(bundle.manifest.abi_version),
                                module_sha256: identity_matches.then_some(bundle.module_sha256),
                                kind: identity_matches.then_some(
                                    if bundle.manifest.kind
                                        == functone_plugin_host::PluginKind::Source
                                    {
                                        "source"
                                    } else {
                                        "effect"
                                    },
                                ),
                                status: if identity_matches {
                                    "valid"
                                } else {
                                    "invalid: directory identity mismatch"
                                }
                                .into(),
                                path: path.display().to_string(),
                                origin: "local",
                                manifest_sha256: identity_matches.then_some(bundle.manifest_sha256),
                            }
                        }
                        Ok(functone_plugin_host::ValidatedBundleVersioned::V2(bundle)) => {
                            let identity_matches = bundle.manifest.plugin_id == id
                                && bundle.manifest.plugin_version == version;
                            ListedPlugin {
                                id: id.clone(),
                                version,
                                manifest_version: Some(bundle.manifest.manifest_version),
                                abi_version: Some(bundle.manifest.abi_version),
                                module_sha256: identity_matches.then_some(bundle.module_sha256),
                                kind: identity_matches.then_some(match bundle.manifest.kind {
                                    functone_plugin_host::PluginKindV2::Instrument => "instrument",
                                    functone_plugin_host::PluginKindV2::Effect => "effect",
                                    functone_plugin_host::PluginKindV2::Resonator => "resonator",
                                }),
                                status: if identity_matches {
                                    "valid"
                                } else {
                                    "invalid: directory identity mismatch"
                                }
                                .into(),
                                path: path.display().to_string(),
                                origin: "local",
                                manifest_sha256: identity_matches.then_some(bundle.manifest_sha256),
                            }
                        }
                        Ok(functone_plugin_host::ValidatedBundleVersioned::V3(bundle)) => {
                            let identity_matches = bundle.manifest.plugin_id == id
                                && bundle.manifest.plugin_version == version;
                            let data_files_valid = read_v3_bundle_data_files(&bundle).is_ok();
                            ListedPlugin {
                                id: id.clone(),
                                version,
                                manifest_version: Some(3),
                                abi_version: Some(bundle.manifest.abi_version),
                                module_sha256: identity_matches.then_some(bundle.module_sha256),
                                kind: identity_matches.then_some(match bundle.manifest.kind {
                                    functone_plugin_host::PluginKindV2::Instrument => "instrument",
                                    functone_plugin_host::PluginKindV2::Effect => "effect",
                                    functone_plugin_host::PluginKindV2::Resonator => "resonator",
                                }),
                                status: if identity_matches && data_files_valid {
                                    "valid"
                                } else if identity_matches {
                                    "invalid: Manifest v3 Bundle data integrity failure"
                                } else {
                                    "invalid: directory identity mismatch"
                                }
                                .into(),
                                path: path.display().to_string(),
                                origin: "local",
                                manifest_sha256: identity_matches.then_some(bundle.manifest_sha256),
                            }
                        }
                        Err(error) => ListedPlugin {
                            id: id.clone(),
                            version,
                            manifest_version: None,
                            abi_version: None,
                            module_sha256: None,
                            kind: None,
                            status: format!("invalid: {error}"),
                            path: path.display().to_string(),
                            origin: "local",
                            manifest_sha256: None,
                        },
                    };
                    entries.push(record);
                }
            }
        }
    }
    if let Some(registry) = crate::plugin_registry::read()? {
        for entry in &registry.plugins {
            let record = match crate::plugin_registry::checked(entry) {
                Ok(checked) => ListedPlugin {
                    id: entry.id.clone(),
                    version: entry.version.clone(),
                    manifest_version: Some(checked.manifest_version),
                    abi_version: Some(checked.abi_version),
                    module_sha256: Some(checked.module_sha256),
                    kind: Some(checked.kind),
                    status: "valid".into(),
                    path: checked.bundle_path.display().to_string(),
                    origin: "declarative",
                    manifest_sha256: Some(checked.manifest_sha256),
                },
                Err(error) => ListedPlugin {
                    id: entry.id.clone(),
                    version: entry.version.clone(),
                    manifest_version: None,
                    abi_version: None,
                    module_sha256: Some(entry.module_sha256.clone()),
                    kind: None,
                    status: format!("invalid: {error}"),
                    path: entry.bundle.clone(),
                    origin: "declarative",
                    manifest_sha256: Some(entry.manifest_sha256.clone()),
                },
            };
            entries.push(record);
        }
    }
    for index in 0..entries.len() {
        for other in index + 1..entries.len() {
            let same_identity = entries[index].id == entries[other].id
                && entries[index].version == entries[other].version;
            let different_origins = entries[index].origin != entries[other].origin;
            let hashes_differ = entries[index].module_sha256 != entries[other].module_sha256
                || entries[index].manifest_sha256 != entries[other].manifest_sha256;
            if same_identity && different_origins && hashes_differ {
                entries[index].status =
                    "conflict: local/declarative hashes differ; unusable".into();
                entries[other].status =
                    "conflict: local/declarative hashes differ; unusable".into();
            }
        }
    }
    entries.sort_by(|a, b| (&a.id, &a.version).cmp(&(&b.id, &b.version)));
    if args.get(2).is_some_and(|arg| arg == "--json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&entries).map_err(|error| error.to_string())?
        );
    } else if entries.is_empty() {
        println!("No Plugins installed in {}", root.display());
    } else {
        for entry in entries {
            println!(
                "{} v{}  Manifest v{} / ABI v{}  {}  {}  [{}] {}",
                entry.id,
                entry.version,
                entry
                    .manifest_version
                    .map_or_else(|| "unknown".into(), |v| v.to_string()),
                entry
                    .abi_version
                    .map_or_else(|| "unknown".into(), |v| v.to_string()),
                entry.kind.unwrap_or("unknown"),
                entry.status,
                entry.origin,
                entry.path
            );
        }
    }
    Ok(())
}

fn inspect_installed(root: &Path, args: &[String]) -> Result<(), String> {
    let command = args.get(1).map(String::as_str).unwrap_or("");
    let id = args.get(2).ok_or_else(|| {
        format!("usage: functone plugin {command} ID [--version VERSION] [--json]")
    })?;
    let (version, json) = parse_version_json(&args[3..])?;
    if command == "path" && json {
        return Err("plugin path does not support --json".into());
    }
    let version = choose_version(root, id, version.as_deref())?;
    let (path, origin) = resolve_for_discovery(root, id, &version)?;
    if command == "path" {
        println!("{}", path.display());
        return Ok(());
    }
    let bundle = functone_plugin_host::validate_bundle_versioned(&path)
        .map_err(|error| error.to_string())?;
    if let functone_plugin_host::ValidatedBundleVersioned::V3(bundle) = &bundle {
        read_v3_bundle_data_files(bundle)?;
    }
    if command == "verify" {
        let (module_sha256, manifest_sha256, manifest_version, abi_version, kind) = match &bundle {
            functone_plugin_host::ValidatedBundleVersioned::V1(bundle) => (
                &bundle.module_sha256,
                &bundle.manifest_sha256,
                bundle.manifest.manifest_version,
                bundle.manifest.abi_version,
                if bundle.manifest.kind == functone_plugin_host::PluginKind::Source {
                    "source"
                } else {
                    "effect"
                },
            ),
            functone_plugin_host::ValidatedBundleVersioned::V2(bundle) => (
                &bundle.module_sha256,
                &bundle.manifest_sha256,
                bundle.manifest.manifest_version,
                bundle.manifest.abi_version,
                match bundle.manifest.kind {
                    functone_plugin_host::PluginKindV2::Instrument => "instrument",
                    functone_plugin_host::PluginKindV2::Effect => "effect",
                    functone_plugin_host::PluginKindV2::Resonator => "resonator",
                },
            ),
            functone_plugin_host::ValidatedBundleVersioned::V3(bundle) => (
                &bundle.module_sha256,
                &bundle.manifest_sha256,
                bundle.manifest.manifest_version,
                bundle.manifest.abi_version,
                match bundle.manifest.kind {
                    functone_plugin_host::PluginKindV2::Instrument => "instrument",
                    functone_plugin_host::PluginKindV2::Effect => "effect",
                    functone_plugin_host::PluginKindV2::Resonator => "resonator",
                },
            ),
        };
        if json {
            let mut report = serde_json::json!({"id": id,"version": version,"manifest_version": manifest_version,"abi_version": abi_version,"kind": kind,"valid": true,"module_sha256": module_sha256,"manifest_sha256": manifest_sha256,"origin": origin,"path": path});
            if let functone_plugin_host::ValidatedBundleVersioned::V2(bundle) = &bundle {
                report["verification_scope"] = "manifest_and_module_hash_integrity".into();
                report["module_structure_validated"] = serde_json::Value::Bool(false);
                report["guest_dsp_executed"] = serde_json::Value::Bool(false);
                report["capability_executability"] = crate::project_v2::v2_capability_report(
                    &bundle.manifest,
                    cfg!(feature = "plugin-wasmtime"),
                );
            }
            if let functone_plugin_host::ValidatedBundleVersioned::V3(bundle) = &bundle {
                report["verification_scope"] =
                    "manifest_module_and_bundle_data_hash_integrity".into();
                report["module_structure_validated"] = serde_json::Value::Bool(false);
                report["guest_dsp_executed"] = serde_json::Value::Bool(false);
                report["data_declarations"] = serde_json::to_value(&bundle.manifest.data_assets)
                    .map_err(|error| error.to_string())?;
                report["capability_executability"] = serde_json::json!({
                    "direct_host_api": cfg!(feature = "plugin-wasmtime"),
                    "project_v2_renderer": false,
                    "project_v3_renderer": cfg!(feature = "plugin-wasmtime"),
                    "standalone_test": false,
                    "reason": "Project v3 supports static data bindings; standalone test does not accept Project data bindings"
                });
            }
            println!("{}", report);
        } else if matches!(
            &bundle,
            functone_plugin_host::ValidatedBundleVersioned::V2(_)
                | functone_plugin_host::ValidatedBundleVersioned::V3(_)
        ) {
            println!(
                "Verified {} v{} (Manifest v{}, ABI v{}, {}, {})\nBundle manifest and file hashes are valid; no WASM structure or Guest DSP execution was performed.",
                id, version, manifest_version, abi_version, kind, module_sha256
            );
        } else {
            println!(
                "Verified {} v{} (Manifest v{}, ABI v{}, {}, {})",
                id, version, manifest_version, abi_version, kind, module_sha256
            );
        }
    } else if command == "info" {
        match &bundle {
            functone_plugin_host::ValidatedBundleVersioned::V1(bundle) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&plugin_info_json(
                            &bundle.manifest,
                            &bundle.module_sha256,
                            &bundle.manifest_sha256,
                            origin,
                            &path
                        ))
                        .map_err(|error| error.to_string())?
                    );
                } else {
                    println!(
                        "{} v{}\nManifest: v{}\nKind: {:?}\nABI: {}\nModule: {}\nSHA-256: {}\nManifest SHA-256: {}\nOrigin: {}\nPath: {}",
                        id,
                        version,
                        bundle.manifest.manifest_version,
                        bundle.manifest.kind,
                        bundle.manifest.abi_version,
                        bundle.manifest.module,
                        bundle.module_sha256,
                        bundle.manifest_sha256,
                        origin,
                        path.display()
                    );
                }
            }
            functone_plugin_host::ValidatedBundleVersioned::V2(bundle) => {
                let host = v2_host_executability(&bundle.manifest);
                let capabilities = crate::project_v2::v2_capability_report(
                    &bundle.manifest,
                    cfg!(feature = "plugin-wasmtime"),
                );
                if json {
                    let mut value = serde_json::to_value(&bundle.manifest)
                        .map_err(|error| error.to_string())?;
                    let object = value
                        .as_object_mut()
                        .ok_or("serialized Manifest v2 was not an object")?;
                    object.insert("module_sha256".into(), bundle.module_sha256.clone().into());
                    object.insert(
                        "manifest_sha256".into(),
                        bundle.manifest_sha256.clone().into(),
                    );
                    object.insert("origin".into(), origin.into());
                    object.insert("bundle_path".into(), path.display().to_string().into());
                    object.insert("host_executability".into(), host);
                    object.insert("capability_executability".into(), capabilities.clone());
                    object.insert(
                        "host_resource_limits".into(),
                        serde_json::json!({
                            "max_active_instrument_instances": functone_plugin_host::MAX_V2_ACTIVE_INSTRUMENTS,
                            "max_aggregate_guest_memory_bytes": functone_plugin_host::MAX_V2_AGGREGATE_MEMORY_BYTES,
                            "max_process_frames": functone_plugin_api::v2::MAX_FRAMES
                        }),
                    );
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?
                    );
                } else {
                    println!(
                        "{} v{}\nManifest: v{}\nKind: {:?}\nABI: {}\nModule: {}\nModule SHA-256: {}\nManifest SHA-256: {}\nPorts: {} input(s), {} output(s)\nDeclared Events: {}\nDeclared Queries: {}\nDeclared Stereo: {}\nCurrent Host supports declared execution contract: {}\nStandalone Instrument Test supported: {}\nProject v2 Renderer supported: {}\nWasmtime execution available in this build: {}\nOrigin: {}\nPath: {}",
                        id,
                        version,
                        bundle.manifest.manifest_version,
                        bundle.manifest.kind,
                        bundle.manifest.abi_version,
                        bundle.manifest.module,
                        bundle.module_sha256,
                        bundle.manifest_sha256,
                        bundle.manifest.audio.inputs.len(),
                        bundle.manifest.audio.outputs.len(),
                        bundle.manifest.events.join(", "),
                        bundle.manifest.queries.join(", "),
                        bundle
                            .manifest
                            .audio
                            .inputs
                            .iter()
                            .chain(&bundle.manifest.audio.outputs)
                            .any(|port| port.channel_count == 2),
                        host["supported_by_current_host"],
                        capabilities["standalone_test"]["supported"],
                        capabilities["project_v2_renderer"]["supported"],
                        host["runtime_enabled"],
                        origin,
                        path.display()
                    );
                }
            }
            functone_plugin_host::ValidatedBundleVersioned::V3(bundle) => {
                let direct_host_api = cfg!(feature = "plugin-wasmtime");
                if json {
                    let mut value = serde_json::to_value(&bundle.manifest)
                        .map_err(|error| error.to_string())?;
                    let object = value
                        .as_object_mut()
                        .ok_or("serialized Manifest v3 was not an object")?;
                    object.insert("module_sha256".into(), bundle.module_sha256.clone().into());
                    object.insert(
                        "manifest_sha256".into(),
                        bundle.manifest_sha256.clone().into(),
                    );
                    object.insert("origin".into(), origin.into());
                    object.insert("bundle_path".into(), path.display().to_string().into());
                    object.insert("guest_dsp_executed".into(), false.into());
                    object.insert(
                        "host_executability".into(),
                        serde_json::json!({
                            "direct_host_api": direct_host_api,
                            "project_v2_renderer": false,
                            "project_v3_renderer": direct_host_api,
                            "standalone_test": false,
                            "reason": "Project v3 supports static data bindings; standalone test does not accept Project data bindings"
                        }),
                    );
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?
                    );
                } else {
                    println!(
                        "{} v{}\nManifest: v3\nKind: {:?}\nABI: {}\nModule SHA-256: {}\nManifest SHA-256: {}\nStatic Data Declarations: {}\nDirect Host API: {}\nProject v3 static-data binding: available\nStandalone project-data binding: unsupported\nOrigin: {}\nPath: {}",
                        id,
                        version,
                        bundle.manifest.kind,
                        bundle.manifest.abi_version,
                        bundle.module_sha256,
                        bundle.manifest_sha256,
                        bundle.manifest.data_assets.len(),
                        direct_host_api,
                        origin,
                        path.display()
                    );
                }
            }
        }
    } else {
        return Err(format!("unknown installed Plugin command `{command}`"));
    }
    Ok(())
}

fn v2_host_executability(manifest: &functone_plugin_host::ManifestV2) -> serde_json::Value {
    let capabilities =
        crate::project_v2::v2_capability_report(manifest, cfg!(feature = "plugin-wasmtime"));
    serde_json::json!({
        "supported_by_current_host": capabilities["current_host"]["supported"],
        "runtime_enabled": capabilities["current_host"]["runtime_enabled"],
        "stereo_declared": capabilities["stereo_declared"],
        "stereo_executable": capabilities["stereo_executable"],
        "direct_production_host_api": capabilities["direct_production_host_api"].clone(),
        "reason": capabilities["current_host"]["reason"]
    })
}

fn plugin_info_json(
    manifest: &functone_plugin_host::ManifestV1,
    module_sha256: &str,
    manifest_sha256: &str,
    origin: &str,
    path: &Path,
) -> serde_json::Value {
    let mut value = serde_json::to_value(manifest).unwrap_or(serde_json::Value::Null);
    if let Some(object) = value.as_object_mut() {
        object.insert("module_sha256".into(), module_sha256.into());
        object.insert("manifest_sha256".into(), manifest_sha256.into());
        object.insert("origin".into(), origin.into());
        object.insert("bundle_path".into(), path.display().to_string().into());
    }
    value
}

fn parse_version_json(args: &[String]) -> Result<(Option<String>, bool), String> {
    let mut version = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--version" => {
                if version.is_some() {
                    return Err("--version was specified more than once".into());
                }
                version = Some(args.get(i + 1).ok_or("--version requires VERSION")?.clone());
                i += 2;
            }
            "--json" => {
                if json {
                    return Err("--json was specified more than once".into());
                }
                json = true;
                i += 1;
            }
            option => return Err(format!("unexpected plugin option `{option}`")),
        }
    }
    Ok((version, json))
}

fn remove(root: &Path, args: &[String]) -> Result<(), String> {
    let id = args
        .get(2)
        .ok_or("usage: functone plugin remove ID --version VERSION")?;
    let (version, json) = parse_version_json(&args[3..])?;
    if json {
        return Err("plugin remove does not support --json".into());
    }
    let version = version.ok_or("plugin remove requires --version VERSION")?;
    ensure_removable(id, &version, crate::plugin_registry::read()?.as_ref())?;
    ensure_real_directory(root, false)?;
    let path = installed_path(root, id, &version)?;
    ensure_real_directory(path.parent().ok_or("invalid installed Plugin path")?, false)?;
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| format!("Plugin {id} v{version} is not installed: {error}"))?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("refusing to remove a non-directory or symlink Plugin path".into());
    }
    fs::remove_dir_all(&path)
        .map_err(|error| format!("cannot remove Plugin {id} v{version}: {error}"))?;
    println!("Removed {id} v{version}");
    Ok(())
}

fn ensure_removable(
    id: &str,
    version: &str,
    registry: Option<&crate::plugin_registry::RegistryV1>,
) -> Result<(), String> {
    if registry.is_some_and(|registry| {
        registry
            .plugins
            .iter()
            .any(|entry| entry.id == id && entry.version == version)
    }) {
        return Err(format!(
            "Plugin {id} v{version} is present in the read-only declarative Registry; remove it from the Nix configuration instead"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_ID: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "functone-plugin-manager-{}-{}",
                std::process::id(),
                TEST_ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn ride_bundle() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ride-cymbal/bundle")
    }

    #[test]
    fn local_and_declarative_identity_requires_both_hashes_to_match() {
        let module = "a".repeat(64);
        let manifest = "b".repeat(64);
        assert!(
            compare_store_identity(
                "org.test.sine",
                "1.0.0",
                &module,
                &manifest,
                &module.to_ascii_uppercase(),
                &manifest.to_ascii_uppercase()
            )
            .is_ok()
        );
        assert!(
            compare_store_identity(
                "org.test.sine",
                "1.0.0",
                &module,
                &manifest,
                &"c".repeat(64),
                &manifest
            )
            .unwrap_err()
            .contains("Store conflict")
        );
        assert!(
            compare_store_identity(
                "org.test.sine",
                "1.0.0",
                &module,
                &manifest,
                &module,
                &"c".repeat(64)
            )
            .is_err()
        );
    }

    #[test]
    fn v2_discovery_requires_matching_local_and_declarative_hashes_and_version() {
        let module = "a".repeat(64);
        let manifest = "b".repeat(64);
        let declarative = crate::plugin_registry::CheckedEntry {
            bundle_path: PathBuf::from("/nix/store/test-bundle"),
            module_sha256: module.to_ascii_uppercase(),
            manifest_sha256: manifest.to_ascii_uppercase(),
            kind: "instrument",
            manifest_version: 2,
            abi_version: 2,
        };
        assert!(
            compare_discovery_identity(
                "org.test.instrument",
                "1.0.0",
                &module,
                &manifest,
                2,
                &declarative
            )
            .is_ok()
        );
        assert!(
            compare_discovery_identity(
                "org.test.instrument",
                "1.0.0",
                &module,
                &"c".repeat(64),
                2,
                &declarative
            )
            .unwrap_err()
            .contains("Store conflict")
        );
        assert!(
            compare_discovery_identity(
                "org.test.instrument",
                "1.0.0",
                &module,
                &manifest,
                1,
                &declarative
            )
            .unwrap_err()
            .contains("Manifest versions differ")
        );
    }

    #[test]
    fn registry_and_local_versions_share_ambiguity_rules() {
        let versions = ["1.0.0".to_owned(), "2.0.0".to_owned()]
            .into_iter()
            .collect();
        assert!(
            choose_from_versions("org.test.sine", versions)
                .unwrap_err()
                .contains("multiple available versions")
        );
    }

    #[test]
    fn remove_protects_declarative_identity_even_when_local_copy_exists() {
        let registry = crate::plugin_registry::RegistryV1 {
            registry_version: 1,
            plugins: vec![crate::plugin_registry::RegistryEntry {
                id: "org.test.sine".into(),
                version: "1.0.0".into(),
                bundle: "/nix/store/test-sine".into(),
                module_sha256: "a".repeat(64),
                manifest_sha256: "b".repeat(64),
            }],
        };
        assert!(
            ensure_removable("org.test.sine", "1.0.0", Some(&registry))
                .unwrap_err()
                .contains("read-only declarative Registry")
        );
        assert!(ensure_removable("org.test.sine", "2.0.0", Some(&registry)).is_ok());
    }

    #[test]
    fn installs_lists_verifies_paths_and_removes_versions() {
        let temp = TestDirectory::new();
        let root = temp.0.join("plugins");
        install_to(&ride_bundle(), &root).unwrap();
        let path = resolve(&root, "org.functone.ride-cymbal", "1.0.0").unwrap();
        assert!(path.join("plugin.json").is_file());
        assert!(path.join("ride-cymbal.wasm").is_file());
        assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
        assert!(
            install_to(&ride_bundle(), &root)
                .unwrap_err()
                .contains("refusing overwrite")
        );
        assert_eq!(
            fs::read_dir(root.join("org.functone.ride-cymbal"))
                .unwrap()
                .count(),
            1,
            "the failed duplicate install must remove its lock file"
        );
        let installed = functone_plugin_host::validate_bundle(path).unwrap();
        assert_eq!(installed.manifest.plugin_id, "org.functone.ride-cymbal");
        remove(
            &root,
            &[
                "plugin".into(),
                "remove".into(),
                "org.functone.ride-cymbal".into(),
                "--version".into(),
                "1.0.0".into(),
            ],
        )
        .unwrap();
        assert!(!root.join("org.functone.ride-cymbal/1.0.0").exists());
    }

    #[test]
    fn concurrent_install_has_one_winner_and_no_staging_leftovers() {
        let temp = TestDirectory::new();
        let root = temp.0.join("plugins");
        let source = ride_bundle();
        let mut workers = Vec::new();
        for _ in 0..2 {
            let source = source.clone();
            let root = root.clone();
            workers.push(std::thread::spawn(move || {
                install_to(&source, &root).is_ok()
            }));
        }
        let wins = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .filter(|won| *won)
            .count();
        assert_eq!(wins, 1);
        let id_dir = root.join("org.functone.ride-cymbal");
        assert_eq!(fs::read_dir(id_dir).unwrap().count(), 1);
    }

    #[test]
    fn rejects_symlinked_install_root_and_traversal_identity() {
        let temp = TestDirectory::new();
        let real = temp.0.join("real");
        fs::create_dir(&real).unwrap();
        #[cfg(unix)]
        {
            let link = temp.0.join("link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(install_to(&ride_bundle(), &link.join("plugins")).is_err());
        }
        assert!(installed_path(&real, "../escape", "1.0.0").is_err());
        assert!(installed_path(&real, "org.example.test", "../escape").is_err());
    }

    #[test]
    fn supports_multiple_versions_and_reports_ambiguity() {
        let temp = TestDirectory::new();
        let root = temp.0.join("plugins");
        let source = ride_bundle();
        install_to(&source, &root).unwrap();
        let second = temp.0.join("ride-v2");
        fs::create_dir(&second).unwrap();
        let original_manifest = fs::read(source.join("plugin.json")).unwrap();
        let manifest = String::from_utf8(original_manifest).unwrap().replace(
            "\"plugin_version\": \"1.0.0\"",
            "\"plugin_version\": \"1.1.0\"",
        );
        fs::write(second.join("plugin.json"), manifest).unwrap();
        fs::copy(
            source.join("ride-cymbal.wasm"),
            second.join("ride-cymbal.wasm"),
        )
        .unwrap();
        install_to(&second, &root).unwrap();
        assert!(
            choose_version(&root, "org.functone.ride-cymbal", None)
                .unwrap_err()
                .contains("multiple available versions")
        );
        assert!(resolve(&root, "org.functone.ride-cymbal", "1.1.0").is_ok());
    }

    #[test]
    fn installed_bundle_verification_detects_module_and_manifest_tampering() {
        let temp = TestDirectory::new();
        let root = temp.0.join("plugins");
        install_to(&ride_bundle(), &root).unwrap();
        let path = resolve(&root, "org.functone.ride-cymbal", "1.0.0").unwrap();
        fs::write(path.join("ride-cymbal.wasm"), b"changed").unwrap();
        assert!(resolve(&root, "org.functone.ride-cymbal", "1.0.0").is_err());
        fs::copy(
            ride_bundle().join("ride-cymbal.wasm"),
            path.join("ride-cymbal.wasm"),
        )
        .unwrap();
        let manifest = fs::read_to_string(path.join("plugin.json")).unwrap();
        fs::write(path.join("plugin.json"), manifest.replace("1.0.0", "2.0.0")).unwrap();
        assert!(resolve(&root, "org.functone.ride-cymbal", "1.0.0").is_err());
    }

    #[test]
    fn install_rejects_incomplete_and_traversing_bundles_without_publishing() {
        let temp = TestDirectory::new();
        let root = temp.0.join("plugins");
        let incomplete = temp.0.join("incomplete");
        fs::create_dir(&incomplete).unwrap();
        fs::write(incomplete.join("plugin.json"), "{}").unwrap();
        assert!(install_to(&incomplete, &root).is_err());
        assert!(!root.exists());

        let traversal = temp.0.join("traversal");
        fs::create_dir(&traversal).unwrap();
        let manifest = fs::read_to_string(ride_bundle().join("plugin.json")).unwrap();
        fs::write(
            traversal.join("plugin.json"),
            manifest.replace("ride-cymbal.wasm", "../ride-cymbal.wasm"),
        )
        .unwrap();
        assert!(install_to(&traversal, &root).is_err());
        assert!(!root.exists());
    }

    #[test]
    fn failed_install_staging_guard_removes_partial_files() {
        let temp = TestDirectory::new();
        let stage = stage_directory(&temp.0).unwrap();
        let guard = StagingDirectory {
            path: stage.clone(),
            published: false,
        };
        fs::write(stage.join("partial"), b"partial copy").unwrap();
        drop(guard);
        assert!(!stage.exists());
    }
}
