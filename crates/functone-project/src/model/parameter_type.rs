//! Project Parameter Type vocabulary and built-in type identifiers.
//!
//! Model equality preserves authored Enum choice order, while
//! [`ParameterType::same_type_as`] compares Enum choices as a set.
//!
//! ```
//! use functone_project::model::{EnumChoices, ParameterType};
//!
//! let authored = ParameterType::Enum(
//!     EnumChoices::new(vec!["low".into(), "high".into()]).unwrap(),
//! );
//! let reordered = ParameterType::Enum(
//!     EnumChoices::new(vec!["high".into(), "low".into()]).unwrap(),
//! );
//! assert_ne!(authored, reordered); // Model equality preserves presentation order.
//! assert!(authored.same_type_as(&reordered)); // Type identity does not.
//!
//! let nested = ParameterType::Array(Box::new(authored));
//! assert_eq!(nested.kind_name(), "array");
//! ```

use core::fmt;
use core::str::FromStr;
use std::collections::{BTreeMap, BTreeSet};

/// A Project parameter's declared value type.
///
/// Recursive arrays may be constructed directly through the Rust API. Their
/// recursive derived operations do not promise stack safety for arbitrarily
/// deep values. External JSON construction is bounded by the JSON parser's
/// configured nesting limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterType {
    /// Boolean value.
    Bool,
    /// Signed 32-bit integer.
    I32,
    /// Unsigned 32-bit integer.
    U32,
    /// Signed 64-bit integer.
    I64,
    /// Unsigned 64-bit integer.
    U64,
    /// Finite IEEE 754 binary64 value.
    F64,
    /// Rational value.
    Rational,
    /// UTF-8 string.
    String,
    /// Ordered array whose elements have the given type.
    Array(Box<ParameterType>),
    /// String value selected from a declared set of choices.
    Enum(EnumChoices),
    /// Structured built-in value.
    Builtin(BuiltinType),
    /// Semantic frame count.
    FrameCount,
    /// Semantic frame position.
    FramePosition,
    /// Project sample rate.
    SampleRate,
    /// Raw sample value.
    Sample,
    /// Asset reference.
    AssetRef,
    /// Tuning reference.
    TuningRef,
    /// Tempo map reference.
    TempoMapRef,
    /// Sequence reference.
    SequenceRef,
    /// Tagged time position.
    TimePosition,
}

impl ParameterType {
    /// Returns whether this type supports ordered numeric min/max constraints.
    ///
    /// This is a type classification only. It does not validate values or
    /// imply conversion between different numeric or semantic types.
    pub const fn is_numeric(&self) -> bool {
        match self {
            Self::I32
            | Self::U32
            | Self::I64
            | Self::U64
            | Self::F64
            | Self::Rational
            | Self::FrameCount
            | Self::FramePosition
            | Self::SampleRate
            | Self::Sample => true,
            Self::Bool
            | Self::String
            | Self::Array(_)
            | Self::Enum(_)
            | Self::Builtin(_)
            | Self::AssetRef
            | Self::TuningRef
            | Self::TempoMapRef
            | Self::SequenceRef
            | Self::TimePosition => false,
        }
    }

    /// Returns the Project Format `kind` name for this type.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::I32 => "i32",
            Self::U32 => "u32",
            Self::I64 => "i64",
            Self::U64 => "u64",
            Self::F64 => "f64",
            Self::Rational => "rational",
            Self::String => "string",
            Self::Array(_) => "array",
            Self::Enum(_) => "enum",
            Self::Builtin(_) => "builtin",
            Self::FrameCount => "frame_count",
            Self::FramePosition => "frame_position",
            Self::SampleRate => "sample_rate",
            Self::Sample => "sample",
            Self::AssetRef => "asset_ref",
            Self::TuningRef => "tuning_ref",
            Self::TempoMapRef => "tempo_map_ref",
            Self::SequenceRef => "sequence_ref",
            Self::TimePosition => "time_position",
        }
    }

    /// Returns whether these types identify the same parameter type.
    ///
    /// Enum choice order is ignored here, although it remains significant to
    /// [`PartialEq`] and [`Eq`] for Model equality.
    pub fn same_type_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool, Self::Bool)
            | (Self::I32, Self::I32)
            | (Self::U32, Self::U32)
            | (Self::I64, Self::I64)
            | (Self::U64, Self::U64)
            | (Self::F64, Self::F64)
            | (Self::Rational, Self::Rational)
            | (Self::String, Self::String)
            | (Self::FrameCount, Self::FrameCount)
            | (Self::FramePosition, Self::FramePosition)
            | (Self::SampleRate, Self::SampleRate)
            | (Self::Sample, Self::Sample)
            | (Self::AssetRef, Self::AssetRef)
            | (Self::TuningRef, Self::TuningRef)
            | (Self::TempoMapRef, Self::TempoMapRef)
            | (Self::SequenceRef, Self::SequenceRef)
            | (Self::TimePosition, Self::TimePosition) => true,
            (Self::Array(left), Self::Array(right)) => left.same_type_as(right),
            (Self::Enum(left), Self::Enum(right)) => left.same_choices_as(right),
            (Self::Builtin(left), Self::Builtin(right)) => left == right,
            _ => false,
        }
    }
}

