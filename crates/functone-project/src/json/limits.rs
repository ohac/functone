/// Processing limits for parsing one JSON document.
///
/// These limits are read-side resource controls, not Project Format grammar
/// restrictions. Defaults are shared by Native and WebAssembly targets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JsonLimits {
    /// Maximum number of input bytes, including whitespace and a BOM.
    pub max_input_bytes: usize,
    /// Maximum number of simultaneously open arrays and objects.
    pub max_depth: usize,
    /// Maximum bytes in a raw JSON number token.
    pub max_number_bytes: usize,
    /// Maximum bytes in a raw JSON string token, including quotes and escapes.
    pub max_string_bytes: usize,
    /// Maximum JSON Value nodes, including the root and containers.
    pub max_nodes: usize,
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

#[cfg(test)]
mod tests {
    use super::JsonLimits;

    #[test]
    fn defaults_are_the_h2f_initial_defaults_and_zero_is_not_special() {
        assert_eq!(
            JsonLimits::default(),
            JsonLimits {
                max_input_bytes: 64 * 1024 * 1024,
                max_depth: 128,
                max_number_bytes: 4096,
                max_string_bytes: 8 * 1024 * 1024,
                max_nodes: 1_000_000,
            }
        );
        let zero = JsonLimits {
            max_input_bytes: 0,
            max_depth: 0,
            max_number_bytes: 0,
            max_string_bytes: 0,
            max_nodes: 0,
        };
        assert_eq!(zero.max_depth, 0);
        assert_eq!(zero.max_nodes, 0);
    }
}
