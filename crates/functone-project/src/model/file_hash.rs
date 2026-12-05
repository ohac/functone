//! Fixed-size Project File Hash values for expected SHA-256 digests.
//!
//! This model stores the digest bytes; it does not calculate SHA-256 or read
//! and verify a file. Text input accepts mixed-case hexadecimal after the
//! exact lowercase `sha256:` prefix. Display always emits lowercase hex.
//!
//! ```
//! use functone_project::model::FileHash;
//!
//! let hash: FileHash = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
//!     .parse()
//!     .unwrap();
//! assert_eq!(hash.as_bytes()[0], 0xe3);
//! assert_eq!(hash.to_string(), "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
//! ```
//!
//! The byte field is private so callers must use the fixed-size constructors:
//!
//! ```compile_fail
//! use functone_project::model::FileHash;
//! let _ = FileHash([0; 32]);
//! ```
//!
//! FileHash has no implicit zero/default value:
//!
//! ```compile_fail
//! use functone_project::model::FileHash;
//! let _ = FileHash::default();
//! ```
//!
//! Bytes are exposed only through a shared reference:
//!
//! ```compile_fail
//! use functone_project::model::FileHash;
//! let hash = FileHash::from_bytes([0; 32]);
//! hash.as_bytes()[0] = 1;
//! ```

use core::fmt;
use core::str::FromStr;

/// An expected SHA-256 digest of an external Asset's complete raw byte stream.
///
/// The value contains only the 32 digest bytes. It does not compute a digest,
/// verify file contents, or convert to Runtime Audio hashes. Its ordinary
/// Rust equality, ordering, and hashing are defined by the byte array; the
/// Rust `Hash` implementation is not a persistent content hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileHash([u8; 32]);

impl FileHash {
    /// Constructs a FileHash from any fixed-size digest byte array.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Returns the digest bytes by shared reference.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Consumes the FileHash and returns its digest bytes.
    pub const fn into_bytes(self) -> [u8; 32] {
        self.0
    }
}

impl From<[u8; 32]> for FileHash {
    fn from(bytes: [u8; 32]) -> Self {
        Self::from_bytes(bytes)
    }
}

impl AsRef<[u8; 32]> for FileHash {
    fn as_ref(&self) -> &[u8; 32] {
        self.as_bytes()
    }
}

impl FromStr for FileHash {
    type Err = FileHashError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let hex = value
            .strip_prefix("sha256:")
            .ok_or(FileHashError::InvalidPrefix)?;
        let hex = hex.as_bytes();

        if hex.len() != 64 {
            return Err(FileHashError::InvalidHexLength { actual: hex.len() });
        }

        let mut bytes = [0; 32];
        for (index, pair) in hex.chunks_exact(2).enumerate() {
            let high = decode_hex_digit(pair[0])
                .ok_or(FileHashError::InvalidHexDigit { index: index * 2 })?;
            let low = decode_hex_digit(pair[1]).ok_or(FileHashError::InvalidHexDigit {
                index: index * 2 + 1,
            })?;
            bytes[index] = (high << 4) | low;
        }

        Ok(Self::from_bytes(bytes))
    }
}

impl TryFrom<&str> for FileHash {
    type Error = FileHashError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::from_str(value)
    }
}

impl fmt::Display for FileHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sha256:")?;
        for byte in self.as_bytes() {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// An invalid textual `sha256:<hex>` FileHash representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileHashError {
    /// The input does not begin with the exact lowercase `sha256:` prefix.
    InvalidPrefix,
    /// The UTF-8 byte length of the hex portion is not 64.
    InvalidHexLength {
        /// Actual number of bytes following the prefix.
        actual: usize,
    },
    /// A non-ASCII-hex byte occurred in a 64-byte hex portion.
    InvalidHexDigit {
        /// Zero-based byte index within the hex portion, excluding the prefix.
        index: usize,
    },
}

impl fmt::Display for FileHashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPrefix => f.write_str("File Hash must begin with 'sha256:'"),
            Self::InvalidHexLength { actual } => {
                write!(f, "File Hash SHA-256 hex must be 64 bytes, got {actual}")
            }
            Self::InvalidHexDigit { index } => {
                write!(f, "invalid File Hash hex byte at index {index}")
            }
        }
    }
}

impl std::error::Error for FileHashError {}

