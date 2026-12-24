//! Recognising SVG data by its first bytes, for open, place and paste routes.

/// Does `bytes` start like gzip data? An SVGZ file is a gzip-compressed SVG; whether what it
/// holds is an SVG is known only after unpacking it ([`crate::svgz::inflate`]).
pub fn is_svgz(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gzip_data_is_svgz() {
        assert!(is_svgz(&[0x1f, 0x8b, 8]));
        assert!(!is_svgz(b"<svg/>") && !is_svgz(&[0x1f]) && !is_svgz(b""));
    }
}
