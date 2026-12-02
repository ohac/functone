use functone_project::{JsonLimits, RawLiteralLimits};

#[test]
fn hosts_can_copy_defaults_and_override_individual_limits() {
    let json = JsonLimits {
        max_input_bytes: 128 * 1024 * 1024,
        max_nodes: 2_000_000,
        ..JsonLimits::default()
    };
    assert_eq!(json.max_input_bytes, 128 * 1024 * 1024);
    assert_eq!(json.max_nodes, 2_000_000);
    assert_eq!(json.max_depth, 128);

    let raw = RawLiteralLimits {
        max_total_nodes: 0,
        ..RawLiteralLimits::default()
    };
    assert_eq!(raw.max_total_nodes, 0);
    assert_eq!(raw.max_total_text_bytes, 64 * 1024 * 1024);
}