fn decode_hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::hash::{Hash, Hasher};
    use std::collections::{HashMap, hash_map::DefaultHasher};

    const EMPTY_SHA256_BYTES: [u8; 32] = [
        0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9,
        0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52,
        0xb8, 0x55,
    ];
    const ABC_SHA256_BYTES: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];

    const CONST_HASH: FileHash = FileHash::from_bytes([0; 32]);
    const CONST_HASH_BYTES: &[u8; 32] = CONST_HASH.as_bytes();
    const CONST_HASH_INTO_BYTES: [u8; 32] = CONST_HASH.into_bytes();

    fn hash(value: &FileHash) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    fn clone_via_clone<T: Clone>(value: &T) -> T {
        value.clone()
    }

    fn text(hex: &str) -> String {
        format!("sha256:{hex}")
    }

    fn upper_hex(hex: &str) -> String {
        hex.bytes()
            .map(|byte| (byte as char).to_ascii_uppercase())
            .collect()
    }

    #[test]
    fn constructs_from_fixed_bytes_and_exposes_them_without_mutation() {
        let zero = FileHash::from_bytes([0; 32]);
        assert_eq!(zero.as_bytes(), &[0; 32]);
        assert_eq!(zero.into_bytes(), [0; 32]);
        assert_eq!(FileHash::from([0xff; 32]).into_bytes(), [0xff; 32]);
        assert_eq!(CONST_HASH_BYTES, &[0; 32]);
        assert_eq!(CONST_HASH_INTO_BYTES, [0; 32]);

        let mut all_bytes = [0; 32];
        for (index, byte) in all_bytes.iter_mut().enumerate() {
            *byte = index as u8;
        }
        for (index, byte) in all_bytes.iter_mut().enumerate() {
            *byte = (255 - index) as u8;
        }
        let digest = FileHash::from_bytes(all_bytes);
        assert_eq!(digest.as_bytes(), &all_bytes);
        assert_eq!(digest.into_bytes(), all_bytes);
    }

    #[test]
    fn parses_lower_upper_and_mixed_hex_and_emits_canonical_lowercase() {
        let lower = "0123456789abcdef".repeat(4);
        let upper = upper_hex(&lower);
        let mixed = "0123456789aBcDeF".repeat(4);
        let expected = FileHash::from_bytes([
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
            0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67,
            0x89, 0xab, 0xcd, 0xef,
        ]);

        for encoded in [&lower, &upper, &mixed] {
            let parsed = FileHash::from_str(&text(encoded)).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(parsed.to_string(), text(&lower));
        }
        assert_eq!(expected.to_string().len(), 71);
        assert!(expected.to_string().is_ascii());
    }

    #[test]
    fn canonical_encoding_preserves_leading_zeroes_and_all_byte_values() {
        let leading_zeroes = FileHash::from_bytes([0; 32]);
        assert_eq!(leading_zeroes.to_string(), text(&"00".repeat(32)));

        // Each adjacent pair covers every nibble value from 0 through 15;
        // expected text is produced from a separate literal lookup table.
        let bytes = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff, 0x01, 0x12, 0x23, 0x34, 0x45, 0x56, 0x67, 0x78, 0x89, 0x9a, 0xab, 0xbc,
            0xcd, 0xde, 0xef, 0xf0,
        ];
        let expected_hex = "00112233445566778899aabbccddeeff0112233445566778899aabbccddeeff0";
        let digest = FileHash::from_bytes(bytes);
        assert_eq!(digest.to_string(), text(expected_hex));
        assert_eq!(FileHash::from_str(&digest.to_string()).unwrap(), digest);

        for value in 0_u16..=255 {
            let byte = value as u8;
            let bytes = [byte; 32];
            let expected_byte = format!("{:02x}", byte);
            let encoded = FileHash::from_bytes(bytes).to_string();
            for chunk in encoded[7..].as_bytes().chunks_exact(2) {
                assert_eq!(chunk, expected_byte.as_bytes());
            }
            assert_eq!(FileHash::from_str(&encoded).unwrap().into_bytes(), bytes);
        }
    }

    #[test]
    fn parses_known_sha256_vectors_against_independent_bytes() {
        let empty = FileHash::from_bytes(EMPTY_SHA256_BYTES);
        let abc = FileHash::from_bytes(ABC_SHA256_BYTES);
        assert_eq!(
            FileHash::from_str(
                "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            )
            .unwrap(),
            empty
        );
        assert_eq!(
            empty.to_string(),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            FileHash::from_str(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            )
            .unwrap(),
            abc
        );
        assert_eq!(
            abc.to_string(),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rejects_invalid_prefix_before_length_or_hex_errors() {
        for value in [
            "",
            "SHA256:abcd",
            "Sha256:abcd",
            "sha-256:abcd",
            "sha512:abcd",
        ] {
            assert_eq!(FileHash::from_str(value), Err(FileHashError::InvalidPrefix));
        }
        assert_eq!(
            FileHash::from_str(&"0".repeat(64)),
            Err(FileHashError::InvalidPrefix)
        );
        assert_eq!(
            FileHash::from_str("sha256:"),
            Err(FileHashError::InvalidHexLength { actual: 0 })
        );
        assert_eq!(
            FileHash::from_str("sha256:xyz"),
            Err(FileHashError::InvalidHexLength { actual: 3 })
        );
    }

    #[test]
    fn rejects_incorrect_utf8_byte_lengths_before_invalid_digits() {
        for actual in [63, 65] {
            let value = text(&"g".repeat(actual));
            assert_eq!(
                FileHash::from_str(&value),
                Err(FileHashError::InvalidHexLength { actual })
            );
        }
        let non_ascii_long = text(&format!("{}é", "0".repeat(63)));
        assert_eq!(
            FileHash::from_str(&non_ascii_long),
            Err(FileHashError::InvalidHexLength { actual: 65 })
        );
        let non_ascii_exact_bytes = text(&format!("00é{}", "0".repeat(60)));
        assert_eq!(
            FileHash::from_str(&non_ascii_exact_bytes),
            Err(FileHashError::InvalidHexDigit { index: 2 })
        );
    }

    #[test]
    fn reports_first_invalid_hex_byte_and_rejects_controls_and_whitespace() {
        for index in [0, 31, 63] {
            let mut hex = vec![b'0'; 64];
            hex[index] = b'g';
            let input = format!("sha256:{}", String::from_utf8(hex).unwrap());
            assert_eq!(
                FileHash::from_str(&input),
                Err(FileHashError::InvalidHexDigit { index })
            );
        }
        let mut multiple = vec![b'0'; 64];
        multiple[2] = b'g';
        multiple[4] = b'z';
        assert_eq!(
            FileHash::from_str(&format!("sha256:{}", String::from_utf8(multiple).unwrap())),
            Err(FileHashError::InvalidHexDigit { index: 2 })
        );

        for bad in [b' ', b'\t', b'\n', 0, 0x7f, b'/', b':', b'_', b'-'] {
            let mut hex = vec![b'0'; 64];
            hex[17] = bad;
            let input = format!("sha256:{}", String::from_utf8(hex).unwrap());
            assert_eq!(
                FileHash::from_str(&input),
                Err(FileHashError::InvalidHexDigit { index: 17 })
            );
        }
    }

    #[test]
    fn equality_order_hash_and_map_keys_follow_digest_bytes() {
        let lower = FileHash::from_str(&text(&"ab".repeat(32))).unwrap();
        let upper = FileHash::from_str(&text(&"AB".repeat(32))).unwrap();
        assert_eq!(lower, upper);
        assert_eq!(hash(&lower), hash(&upper));

        let before = FileHash::from_bytes([0; 32]);
        let mut after_bytes = [0; 32];
        after_bytes[31] = 1;
        let after = FileHash::from_bytes(after_bytes);
        assert!(before < after);
        assert_ne!(before, after);

        let mut map = HashMap::new();
        map.insert(lower, "kept");
        assert_eq!(map.get(&upper), Some(&"kept"));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn all_conversion_traits_round_trip_and_none_is_distinct_from_zero() {
        let bytes = ABC_SHA256_BYTES;
        let via_from = FileHash::from(bytes);
        let via_const = FileHash::from_bytes(bytes);
        let via_parse = FileHash::from_str(&via_from.to_string()).unwrap();
        let via_try_from = FileHash::try_from(via_from.to_string().as_str()).unwrap();
        assert_eq!(via_from, via_const);
        assert_eq!(via_from, via_parse);
        assert_eq!(via_from, via_try_from);
        assert_eq!(<FileHash as AsRef<[u8; 32]>>::as_ref(&via_from), &bytes);
        assert_eq!(via_from.as_bytes(), &bytes);
        assert_eq!(via_from.into_bytes(), bytes);
        let invalid = "sha256:gg00000000000000000000000000000000000000000000000000000000000000";
        assert_eq!(FileHash::try_from(invalid), FileHash::from_str(invalid));

        let none: Option<FileHash> = None;
        let some_zero = Some(FileHash::from_bytes([0; 32]));
        assert_ne!(none, some_zero);
        assert_eq!(some_zero, Some(FileHash::from_bytes([0; 32])));
    }

    #[test]
    fn copy_clone_display_and_parse_preserve_the_value() {
        let value = FileHash::from_bytes(ABC_SHA256_BYTES);
        let copied = value;
        let cloned = clone_via_clone(&value);
        assert_eq!(value, copied);
        assert_eq!(value, cloned);
        assert_eq!(value.to_string().len(), 71);
        assert_eq!(FileHash::from_str(&value.to_string()).unwrap(), value);
    }

    #[test]
    fn rejects_very_long_input_after_constant_size_prefix_and_length_checks() {
        let input = text(&"0".repeat(1_000_000));
        assert_eq!(
            FileHash::from_str(&input),
            Err(FileHashError::InvalidHexLength { actual: 1_000_000 })
        );
    }
}
