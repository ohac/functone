//! Validated, platform-independent logical paths for Project Assets.
//!
//! `AssetPath` checks only the portable Project Format grammar. It does not
//! normalize the string, access the filesystem, resolve a Project root, or
//! prove that a future host-side access is contained or safe.
//!
//! ```
//! use functone_project::model::AssetPath;
//! use std::collections::BTreeMap;
//! use std::str::FromStr;
//!
//! let path = AssetPath::from_str("assets/drums/kick.wav").unwrap();
//! assert_eq!(path.as_str(), "assets/drums/kick.wav");
//! assert_eq!(path.components().collect::<Vec<_>>(), ["assets", "drums", "kick.wav"]);
//! let mut assets = BTreeMap::new();
//! assets.insert(path, 42);
//! assert_eq!(assets.get("assets/drums/kick.wav"), Some(&42));
//! ```
//!
//! Construction cannot bypass validation through the private tuple field:
//!
//! ```compile_fail
//! use functone_project::model::AssetPath;
//! let _ = AssetPath("../outside.wav".to_owned());
//! ```
//!
//! The retained text cannot be mutated outside the checked constructor:
//!
//! ```compile_fail
//! use functone_project::model::AssetPath;
//! let mut path = AssetPath::new("assets/kick.wav").unwrap();
//! path.0.push_str("/../outside.wav");
//! ```
//!
//! There is no unchecked empty/default path:
//!
//! ```compile_fail
//! use functone_project::model::AssetPath;
//! let _ = AssetPath::default();
//! ```

use core::borrow::Borrow;
use core::fmt;
use core::str::FromStr;

/// A Project-relative, platform-independent logical Asset path.
///
/// The value is retained exactly as supplied after structural validation.
/// `/` is its only separator. OS-specific portability and safe resolution are
/// separate host responsibilities; successful construction is not an access
/// control check.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetPath(String);

impl AssetPath {
    /// Validates and stores a Project-relative logical path.
    pub fn new(value: impl Into<String>) -> Result<Self, AssetPathError> {
        Self::try_from(value.into())
    }

    /// Returns the exact validated path text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the owned path text.
    pub fn into_string(self) -> String {
        self.0
    }

    /// Iterates over slash-separated components without allocating.
    pub fn components(&self) -> impl Iterator<Item = &str> + '_ {
        self.0.split('/')
    }
}

impl TryFrom<String> for AssetPath {
    type Error = AssetPathError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        validate_asset_path(&value)?;
        Ok(Self(value))
    }
}

impl TryFrom<&str> for AssetPath {
    type Error = AssetPathError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        validate_asset_path(value)?;
        Ok(Self(value.to_owned()))
    }
}

impl FromStr for AssetPath {
    type Err = AssetPathError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_from(value)
    }
}

impl AsRef<str> for AssetPath {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for AssetPath {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for AssetPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A structural error in a Project Asset path.
///
/// The variants are ordered by the validator's documented fail-fast
/// precedence. Component indices are zero-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetPathError {
    /// The input contains no path text.
    EmptyPath,
    /// The input contains NUL (U+0000).
    Nul,
    /// The input contains an ASCII backslash.
    Backslash,
    /// The path begins with an ASCII slash.
    AbsolutePath,
    /// The path begins with a drive prefix such as `C:`.
    DrivePrefix,
    /// The path begins with a URI scheme such as `file:`.
    UrlScheme,
    /// The path begins with an ASCII tilde.
    HomeExpansion,
    /// A slash-separated component is empty, `.` or `..`.
    InvalidComponent {
        /// The component error category.
        kind: InvalidAssetPathComponent,
        /// Zero-based index of the offending slash-separated component.
        index: usize,
    },
    /// The path contains a recognized environment-variable expansion form.
    EnvironmentExpansion,
}

impl fmt::Display for AssetPathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("Asset path cannot be empty"),
            Self::Nul => f.write_str("Asset path cannot contain NUL"),
            Self::Backslash => f.write_str("Asset path must use '/' separators"),
            Self::AbsolutePath => f.write_str("Asset path must be relative"),
            Self::DrivePrefix => f.write_str("Asset path cannot begin with a drive prefix"),
            Self::UrlScheme => f.write_str("Asset path cannot begin with a URL scheme"),
            Self::HomeExpansion => f.write_str("Asset path cannot begin with '~'"),
            Self::EnvironmentExpansion => {
                f.write_str("Asset path cannot contain an environment expansion")
            }
            Self::InvalidComponent { kind, index } => {
                write!(f, "invalid Asset path component at index {index}: {kind}")
            }
        }
    }
}

