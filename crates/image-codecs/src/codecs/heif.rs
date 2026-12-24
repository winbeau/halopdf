//! HEIF / HEIC (the iPhone and Mac photo format): recognised, and opening one is an
//! [`CodecError::Unsupported`] error, never a panic.

use crate::Format;
use crate::error::CodecError;
use crate::image::Image;
use crate::options::Limits;

const F: Format = Format::Heif;

pub(crate) const NOT_IN_BUILD: &str = "HEIC/HEIF support isn't included in this build";

pub(crate) fn decode(_bytes: &[u8], _limits: &Limits, _keep_orientation: bool) -> Result<Image, CodecError> {
    Err(CodecError::unsupported(F, NOT_IN_BUILD))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_feature_heif_is_a_clear_unsupported_error() {
        let header = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic";
        assert_eq!(crate::detect(header), Some(F), "still recognised");
        let r = crate::decode(header);
        assert!(
            matches!(&r, Err(CodecError::Unsupported { format: Format::Heif, reason }) if reason.contains("isn't included in this build")),
            "{r:?}"
        );
        assert!(!crate::caps(F).read);
    }
}
