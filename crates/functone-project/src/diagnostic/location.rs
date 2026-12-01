use core::fmt;

/// One component in a JSON Pointer path. Keys and array indices remain distinct.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[non_exhaustive]
pub enum PathSegment {
    Key(String),
    Index(usize),
}

/// An RFC 6901 path with a structured, deterministic ordering.
#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct JsonPointer {
    segments: Vec<PathSegment>,
}

impl JsonPointer {
    pub const fn root() -> Self {
        Self {
            segments: Vec::new(),
        }
    }

    pub fn from_segments(segments: Vec<PathSegment>) -> Self {
        Self { segments }
    }

    pub fn segments(&self) -> &[PathSegment] {
        &self.segments
    }

    pub fn push_key(&mut self, key: impl Into<String>) {
        self.segments.push(PathSegment::Key(key.into()));
    }

    pub fn push_index(&mut self, index: usize) {
        self.segments.push(PathSegment::Index(index));
    }

    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.push_key(key);
        self
    }

    pub fn with_index(mut self, index: usize) -> Self {
        self.push_index(index);
        self
    }

    /// Encode this path as an RFC 6901 JSON Pointer.
    pub fn to_pointer_string(&self) -> String {
        let mut result = String::new();
        for segment in &self.segments {
            result.push('/');
            match segment {
                PathSegment::Key(key) => {
                    for character in key.chars() {
                        match character {
                            '~' => result.push_str("~0"),
                            '/' => result.push_str("~1"),
                            other => result.push(other),
                        }
                    }
                }
                PathSegment::Index(index) => result.push_str(&index.to_string()),
            }
        }
        result
    }
}

impl fmt::Display for JsonPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_pointer_string())
    }
}

/// A zero-based UTF-8 byte offset paired with a half-open end offset.
/// Construction validates bounds and UTF-8 boundaries against the source.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SourceSpan {
    start: usize,
    end: usize,
}

impl SourceSpan {
    pub fn new(source: &str, start: usize, end: usize) -> Option<Self> {
        if start > end
            || end > source.len()
            || !source.is_char_boundary(start)
            || !source.is_char_boundary(end)
        {
            return None;
        }
        Some(Self { start, end })
    }

    pub const fn start(self) -> usize {
        self.start
    }

    pub const fn end(self) -> usize {
        self.end
    }

    /// Return one-based line/Unicode-code-point column coordinates for both ends.
    /// LF, CR and CRLF are line breaks; a CRLF pair is counted once.
    pub fn positions(self, source: &str) -> Option<(SourcePosition, SourcePosition)> {
        if self.start > self.end
            || self.end > source.len()
            || !source.is_char_boundary(self.start)
            || !source.is_char_boundary(self.end)
        {
            return None;
        }
        Some((
            position_at(source, self.start),
            position_at(source, self.end),
        ))
    }
}

fn position_at(source: &str, offset: usize) -> SourcePosition {
    let mut line = 1;
    let mut column = 1;
    let mut chars = source.char_indices().peekable();
    while let Some((byte_index, character)) = chars.next() {
        if byte_index >= offset {
            break;
        }
        if character == '\r' {
            if chars.peek().is_some_and(|(_, next)| *next == '\n') {
                if let Some((next_index, _)) = chars.next() {
                    if next_index >= offset {
                        line += 1;
                        column = 1;
                        break;
                    }
                }
            }
            line += 1;
            column = 1;
        } else if character == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    SourcePosition { line, column }
}

/// One-based line and Unicode scalar-value column.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SourcePosition {
    pub line: usize,
    pub column: usize,
}

/// Project Definition namespace, kept separate even when the text ID matches.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[non_exhaustive]
pub enum DefinitionKind {
    Graph,
    Sequence,
    Asset,
    Tuning,
    TempoMap,
    Target,
}

/// A local element within a Definition Location.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[non_exhaustive]
pub enum DefinitionElement {
    Node(String),
    Parameter(String),
    InputPort(String),
    OutputPort(String),
    NoteEvent(String),
    SequenceInstance(String),
    TargetOutput(String),
}

/// Persistent logical Definition identity plus optional local coordinates.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct DefinitionLocation {
    pub kind: DefinitionKind,
    pub id: String,
    pub elements: Vec<DefinitionElement>,
}

