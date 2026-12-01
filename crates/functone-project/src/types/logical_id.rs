use core::borrow::Borrow;
use core::fmt;
use core::str::FromStr;

/// A validated ASCII Project logical identifier.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct LogicalId(String);

/// A value that does not match the Project logical identifier grammar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LogicalIdError {
    Empty,
    InvalidFirstCharacter,
    /// The first invalid UTF-8 byte offset in the decoded ID string.
    InvalidCharacter {
        byte_offset: usize,
    },
}

impl fmt::Display for LogicalIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("logical ID cannot be empty"),
            Self::InvalidFirstCharacter => {
                f.write_str("logical ID must begin with an ASCII lowercase letter")
            }
            Self::InvalidCharacter { byte_offset } => {
                write!(f, "invalid logical ID character at byte {byte_offset}")
            }
        }
    }
}

impl std::error::Error for LogicalIdError {}

impl LogicalId {
    pub fn new(value: String) -> Result<Self, LogicalIdError> {
        Self::validate(&value)?;
        Ok(Self(value))
    }

    pub fn validate(value: &str) -> Result<(), LogicalIdError> {
        let mut bytes = value.bytes();
        let Some(first) = bytes.next() else {
            return Err(LogicalIdError::Empty);
        };
        if !first.is_ascii_lowercase() {
            return Err(LogicalIdError::InvalidFirstCharacter);
        }
        for (byte_offset, byte) in value.bytes().enumerate().skip(1) {
            if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-')
            {
                return Err(LogicalIdError::InvalidCharacter { byte_offset });
            }
        }
        Ok(())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl AsRef<str> for LogicalId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for LogicalId {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for LogicalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LogicalId {
    type Err = LogicalIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::validate(value)?;
        Ok(Self(value.to_owned()))
    }
}

impl TryFrom<String> for LogicalId {
    type Error = LogicalIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashSet};

    #[test]
    fn logical_id_uses_the_exact_ascii_grammar() {
        for valid in [
            "a",
            "main",
            "main_graph",
            "osc-1",
            "track01",
            "a--b",
            "a_",
            "a-",
            "a__b",
        ] {
            let id = LogicalId::new(valid.to_owned()).unwrap();
            assert_eq!(id.as_str(), valid);
            assert_eq!(id.to_string(), valid);
            assert_eq!(id.clone().into_string(), valid);
        }
        for invalid in [
            "",
            "Main",
            "1osc",
            "_main",
            "-main",
            "main.graph",
            "main/graph",
            "main graph",
            "メイン",
            "main\n",
            "a\0",
        ] {
            assert!(LogicalId::validate(invalid).is_err(), "{invalid:?}");
            assert!(LogicalId::new(invalid.to_owned()).is_err(), "{invalid:?}");
        }
        let long = format!("a{}", "z".repeat(10_000));
        assert!(LogicalId::new(long).is_ok());
        assert_eq!("main".parse::<LogicalId>().unwrap().as_str(), "main");
        assert_eq!(LogicalId::validate(""), Err(LogicalIdError::Empty));
        assert_eq!(
            LogicalId::validate("1a"),
            Err(LogicalIdError::InvalidFirstCharacter)
        );
        assert_eq!(
            LogicalId::validate("a/"),
            Err(LogicalIdError::InvalidCharacter { byte_offset: 1 })
        );
    }

    #[test]
    fn logical_id_traits_support_order_hash_and_borrowed_map_lookup() {
        let main = LogicalId::new("main".to_owned()).unwrap();
        let other = LogicalId::new("other".to_owned()).unwrap();
        assert_eq!(main.as_ref(), "main");
        assert_eq!(<LogicalId as Borrow<str>>::borrow(&main), "main");
        assert!(main < other);
        let mut map = BTreeMap::new();
        map.insert(main, 42);
        assert_eq!(map.get("main"), Some(&42));
        let set = HashSet::from([LogicalId::new("main".to_owned()).unwrap()]);
        assert!(set.contains(&LogicalId::new("main".to_owned()).unwrap()));
    }
}
