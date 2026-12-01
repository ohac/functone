/// Resource caps shared by the JSON input boundary and lexer.
///
/// `max_depth` and `max_nodes` are reserved for the iterative document parser
/// in H.2a.4. They are not enforced by this lexer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct JsonLimits {
    pub(super) max_input_bytes: usize,
    pub(super) max_depth: usize,
    pub(super) max_number_bytes: usize,
    pub(super) max_string_bytes: usize,
    pub(super) max_nodes: usize,
}

impl Default for JsonLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_depth: 128,
            max_number_bytes: 4_096,
            max_string_bytes: 8 * 1024 * 1024,
            max_nodes: 1_000_000,
        }
    }
}