impl DefinitionLocation {
    pub fn new(kind: DefinitionKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
            elements: Vec::new(),
        }
    }

    pub fn with_element(mut self, element: DefinitionElement) -> Self {
        self.elements.push(element);
        self
    }
}

/// Structured hierarchy path for a particular use of a reusable definition.
/// The complete runtime/sequence path schema is added by later milestones.
#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct InstancePath(pub Vec<String>);

impl InstancePath {
    pub fn push(&mut self, id: impl Into<String>) {
        self.0.push(id.into());
    }

    pub fn segments(&self) -> &[String] {
        &self.0
    }
}

/// Coordinates available for one diagnostic location.
#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Location {
    pub pointer: Option<JsonPointer>,
    pub source_span: Option<SourceSpan>,
    pub definition: Option<DefinitionLocation>,
}

impl Location {
    pub fn at_pointer(pointer: JsonPointer) -> Self {
        Self {
            pointer: Some(pointer),
            ..Self::default()
        }
    }

    pub fn at_definition(definition: DefinitionLocation) -> Self {
        Self {
            definition: Some(definition),
            ..Self::default()
        }
    }

    pub fn with_source_span(mut self, source_span: SourceSpan) -> Self {
        self.source_span = Some(source_span);
        self
    }

    pub fn with_definition(mut self, definition: DefinitionLocation) -> Self {
        self.definition = Some(definition);
        self
    }
}

/// A secondary location associated with a diagnostic's primary location.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RelatedLocation {
    pub message: Option<String>,
    pub location: Location,
}

impl RelatedLocation {
    pub fn new(location: Location) -> Self {
        Self {
            message: None,
            location,
        }
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_and_key_segments_encode_as_rfc_6901() {
        assert_eq!(JsonPointer::root().to_string(), "");
        assert_eq!(JsonPointer::root().with_key("").to_string(), "/");
        assert_eq!(JsonPointer::root().with_key("a~/b").to_string(), "/a~0~1b");
        assert_eq!(
            JsonPointer::root().with_key("音楽/🎵").to_string(),
            "/音楽~1🎵"
        );
    }

    #[test]
    fn object_key_and_array_index_remain_distinct_and_indices_sort_numerically() {
        let key_zero = JsonPointer::root().with_key("0");
        let index_zero = JsonPointer::root().with_index(0);
        assert_ne!(key_zero.segments(), index_zero.segments());
        assert_ne!(key_zero, index_zero);

        let mut paths = [
            JsonPointer::root().with_index(10),
            JsonPointer::root().with_index(2),
            JsonPointer::root().with_index(0),
        ];
        paths.sort();
        assert_eq!(paths[0].to_string(), "/0");
        assert_eq!(paths[1].to_string(), "/2");
        assert_eq!(paths[2].to_string(), "/10");
    }

    #[test]
    fn source_span_is_half_open_and_checks_bounds_and_utf8_boundaries() {
        let source = "aé\nz";
        let span = SourceSpan::new(source, 1, 3).unwrap();
        assert_eq!((span.start(), span.end()), (1, 3));
        assert_eq!(
            span.positions(source),
            Some((
                SourcePosition { line: 1, column: 2 },
                SourcePosition { line: 1, column: 3 },
            ))
        );
        assert!(SourceSpan::new(source, 2, 3).is_none());
        assert!(SourceSpan::new(source, 4, 3).is_none());
        assert!(SourceSpan::new(source, 0, source.len() + 1).is_none());
        assert_eq!(
            SourceSpan::new(source, 3, 3).unwrap().positions(source),
            Some((
                SourcePosition { line: 1, column: 3 },
                SourcePosition { line: 1, column: 3 },
            ))
        );
    }

    #[test]
    fn source_span_positions_count_code_points_and_handle_crlf() {
        let source = "α🙂\r\nβ";
        let span = SourceSpan::new(source, source.len(), source.len()).unwrap();
        assert_eq!(
            span.positions(source),
            Some((
                SourcePosition { line: 2, column: 2 },
                SourcePosition { line: 2, column: 2 },
            ))
        );
        assert_eq!(
            SourceSpan::new("", 0, 0).unwrap().positions(""),
            Some((
                SourcePosition { line: 1, column: 1 },
                SourcePosition { line: 1, column: 1 },
            ))
        );
        let invalid = SourceSpan {
            start: 1,
            end: usize::MAX,
        };
        assert_eq!(invalid.positions("x"), None);
    }
}
