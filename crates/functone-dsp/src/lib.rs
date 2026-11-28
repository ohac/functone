//! Portable DSP crate; processing is introduced in a later milestone.

#[cfg(test)]
mod tests {
    #[test]
    fn package_metadata_is_available() {
        assert_eq!(env!("CARGO_PKG_NAME"), "functone-dsp");
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
    }
}
