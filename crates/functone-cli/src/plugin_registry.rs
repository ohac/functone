//! Read-only, explicitly configured declarative Plugin Bundle registry.

use serde::Deserialize;
#[cfg(target_os = "linux")]
use std::path::Component;
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_REGISTRY_BYTES: u64 = 1024 * 1024;
const MAX_ENTRIES: usize = 256;
const MAX_PATH_BYTES: usize = 4096;
#[cfg(target_os = "linux")]
const STORE_ROOT: &str = "/nix/store";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistryV1 {
    pub registry_version: u32,
    pub plugins: Vec<RegistryEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistryEntry {
    pub id: String,
    pub version: String,
    pub bundle: String,
    pub module_sha256: String,
    pub manifest_sha256: String,
}

#[derive(Clone, Debug)]
pub(crate) struct CheckedEntry {
    pub bundle_path: PathBuf,
    pub manifest_sha256: String,
    pub module_sha256: String,
    pub kind: &'static str,
    pub manifest_version: u32,
    pub abi_version: u32,
}

pub(crate) fn configured_path() -> Result<Option<PathBuf>, String> {
    configured_path_from(std::env::var_os("FUNCTONE_PLUGIN_REGISTRY"))
}

fn configured_path_from(value: Option<std::ffi::OsString>) -> Result<Option<PathBuf>, String> {
    match value {
        None => Ok(None),
        Some(value) if value.is_empty() => {
            Err("FUNCTONE_PLUGIN_REGISTRY is explicitly set but empty".into())
        }
        Some(value) => {
            let value = value.into_string().map_err(|_| {
                "FUNCTONE_PLUGIN_REGISTRY must be valid UTF-8 and name one Registry JSON file"
                    .to_owned()
            })?;
            if value.len() > MAX_PATH_BYTES {
                return Err("FUNCTONE_PLUGIN_REGISTRY path exceeds 4096 bytes".into());
            }
            Ok(Some(PathBuf::from(value)))
        }
    }
}

pub(crate) fn read() -> Result<Option<RegistryV1>, String> {
    let Some(path) = configured_path()? else {
        return Ok(None);
    };
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot access Plugin Registry {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "Plugin Registry must resolve to a regular file: {}",
            path.display()
        ));
    }
    if metadata.len() > MAX_REGISTRY_BYTES {
        return Err(format!(
            "Plugin Registry exceeds the {} byte limit",
            MAX_REGISTRY_BYTES
        ));
    }
    let mut file = fs::File::open(&path)
        .map_err(|error| format!("cannot read Plugin Registry {}: {error}", path.display()))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    use std::io::Read;
    file.by_ref()
        .take(MAX_REGISTRY_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read Plugin Registry {}: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_REGISTRY_BYTES {
        return Err("Plugin Registry grew beyond the 1 MiB limit while being read".into());
    }
    let registry: RegistryV1 = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid Plugin Registry JSON: {error}"))?;
    validate_shape(&registry)?;
    Ok(Some(registry))
}

fn validate_shape(registry: &RegistryV1) -> Result<(), String> {
    if registry.registry_version != 1 {
        return Err(format!(
            "unsupported Plugin Registry version {}; expected 1",
            registry.registry_version
        ));
    }
    if registry.plugins.len() > MAX_ENTRIES {
        return Err(format!("Plugin Registry exceeds {MAX_ENTRIES} entries"));
    }
    let mut identities = std::collections::BTreeSet::new();
    for entry in &registry.plugins {
        super::plugin_manager::validate_id_version(&entry.id, &entry.version)?;
        if !identities.insert((&entry.id, &entry.version)) {
            return Err(format!(
                "Plugin Registry contains duplicate identity {} v{}",
                entry.id, entry.version
            ));
        }
        for (field, hash) in [
            ("module_sha256", &entry.module_sha256),
            ("manifest_sha256", &entry.manifest_sha256),
        ] {
            if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(format!(
                    "Registry {} v{} has invalid {field}; expected 64 hexadecimal digits",
                    entry.id, entry.version
                ));
            }
        }
    }
    for entry in &registry.plugins {
        if entry.bundle.len() > MAX_PATH_BYTES {
            return Err(format!(
                "Registry Bundle path for {} v{} exceeds {MAX_PATH_BYTES} bytes",
                entry.id, entry.version
            ));
        }
        validate_store_path_lexical(Path::new(&entry.bundle))?;
    }
    Ok(())
}

