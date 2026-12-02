/// Resource caps shared by the JSON input boundary and lexer.
///
/// Input, token, depth and node caps are provisional implementation settings;
/// final Project Format defaults are deferred to H.2f.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct JsonLimits {
    pub(crate) max_input_bytes: usize,
    pub(crate) max_depth: usize,
    pub(crate) max_number_bytes: usize,
    pub(crate) max_string_bytes: usize,
    pub(crate) max_nodes: usize,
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
