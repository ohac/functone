//! Project-owned declarations for external Assets.
//!
//! An [`AssetDefinition`] stores metadata and logical references. It does not
//! contain loaded audio, inspect a file, resolve an Asset ID, or calculate or
//! verify a [`FileHash`].
//!
//! ```
//! use functone_project::model::{
//!     AssetDefinition, AssetId, AssetPath, AudioAssetFormat,
//! };
//! use std::collections::BTreeMap;
//!
//! let id: AssetId = "guitar".parse().unwrap();
//! let asset = AssetDefinition::audio(
//!     AssetPath::new("assets/guitar.wav").unwrap(),
//!     AudioAssetFormat::Wav,
//! );
//! assert_eq!(asset.kind_name(), "audio");
//!
//! let mut assets = BTreeMap::new();
//! assets.insert(id, asset);
//! assert!(assets.contains_key("guitar"));
//! ```
//!
//! Asset Definitions have no implicit default value:
//!
//! ```compile_fail
//! use functone_project::model::AssetDefinition;
//! let _ = AssetDefinition::default();
//! ```
//!
//! Audio formats also have no implicit default:
//!
//! ```compile_fail
//! use functone_project::model::AudioAssetFormat;
//! let _ = AudioAssetFormat::default();
//! ```
//!
//! A raw String is not accepted where a validated [`AssetPath`] is required:
//!
//! ```compile_fail
//! use functone_project::model::{AssetDefinition, AudioAssetFormat};
//! let _ = AssetDefinition::audio("assets/guitar.wav".to_owned(), AudioAssetFormat::Wav);
//! ```

use super::{AssetPath, FileHash};

/// A declared external Project input.
///
/// The Asset ID belongs to an enclosing Asset map key, not this value. The
/// definition retains metadata, a checked logical path, a declared format,
/// and an optional expected raw-file digest. It performs no file access,
/// reference resolution, semantic validation, or Runtime conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetDefinition {
    /// An external audio file declaration.
    Audio {
        /// Optional authored display name, retained without normalization.
        name: Option<String>,
        /// Optional authored description, retained without normalization.
        description: Option<String>,
        /// Checked platform-independent Project-relative logical path.
        path: AssetPath,
        /// Declared decoding format. The file's actual content is checked later.
        format: AudioAssetFormat,
        /// Optional expected SHA-256 digest of the complete raw file bytes.
        file_hash: Option<FileHash>,
    },
}

impl AssetDefinition {
    /// Constructs an audio Asset with optional metadata and File Hash unset.
    ///
    /// This stores the supplied path and format without checking the
    /// filesystem, extension, file contents, or references.
    pub fn audio(path: AssetPath, format: AudioAssetFormat) -> Self {
        Self::Audio {
            name: None,
            description: None,
            path,
            format,
            file_hash: None,
        }
    }

    /// Returns the fixed Project Format kind tag for this definition.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Audio { .. } => "audio",
        }
    }
}

/// A supported declared audio Asset format.
///
/// This tag identifies the declared format; it does not inspect or decode a
/// file. The current Project Format supports only WAV.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioAssetFormat {
    /// RIFF/WAVE audio (`"wav"` Project Format tag).
    Wav,
}

impl AudioAssetFormat {
    /// Returns the fixed Project Format tag for this audio format.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wav => "wav",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AssetId, ParameterType, TypedLiteral};
    use core::hash::{Hash, Hasher};
    use std::collections::{BTreeMap, hash_map::DefaultHasher};

    fn make_path(value: &str) -> AssetPath {
        AssetPath::new(value).unwrap()
    }

    fn file_hash(value: &str) -> FileHash {
        value.parse().unwrap()
    }