fn validate_store_path(path: &Path) -> Result<(), String> {
    validate_store_path_lexical(path)?;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        return Err(
            "Nix Store Plugin Registry entries are currently supported only on Linux".into(),
        );
    }
    #[cfg(target_os = "linux")]
    {
        let mut current = PathBuf::from("/");
        for component in path.components() {
            match component {
                Component::RootDir => continue,
                Component::Normal(name) => current.push(name),
                _ => return Err(format!("invalid Registry Bundle path: {}", path.display())),
            }
            let metadata = fs::symlink_metadata(&current).map_err(|error| {
                format!(
                    "cannot inspect Registry Bundle path {}: {error}",
                    current.display()
                )
            })?;
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "Registry Bundle path contains a symlink: {}",
                    current.display()
                ));
            }
            if current == path && !metadata.is_dir() {
                return Err(format!(
                    "Registry Bundle path must be a real directory: {}",
                    path.display()
                ));
            }
        }
        Ok(())
    }
}

fn validate_store_path_lexical(path: &Path) -> Result<(), String> {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        return Err(
            "Nix Store Plugin Registry entries are currently supported only on Linux".into(),
        );
    }
    #[cfg(target_os = "linux")]
    {
        if !path.is_absolute() {
            return Err(format!(
                "Registry Bundle path must be absolute: {}",
                path.display()
            ));
        }
        if path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        {
            return Err(format!(
                "Registry Bundle path contains `..`: {}",
                path.display()
            ));
        }
        if !path.starts_with(STORE_ROOT) || path == Path::new(STORE_ROOT) {
            return Err(format!(
                "Registry Bundle must be below the Nix Store root {STORE_ROOT}: {}",
                path.display()
            ));
        }
        Ok(())
    }
}

pub(crate) fn checked(entry: &RegistryEntry) -> Result<CheckedEntry, String> {
    let path = PathBuf::from(&entry.bundle);
    validate_store_path(&path)?;
    match functone_plugin_host::validate_bundle_versioned(&path).map_err(|error| {
        format!(
            "declarative Plugin {} v{} is invalid: {error}",
            entry.id, entry.version
        )
    })? {
        functone_plugin_host::ValidatedBundleVersioned::V1(bundle) => checked_hashes(
            entry,
            &bundle.manifest.plugin_id,
            &bundle.manifest.plugin_version,
            &bundle.module_sha256,
            &bundle.manifest_sha256,
            if bundle.manifest.kind == functone_plugin_host::PluginKind::Source {
                "source"
            } else {
                "effect"
            },
            (1, bundle.manifest.abi_version),
        ),
        functone_plugin_host::ValidatedBundleVersioned::V2(bundle) => checked_hashes(
            entry,
            &bundle.manifest.plugin_id,
            &bundle.manifest.plugin_version,
            &bundle.module_sha256,
            &bundle.manifest_sha256,
            match bundle.manifest.kind {
                functone_plugin_host::PluginKindV2::Instrument => "instrument",
                functone_plugin_host::PluginKindV2::Effect => "effect",
                functone_plugin_host::PluginKindV2::Resonator => "resonator",
            },
            (2, bundle.manifest.abi_version),
        ),
        functone_plugin_host::ValidatedBundleVersioned::V3(bundle) => {
            crate::plugin_manager::read_v3_bundle_data_files(&bundle)?;
            checked_hashes(
                entry,
                &bundle.manifest.plugin_id,
                &bundle.manifest.plugin_version,
                &bundle.module_sha256,
                &bundle.manifest_sha256,
                match bundle.manifest.kind {
                    functone_plugin_host::PluginKindV2::Instrument => "instrument",
                    functone_plugin_host::PluginKindV2::Effect => "effect",
                    functone_plugin_host::PluginKindV2::Resonator => "resonator",
                },
                (3, bundle.manifest.abi_version),
            )
        }
    }
}