/// A nonempty, ordered list of distinct Enum values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumChoices {
    values: Vec<String>,
}

impl EnumChoices {
    /// Creates choices while preserving their authored order.
    pub fn new(values: Vec<String>) -> Result<Self, EnumChoicesError> {
        if values.is_empty() {
            return Err(EnumChoicesError::Empty);
        }

        let mut first_indices = BTreeMap::<&str, usize>::new();
        for (duplicate_index, value) in values.iter().enumerate() {
            if let Some(&first_index) = first_indices.get(value.as_str()) {
                return Err(EnumChoicesError::Duplicate {
                    first_index,
                    duplicate_index,
                });
            }
            first_indices.insert(value, duplicate_index);
        }

        Ok(Self { values })
    }

    /// Returns choices in their authored order.
    pub fn values(&self) -> &[String] {
        &self.values
    }

    /// Consumes this value and returns choices in their authored order.
    pub fn into_values(self) -> Vec<String> {
        self.values
    }

    /// Returns whether an exact UTF-8 string match exists.
    pub fn contains(&self, value: &str) -> bool {
        self.values.iter().any(|choice| choice == value)
    }

    fn same_choices_as(&self, other: &Self) -> bool {
        let left = self
            .values
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let right = other
            .values
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        left == right
    }
}

/// Failure to construct a valid set of Enum choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumChoicesError {
    /// No choices were provided.
    Empty,
    /// A choice was repeated; indices refer to the input order.
    Duplicate {
        /// Index of the first occurrence.
        first_index: usize,
        /// Index of the repeated occurrence.
        duplicate_index: usize,
    },
}

impl fmt::Display for EnumChoicesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Enum choices must contain at least one value"),
            Self::Duplicate {
                first_index,
                duplicate_index,
            } => write!(
                f,
                "Enum choice at index {duplicate_index} duplicates choice at index {first_index}"
            ),
        }
    }
}

impl std::error::Error for EnumChoicesError {}

/// One of the closed set of structured Project built-in types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinType {
    /// Control definition structure.
    ControlDefinition,
    /// Sampler start and end range.
    SamplerRange,
    /// Sampler loop mode.
    SamplerLoop,
    /// Additive sine partial structure.
    SinePartial,
    /// FormantSynth resonator structure.
    FormantSynthFormant,
    /// FormantSynth keyframe structure.
    FormantSynthKeyframe,
    /// Compressor knee structure.
    CompressorKnee,
    /// Time range structure.
    TimeRange,
}

impl BuiltinType {
    /// All supported built-in types in stable catalog order.
    pub const ALL: [Self; 8] = [
        Self::ControlDefinition,
        Self::SamplerRange,
        Self::SamplerLoop,
        Self::SinePartial,
        Self::FormantSynthFormant,
        Self::FormantSynthKeyframe,
        Self::CompressorKnee,
        Self::TimeRange,
    ];

    /// Returns the exact saved name of this built-in type.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ControlDefinition => "control_definition",
            Self::SamplerRange => "sampler_range",
            Self::SamplerLoop => "sampler_loop",
            Self::SinePartial => "sine_partial",
            Self::FormantSynthFormant => "formant_synth_formant",
            Self::FormantSynthKeyframe => "formant_synth_keyframe",
            Self::CompressorKnee => "compressor_knee",
            Self::TimeRange => "time_range",
        }
    }
}

impl fmt::Display for BuiltinType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BuiltinType {
    type Err = BuiltinTypeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|builtin| builtin.as_str() == value)
            .ok_or(BuiltinTypeError)
    }
}

/// Error returned when a string is not an exact built-in type name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinTypeError;