impl std::error::Error for AssetPathError {}

/// The structural reason a slash-separated Asset path component is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidAssetPathComponent {
    /// A slash has no non-empty component on one side.
    Empty,
    /// The component is exactly `.`.
    Dot,
    /// The component is exactly `..`.
    Parent,
}

impl fmt::Display for InvalidAssetPathComponent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "empty component",
            Self::Dot => "dot component",
            Self::Parent => "parent component",
        })
    }
}

fn validate_asset_path(value: &str) -> Result<(), AssetPathError> {
    let bytes = value.as_bytes();

    if bytes.is_empty() {
        return Err(AssetPathError::EmptyPath);
    }
    if bytes.contains(&0) {
        return Err(AssetPathError::Nul);
    }
    if bytes.contains(&b'\\') {
        return Err(AssetPathError::Backslash);
    }
    if bytes[0] == b'/' {
        return Err(AssetPathError::AbsolutePath);
    }
    if has_drive_prefix(bytes) {
        return Err(AssetPathError::DrivePrefix);
    }
    if has_url_scheme(bytes) {
        return Err(AssetPathError::UrlScheme);
    }
    if bytes[0] == b'~' {
        return Err(AssetPathError::HomeExpansion);
    }

    for (index, component) in value.split('/').enumerate() {
        let kind = match component {
            "" => Some(InvalidAssetPathComponent::Empty),
            "." => Some(InvalidAssetPathComponent::Dot),
            ".." => Some(InvalidAssetPathComponent::Parent),
            _ => None,
        };
        if let Some(kind) = kind {
            return Err(AssetPathError::InvalidComponent { kind, index });
        }
    }

    if contains_environment_expansion(bytes) {
        return Err(AssetPathError::EnvironmentExpansion);
    }

    Ok(())
}

fn has_drive_prefix(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn has_url_scheme(bytes: &[u8]) -> bool {
    if !bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return false;
    }

    for byte in &bytes[1..] {
        if *byte == b':' {
            return true;
        }
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-')) {
            return false;
        }
    }
    false
}

fn contains_environment_expansion(bytes: &[u8]) -> bool {
    let mut index = 0;
    while index < bytes.len() {
        let matched_end = match bytes[index] {
            b'$' => dollar_expansion_end(bytes, index),
            b'%' => percent_expansion_end(bytes, index),
            _ => None,
        };

        if matched_end.is_some() {
            return true;
        }
        // Advance one byte after a non-match so malformed or overlapping
        // candidates cannot hide a later valid marker. Candidate scans are
        // linear overall: identifier bytes contain neither marker byte.
        index += 1;
    }
    false
}

fn dollar_expansion_end(bytes: &[u8], start: usize) -> Option<usize> {
    let next = *bytes.get(start + 1)?;
    if next == b'{' {
        let name_start = start + 2;
        let first = *bytes.get(name_start)?;
        if !is_name_start(first) {
            return None;
        }
        let mut end = name_start + 1;
        while bytes.get(end).is_some_and(|byte| is_name_continue(*byte)) {
            end += 1;
        }
        return (bytes.get(end) == Some(&b'}')).then_some(end + 1);
    }

    if !is_name_start(next) {
        return None;
    }
    let mut end = start + 2;
    while bytes.get(end).is_some_and(|byte| is_name_continue(*byte)) {
        end += 1;
    }
    Some(end)
}