    fn base() -> AssetDefinition {
        AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/guitar.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: None,
        }
    }

    fn hash_format(value: AudioAssetFormat) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn direct_construction_constructor_defaults_and_fixed_tags() {
        let direct = AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/guitar.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: None,
        };
        let constructed =
            AssetDefinition::audio(make_path("assets/guitar.wav"), AudioAssetFormat::Wav);
        assert_eq!(constructed, direct);
        assert_eq!(constructed.kind_name(), "audio");
        assert_eq!(AudioAssetFormat::Wav.as_str(), "wav");
        assert_eq!(FORMAT_TAG, "wav");
        match constructed {
            AssetDefinition::Audio {
                name,
                description,
                file_hash,
                ..
            } => {
                assert_eq!(name, None);
                assert_eq!(description, None);
                assert_eq!(file_hash, None);
            }
        }
    }

    const FORMAT_TAG: &str = AudioAssetFormat::Wav.as_str();

    #[test]
    fn metadata_is_retained_exactly_including_empty_unicode_controls_and_nul() {
        let absent_name = base();
        let empty_name = AssetDefinition::Audio {
            name: Some(String::new()),
            description: None,
            path: make_path("assets/guitar.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: None,
        };
        assert_ne!(absent_name, empty_name);

        let absent_description = base();
        let empty_description = AssetDefinition::Audio {
            name: None,
            description: Some(String::new()),
            path: make_path("assets/guitar.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: None,
        };
        assert_ne!(absent_description, empty_description);

        let mut asset = base();
        let (name, description) = match &mut asset {
            AssetDefinition::Audio {
                name, description, ..
            } => (name, description),
        };
        *name = Some(String::new());
        *description = Some("  ギター\n\0take 3  ".to_owned());

        assert_ne!(base(), asset);
        match &asset {
            AssetDefinition::Audio {
                name, description, ..
            } => {
                assert_eq!(name.as_deref(), Some(""));
                assert_eq!(description.as_deref(), Some("  ギター\n\0take 3  "));
            }
        }
    }

    #[test]
    fn path_values_keep_case_unicode_whitespace_and_normalization_form() {
        let composed = "assets/é.wav";
        let decomposed = "assets/e\u{301}.wav";
        let paths = [
            "assets/Guitar.wav",
            "assets/guitar.wav",
            " assets/ギター.wav ",
            composed,
            decomposed,
        ];

        for value in paths {
            let expected = AssetPath::new(value).unwrap();
            let asset = AssetDefinition::audio(expected.clone(), AudioAssetFormat::Wav);
            match asset {
                AssetDefinition::Audio { path, .. } => assert_eq!(path, expected),
            }
        }
        assert_ne!(make_path(composed), make_path(decomposed));
        assert_ne!(
            make_path("assets/Guitar.wav"),
            make_path("assets/guitar.wav")
        );
    }

    #[test]
    fn optional_and_zero_file_hashes_are_distinct_and_hex_case_is_not_model_state() {
        let zero = FileHash::from_bytes([0; 32]);
        let absent = base();
        let explicit_zero = AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/guitar.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: Some(zero),
        };
        assert_ne!(absent, explicit_zero);
        assert_eq!(zero.as_bytes(), &[0; 32]);

        let lower = file_hash(&format!("sha256:{}", "ab".repeat(32)));
        let upper = file_hash(&format!("sha256:{}", "AB".repeat(32)));
        let mut lower_asset = base();
        let mut upper_asset = base();
        let AssetDefinition::Audio { file_hash, .. } = &mut lower_asset;
        *file_hash = Some(lower);
        let AssetDefinition::Audio { file_hash, .. } = &mut upper_asset;
        *file_hash = Some(upper);
        assert_eq!(lower_asset, upper_asset);
    }

    #[test]
    fn each_stored_field_participates_in_model_equality() {
        let original = base();

        // `kind` and `format` each have one current value, so a differing-tag
        // equality case would require adding a prohibited future variant.

        let mut changed_name = original.clone();
        let AssetDefinition::Audio { name, .. } = &mut changed_name;
        *name = Some("Guitar".to_owned());
        assert_ne!(original, changed_name);

        let mut changed_description = original.clone();
        let AssetDefinition::Audio { description, .. } = &mut changed_description;
        *description = Some("Take 3".to_owned());
        assert_ne!(original, changed_description);

        let mut changed_path = original.clone();
        let AssetDefinition::Audio { path, .. } = &mut changed_path;
        *path = make_path("assets/other.wav");
        assert_ne!(original, changed_path);

        let mut changed_hash = original.clone();
        let AssetDefinition::Audio { file_hash, .. } = &mut changed_hash;
        *file_hash = Some(FileHash::from_bytes([1; 32]));
        assert_ne!(original, changed_hash);
        assert_eq!(original, base());
    }

    #[test]
    fn cloning_owns_independent_metadata_path_and_hash_state() {
        let original_hash = FileHash::from_bytes([1; 32]);
        let mut original = AssetDefinition::Audio {
            name: Some("Guitar".to_owned()),
            description: Some("Take 1".to_owned()),
            path: make_path("assets/guitar.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: Some(original_hash),
        };
        let mut cloned = original.clone();
        assert_eq!(original, cloned);

        let AssetDefinition::Audio {
            name,
            description,
            path,
            file_hash,
            ..
        } = &mut cloned;
        *name = Some("Edited Guitar".to_owned());
        *description = Some("Edited".to_owned());
        *path = make_path("assets/edited.wav");
        *file_hash = Some(FileHash::from_bytes([2; 32]));

        assert_ne!(original, cloned);
        match &original {
            AssetDefinition::Audio {
                name,
                description,
                path,
                file_hash,
                ..
            } => {
                assert_eq!(name.as_deref(), Some("Guitar"));
                assert_eq!(description.as_deref(), Some("Take 1"));
                assert_eq!(path.as_str(), "assets/guitar.wav");
                assert_eq!(*file_hash, Some(original_hash));
            }
        }

        let AssetDefinition::Audio { path, .. } = &mut original;
        *path = make_path("assets/renamed.wav");
        match cloned {
            AssetDefinition::Audio { path, .. } => assert_eq!(path.as_str(), "assets/edited.wav"),
        }
    }

    #[test]
    fn path_replacement_does_not_clear_hash_or_check_format_extension() {
        let expected = FileHash::from_bytes([0x5a; 32]);
        let mut asset = AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/source.wav"),
            format: AudioAssetFormat::Wav,
            file_hash: Some(expected),
        };

        let AssetDefinition::Audio {
            path, file_hash, ..
        } = &mut asset;
        *path = make_path("assets/renamed.dat");
        assert_eq!(*file_hash, Some(expected));
        assert!(matches!(
            asset,
            AssetDefinition::Audio {
                format: AudioAssetFormat::Wav,
                ..
            }
        ));
    }

    #[test]
    fn asset_ids_and_asset_ref_literals_remain_independent_of_definition_values() {
        let id_one: AssetId = "guitar_one".parse().unwrap();
        let id_two: AssetId = "guitar_two".parse().unwrap();
        let shared_hash = FileHash::from_bytes([0x37; 32]);
        let same_definition = AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/shared.dat"),
            format: AudioAssetFormat::Wav,
            file_hash: Some(shared_hash),
        };
        let mut assets = BTreeMap::new();
        assets.insert(id_one.clone(), same_definition.clone());
        assets.insert(id_two.clone(), same_definition.clone());
        assert_eq!(assets.len(), 2);
        assert_eq!(assets.get("guitar_one"), assets.get("guitar_two"));

        let id_three: AssetId = "guitar_three".parse().unwrap();
        assets.insert(
            id_three.clone(),
            AssetDefinition::Audio {
                name: None,
                description: None,
                path: make_path("assets/renamed.dat"),
                format: AudioAssetFormat::Wav,
                file_hash: Some(shared_hash),
            },
        );
        assert_eq!(
            match assets.get(&id_three).unwrap() {
                AssetDefinition::Audio { file_hash, .. } => *file_hash,
            },
            Some(shared_hash)
        );

        let id_four: AssetId = "guitar_four".parse().unwrap();
        assets.insert(
            id_four.clone(),
            AssetDefinition::Audio {
                name: None,
                description: None,
                path: make_path("assets/shared.dat"),
                format: AudioAssetFormat::Wav,
                file_hash: Some(FileHash::from_bytes([0x38; 32])),
            },
        );
        assert!(matches!(
            assets.get(&id_four),
            Some(AssetDefinition::Audio { path, .. }) if path.as_str() == "assets/shared.dat"
        ));

        let retained_key = id_one.clone();
        if let Some(AssetDefinition::Audio { path, .. }) = assets.get_mut(&retained_key) {
            *path = make_path("assets/moved.dat");
        }
        assert!(assets.contains_key(&retained_key));
        assert!(matches!(
            assets.get(&retained_key),
            Some(AssetDefinition::Audio { path, .. }) if path.as_str() == "assets/moved.dat"
        ));

        let hash_a = FileHash::from_bytes([1; 32]);
        let hash_b = FileHash::from_bytes([2; 32]);
        let same_path_a = AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/shared.dat"),
            format: AudioAssetFormat::Wav,
            file_hash: Some(hash_a),
        };
        let same_path_b = AssetDefinition::Audio {
            name: None,
            description: None,
            path: make_path("assets/shared.dat"),
            format: AudioAssetFormat::Wav,
            file_hash: Some(hash_b),
        };
        assert_ne!(same_path_a, same_path_b);

        let literal = TypedLiteral::AssetRef(id_one.clone());
        assert!(literal.matches_type(&ParameterType::AssetRef));

        let unresolved: AssetId = "missing_asset".parse().unwrap();
        let unresolved_literal = TypedLiteral::AssetRef(unresolved.clone());
        assert!(unresolved_literal.matches_type(&ParameterType::AssetRef));
        assert_eq!(unresolved_literal, TypedLiteral::AssetRef(unresolved));
        assert!(!assets.contains_key("missing_asset"));
    }

    #[test]
    fn audio_format_is_copyable_hashable_and_equal() {
        let value = AudioAssetFormat::Wav;
        let copied = value;
        assert_eq!(value, copied);
        assert_eq!(hash_format(value), hash_format(copied));
        assert_eq!(AudioAssetFormat::Wav.as_str(), "wav");
    }
}