fn checked_hashes(
    entry: &RegistryEntry,
    id: &str,
    version: &str,
    module_sha256: &str,
    manifest_sha256: &str,
    kind: &'static str,
    (manifest_version, abi_version): (u32, u32),
) -> Result<CheckedEntry, String> {
    if id != entry.id || version != entry.version {
        return Err(format!(
            "Registry identity mismatch for {} v{}: Bundle Manifest is {} v{}",
            entry.id, entry.version, id, version
        ));
    }
    if !module_sha256.eq_ignore_ascii_case(&entry.module_sha256) {
        return Err(format!(
            "Registry module SHA-256 mismatch for {} v{}",
            entry.id, entry.version
        ));
    }
    if !manifest_sha256.eq_ignore_ascii_case(&entry.manifest_sha256) {
        return Err(format!(
            "Registry Manifest SHA-256 mismatch for {} v{}",
            entry.id, entry.version
        ));
    }
    Ok(CheckedEntry {
        bundle_path: PathBuf::from(&entry.bundle),
        manifest_sha256: manifest_sha256.to_owned(),
        module_sha256: module_sha256.to_owned(),
        kind,
        manifest_version,
        abi_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_registry_rejects_duplicate_keys_and_unknown_fields() {
        let duplicate = br#"{"registry_version":1,"registry_version":1,"plugins":[]}"#;
        assert!(serde_json::from_slice::<RegistryV1>(duplicate).is_err());
        let unknown = br#"{"registry_version":1,"plugins":[],"extra":true}"#;
        assert!(serde_json::from_slice::<RegistryV1>(unknown).is_err());
        let duplicate_entry = br#"{"registry_version":1,"plugins":[{"id":"org.test.a","id":"org.test.a","version":"1.0.0","bundle":"/nix/store/abc-bundle","module_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","manifest_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}]}"#;
        assert!(serde_json::from_slice::<RegistryV1>(duplicate_entry).is_err());
    }

    #[test]
    fn registry_shape_rejects_duplicate_identity_without_touching_bundle_paths() {
        let entry = RegistryEntry {
            id: "org.test.sine".into(),
            version: "1.0.0".into(),
            bundle: "/nix/store/not-present".into(),
            module_sha256: "a".repeat(64),
            manifest_sha256: "b".repeat(64),
        };
        let duplicate = RegistryV1 {
            registry_version: 1,
            plugins: vec![entry.clone(), entry],
        };
        assert!(
            validate_shape(&duplicate)
                .unwrap_err()
                .contains("duplicate identity")
        );
    }

    #[test]
    fn registry_shape_rejects_traversal_and_bad_hashes_before_store_access() {
        let invalid_path = RegistryV1 {
            registry_version: 1,
            plugins: vec![RegistryEntry {
                id: "org.test.sine".into(),
                version: "1.0.0".into(),
                bundle: "/nix/store/../outside".into(),
                module_sha256: "a".repeat(64),
                manifest_sha256: "b".repeat(64),
            }],
        };
        assert!(
            validate_shape(&invalid_path)
                .unwrap_err()
                .contains("contains `..`")
        );
        let invalid_hash = RegistryV1 {
            registry_version: 1,
            plugins: vec![RegistryEntry {
                id: "org.test.sine".into(),
                version: "1.0.0".into(),
                bundle: "/nix/store/test-bundle".into(),
                module_sha256: "bad".into(),
                manifest_sha256: "b".repeat(64),
            }],
        };
        assert!(
            validate_shape(&invalid_hash)
                .unwrap_err()
                .contains("invalid module_sha256")
        );
    }

    #[test]
    fn explicitly_empty_registry_setting_is_an_error() {
        assert!(configured_path_from(Some(std::ffi::OsString::new())).is_err());
        assert_eq!(
            configured_path_from(Some("/tmp/registry.json".into())).unwrap(),
            Some(PathBuf::from("/tmp/registry.json"))
        );
    }
}
