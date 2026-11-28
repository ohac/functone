//! Portable WASM adapter crate; bindings are introduced when needed.

#[cfg(test)]
mod tests {
    #[test]
    fn package_metadata_is_available() {
        assert_eq!(env!("CARGO_PKG_NAME"), "functone-wasm");
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
    }
}