impl fmt::Display for BuiltinTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown built-in type name")
    }
}

impl std::error::Error for BuiltinTypeError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_parameter_type_has_its_project_kind_name() {
        let cases = [
            (ParameterType::Bool, "bool"),
            (ParameterType::I32, "i32"),
            (ParameterType::U32, "u32"),
            (ParameterType::I64, "i64"),
            (ParameterType::U64, "u64"),
            (ParameterType::F64, "f64"),
            (ParameterType::Rational, "rational"),
            (ParameterType::String, "string"),
            (ParameterType::Array(Box::new(ParameterType::F64)), "array"),
            (
                ParameterType::Enum(EnumChoices::new(vec!["a".into()]).unwrap()),
                "enum",
            ),
            (ParameterType::Builtin(BuiltinType::SamplerRange), "builtin"),
            (ParameterType::FrameCount, "frame_count"),
            (ParameterType::FramePosition, "frame_position"),
            (ParameterType::SampleRate, "sample_rate"),
            (ParameterType::Sample, "sample"),
            (ParameterType::AssetRef, "asset_ref"),
            (ParameterType::TuningRef, "tuning_ref"),
            (ParameterType::TempoMapRef, "tempo_map_ref"),
            (ParameterType::SequenceRef, "sequence_ref"),
            (ParameterType::TimePosition, "time_position"),
        ];
        assert_eq!(cases.len(), 20);
        for (parameter_type, name) in cases {
            assert_eq!(parameter_type.kind_name(), name);
            assert_eq!(parameter_type.clone(), parameter_type);
        }
    }

    #[test]
    fn parameter_type_clones_can_be_edited_independently() {
        let original = ParameterType::Array(Box::new(ParameterType::F64));
        let mut edited = original.clone();
        if let ParameterType::Array(element) = &mut edited {
            **element = ParameterType::Rational;
        } else {
            unreachable!("the test value is an Array");
        }

        assert_eq!(original, ParameterType::Array(Box::new(ParameterType::F64)));
        assert_eq!(
            edited,
            ParameterType::Array(Box::new(ParameterType::Rational))
        );
    }

    #[test]
    fn enum_choices_preserve_order_and_validate_exact_strings() {
        assert_eq!(EnumChoices::new(vec![]), Err(EnumChoicesError::Empty));
        assert_eq!(
            EnumChoices::new(vec!["a".into(), "b".into(), "b".into(), "a".into()]),
            Err(EnumChoicesError::Duplicate {
                first_index: 1,
                duplicate_index: 2,
            })
        );
        assert_eq!(
            EnumChoices::new(vec![String::new(), "".into()]),
            Err(EnumChoicesError::Duplicate {
                first_index: 0,
                duplicate_index: 1,
            })
        );

        let composed = "é".to_owned();
        let decomposed = "e\u{301}".to_owned();
        let values = vec![
            "".to_owned(),
            " A ".to_owned(),
            "a".to_owned(),
            composed.clone(),
            decomposed.clone(),
            "日本語".to_owned(),
        ];
        let choices = EnumChoices::new(values.clone()).unwrap();
        assert_eq!(choices.values(), values.as_slice());
        assert_eq!(choices.clone(), choices);
        assert!(choices.contains(""));
        assert!(choices.contains(" A "));
        assert!(choices.contains("a"));
        assert!(choices.contains(&composed));
        assert!(choices.contains(&decomposed));
        assert!(!choices.contains("A"));
        assert_eq!(choices.into_values(), values);
    }

    #[test]
    fn enum_error_is_displayable_and_implements_error() {
        let empty = EnumChoicesError::Empty;
        assert!(std::error::Error::source(&empty).is_none());
        assert!(empty.to_string().contains("at least one"));
        let duplicate = EnumChoicesError::Duplicate {
            first_index: 2,
            duplicate_index: 4,
        };
        assert!(duplicate.to_string().contains("index 4"));
        assert!(duplicate.to_string().contains("index 2"));
    }

    #[test]
    fn model_equality_and_type_identity_have_distinct_enum_order_rules() {
        let enum_ab =
            || ParameterType::Enum(EnumChoices::new(vec!["a".into(), "b".into()]).unwrap());
        let enum_ba =
            || ParameterType::Enum(EnumChoices::new(vec!["b".into(), "a".into()]).unwrap());
        let enum_a = || ParameterType::Enum(EnumChoices::new(vec!["a".into()]).unwrap());

        assert_eq!(enum_ab(), enum_ab());
        assert_ne!(enum_ab(), enum_ba());
        assert!(enum_ab().same_type_as(&enum_ba()));
        assert!(!enum_ab().same_type_as(&enum_a()));
        assert!(
            ParameterType::Array(Box::new(enum_ab()))
                .same_type_as(&ParameterType::Array(Box::new(enum_ba())))
        );
        assert_ne!(
            ParameterType::Array(Box::new(enum_ab())),
            ParameterType::Array(Box::new(enum_ba()))
        );
        assert!(
            !ParameterType::Array(Box::new(ParameterType::F64)).same_type_as(
                &ParameterType::Array(Box::new(ParameterType::Array(Box::new(ParameterType::F64))))
            )
        );
    }

    #[test]
    fn same_type_as_compares_variants_and_builtins_exactly() {
        let pairs = [
            (ParameterType::F64, ParameterType::F64, true),
            (ParameterType::U64, ParameterType::FrameCount, false),
            (ParameterType::I32, ParameterType::Sample, false),
            (
                ParameterType::String,
                ParameterType::Enum(EnumChoices::new(vec!["x".into()]).unwrap()),
                false,
            ),
            (
                ParameterType::Builtin(BuiltinType::SamplerRange),
                ParameterType::Builtin(BuiltinType::TimeRange),
                false,
            ),
        ];
        for (left, right, expected) in pairs {
            assert_eq!(left.same_type_as(&right), expected);
            assert_eq!(right.same_type_as(&left), expected);
        }
        assert!(
            ParameterType::Builtin(BuiltinType::SamplerRange)
                .same_type_as(&ParameterType::Builtin(BuiltinType::SamplerRange))
        );
    }

    #[test]
    fn same_type_as_is_reflexive_symmetric_and_transitive_for_representative_types() {
        let enum_ab = ParameterType::Enum(EnumChoices::new(vec!["a".into(), "b".into()]).unwrap());
        let enum_ba = ParameterType::Enum(EnumChoices::new(vec!["b".into(), "a".into()]).unwrap());
        let types = vec![
            ParameterType::Bool,
            ParameterType::U64,
            ParameterType::FrameCount,
            enum_ab.clone(),
            enum_ba.clone(),
            ParameterType::Array(Box::new(enum_ab)),
            ParameterType::Array(Box::new(enum_ba)),
            ParameterType::Builtin(BuiltinType::TimeRange),
        ];
        for a in &types {
            assert!(a.same_type_as(a));
            for b in &types {
                assert_eq!(a.same_type_as(b), b.same_type_as(a));
                for c in &types {
                    if a.same_type_as(b) && b.same_type_as(c) {
                        assert!(a.same_type_as(c));
                    }
                }
            }
        }
    }

    #[test]
    fn builtin_names_are_single_source_exact_and_round_trip() {
        let expected = [
            (BuiltinType::ControlDefinition, "control_definition"),
            (BuiltinType::SamplerRange, "sampler_range"),
            (BuiltinType::SamplerLoop, "sampler_loop"),
            (BuiltinType::SinePartial, "sine_partial"),
            (BuiltinType::FormantSynthFormant, "formant_synth_formant"),
            (BuiltinType::FormantSynthKeyframe, "formant_synth_keyframe"),
            (BuiltinType::CompressorKnee, "compressor_knee"),
            (BuiltinType::TimeRange, "time_range"),
        ];
        assert_eq!(BuiltinType::ALL.len(), 8);
        let mut unique = HashSet::new();
        for (builtin, name) in expected {
            assert!(unique.insert(builtin));
            assert_eq!(builtin.as_str(), name);
            assert_eq!(builtin.to_string(), name);
            assert_eq!(name.parse::<BuiltinType>(), Ok(builtin));
        }
        assert_eq!(unique.len(), BuiltinType::ALL.len());
        assert_eq!(BuiltinType::ALL.into_iter().collect::<HashSet<_>>(), unique);

        for invalid in [
            "",
            "Sampler_Range",
            "Sampler_range",
            " sampler_range",
            "sampler_range ",
            "builtin/sampler_range",
            "unknown",
        ] {
            let error = invalid.parse::<BuiltinType>().unwrap_err();
            assert_eq!(error, BuiltinTypeError);
            assert_eq!(error.to_string(), "unknown built-in type name");
            assert!(std::error::Error::source(&error).is_none());
        }
    }
}