fn percent_expansion_end(bytes: &[u8], start: usize) -> Option<usize> {
    let name_start = start + 1;
    let first = *bytes.get(name_start)?;
    if !is_name_start(first) {
        return None;
    }
    let mut end = name_start + 1;
    while bytes.get(end).is_some_and(|byte| is_name_continue(*byte)) {
        end += 1;
    }
    (bytes.get(end) == Some(&b'%')).then_some(end + 1)
}

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_name_continue(byte: u8) -> bool {
    is_name_start(byte) || byte.is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::hash::{Hash, Hasher};
    use std::collections::{BTreeMap, HashMap, hash_map::DefaultHasher};

    fn hash(value: &AssetPath) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn accepts_portable_logical_paths_without_normalization() {
        let accepted = [
            "kick.wav",
            "assets/drums/kick.wav",
            "録音/ギター.wav",
            "assets/My Guitar.wav",
            "assets/.hidden.wav",
            "assets/sample..wav",
            "assets/sample",
            "assets/sample.flac",
            "assets/CON.wav",
            "assets/NUL.wav",
            "assets/take?.wav",
            "assets/kick.wav.",
            "assets/kick.wav ",
            "assets/ /kick.wav",
            "assets/%2e%2e/kick.wav",
            "assets/take:01.wav",
            "assets/C:kick.wav",
            "録音:take.wav",
            "assets/~kick.wav",
            "assets/kick~.wav",
            "assets/100% Funk.wav",
            "assets/$100.wav",
            "assets/price$.wav",
            "assets/%20.wav",
            "assets/${}.wav",
            "assets/%VAR-NAME%.wav",
            "assets/${HOME:-default}/kick.wav",
            "assets/control\u{0001}byte.wav",
        ];
        for text in accepted {
            assert_eq!(AssetPath::new(text).unwrap().as_str(), text, "{text:?}");
        }

        let composed = AssetPath::new("assets/é.wav").unwrap();
        let decomposed = AssetPath::new("assets/e\u{301}.wav").unwrap();
        assert_ne!(composed, decomposed);
        assert_ne!(
            AssetPath::new("assets/Kick.wav").unwrap(),
            AssetPath::new("assets/kick.wav").unwrap()
        );
        assert_eq!(
            AssetPath::new(" assets/kick.wav ").unwrap().as_str(),
            " assets/kick.wav "
        );
    }

    #[test]
    fn rejects_structural_errors_in_the_required_priority() {
        let cases = [
            ("", AssetPathError::EmptyPath),
            ("a\0b\\c", AssetPathError::Nul),
            ("a\\b", AssetPathError::Backslash),
            ("/assets/kick.wav", AssetPathError::AbsolutePath),
            ("//server/share.wav", AssetPathError::AbsolutePath),
            ("C:/assets//kick.wav", AssetPathError::DrivePrefix),
            ("C:\\assets\\kick.wav", AssetPathError::Backslash),
            ("C:kick.wav", AssetPathError::DrivePrefix),
            ("z:sample.wav", AssetPathError::DrivePrefix),
            ("https://example.com/a.wav", AssetPathError::UrlScheme),
            ("file:sample.wav", AssetPathError::UrlScheme),
            ("custom+audio:sample.wav", AssetPathError::UrlScheme),
            ("~/../kick.wav", AssetPathError::HomeExpansion),
            ("~user/kick.wav", AssetPathError::HomeExpansion),
            ("~+/kick.wav", AssetPathError::HomeExpansion),
            ("~-/kick.wav", AssetPathError::HomeExpansion),
            ("~kick.wav", AssetPathError::HomeExpansion),
            (
                "assets//../$HOME.wav",
                AssetPathError::InvalidComponent {
                    kind: InvalidAssetPathComponent::Empty,
                    index: 1,
                },
            ),
            (
                "assets/../$HOME.wav",
                AssetPathError::InvalidComponent {
                    kind: InvalidAssetPathComponent::Parent,
                    index: 1,
                },
            ),
            (
                "assets/drums/../kick.wav",
                AssetPathError::InvalidComponent {
                    kind: InvalidAssetPathComponent::Parent,
                    index: 2,
                },
            ),
            ("$HOME/kick.wav", AssetPathError::EnvironmentExpansion),
            ("${HOME}/kick.wav", AssetPathError::EnvironmentExpansion),
            (
                "%USERPROFILE%/kick.wav",
                AssetPathError::EnvironmentExpansion,
            ),
            (
                "assets/$USER/kick.wav",
                AssetPathError::EnvironmentExpansion,
            ),
            (
                "assets/take_${NUMBER}.wav",
                AssetPathError::EnvironmentExpansion,
            ),
            (
                "assets/%TEMP%/kick.wav",
                AssetPathError::EnvironmentExpansion,
            ),
        ];

        for (text, expected) in cases {
            assert_eq!(AssetPath::new(text), Err(expected), "{text:?}");
        }
        assert_eq!(
            AssetPath::new("assets/./kick.wav"),
            Err(AssetPathError::InvalidComponent {
                kind: InvalidAssetPathComponent::Dot,
                index: 1,
            })
        );
    }

    #[test]
    fn environment_scanner_finds_each_recognized_form_and_skips_nonmatches() {
        for text in [
            "$HOME/x",
            "${HOME}/x",
            "%HOME%/x",
            "assets/$USER/x",
            "assets/${USER_2}/x",
            "assets/%USER2%/x",
            "assets/${BAD-NAME}/$HOME/x",
            "assets/$$${HOME}/x",
            "assets/%broken/$HOME/x",
        ] {
            assert_eq!(
                AssetPath::new(text),
                Err(AssetPathError::EnvironmentExpansion),
                "{text:?}"
            );
        }
        for text in [
            "assets/$100.wav",
            "assets/price$.wav",
            "assets/${}.wav",
            "assets/%VAR-NAME%.wav",
            "assets/${HOME:-default}/x",
            "assets/100% Funk.wav",
        ] {
            assert!(AssetPath::new(text).is_ok(), "{text:?}");
        }

        let malformed_long_candidate = format!("assets/%{}bad/$HOME.wav", "A".repeat(100_000));
        assert_eq!(
            AssetPath::new(malformed_long_candidate),
            Err(AssetPathError::EnvironmentExpansion)
        );
    }

    #[test]
    fn all_constructors_share_validation_and_string_constructor_reuses_allocation() {
        for text in ["assets/kick.wav", "録音/ギター.wav"] {
            let from_new = AssetPath::new(text).unwrap();
            let from_new_string = AssetPath::new(text.to_owned()).unwrap();
            let from_str = AssetPath::try_from(text).unwrap();
            let from_parse = text.parse::<AssetPath>().unwrap();
            let from_string = AssetPath::try_from(text.to_owned()).unwrap();
            assert_eq!(from_new, from_str);
            assert_eq!(from_new, from_new_string);
            assert_eq!(from_new, from_parse);
            assert_eq!(from_new, from_string);
        }
        for text in ["", "a/../b", "$HOME/a", "C:/a"] {
            let expected = AssetPath::new(text).unwrap_err();
            assert_eq!(AssetPath::new(text.to_owned()), Err(expected));
            assert_eq!(AssetPath::try_from(text), Err(expected));
            assert_eq!(text.parse::<AssetPath>(), Err(expected));
            assert_eq!(AssetPath::try_from(text.to_owned()), Err(expected));
        }

        let mut owned = String::with_capacity(256);
        owned.push_str("assets/kick.wav");
        let original_ptr = owned.as_ptr();
        let path = AssetPath::try_from(owned).unwrap();
        assert_eq!(path.as_str().as_ptr(), original_ptr);
    }

    #[test]
    fn traits_components_clone_and_owned_conversion_follow_the_retained_text() {
        let path = AssetPath::new("assets/drums/kick.wav").unwrap();
        let clone = path.clone();
        assert_eq!(path, clone);
        assert_eq!(path.as_ref(), path.as_str());
        assert_eq!(<AssetPath as Borrow<str>>::borrow(&path), path.as_str());
        assert_eq!(path.to_string(), "assets/drums/kick.wav");
        assert_eq!(
            path.components().collect::<Vec<_>>(),
            ["assets", "drums", "kick.wav"]
        );

        let same = AssetPath::new("assets/drums/kick.wav").unwrap();
        assert_eq!(path.cmp(&same), core::cmp::Ordering::Equal);
        assert_eq!(hash(&path), hash(&same));
        let mut map = BTreeMap::new();
        map.insert(path.clone(), 7);
        assert_eq!(map.get("assets/drums/kick.wav"), Some(&7));
        let mut hash_map = HashMap::new();
        hash_map.insert(path.clone(), 11);
        assert_eq!(hash_map.get("assets/drums/kick.wav"), Some(&11));
        assert_eq!(path.into_string(), "assets/drums/kick.wav");
    }

    #[test]
    fn paths_have_no_model_specific_length_limit() {
        let long = format!("assets/{}", "x".repeat(200_000));
        let path = AssetPath::new(long.clone()).unwrap();
        assert_eq!(path.as_str(), long);
    }
}
