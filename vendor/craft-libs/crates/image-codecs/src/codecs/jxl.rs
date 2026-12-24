//! JPEG XL: recognised, and opening one is an [`CodecError::Unsupported`] error.

use crate::error::CodecError;
use crate::format::Format;
use crate::image::Image;

pub(crate) const NOT_IN_BUILD: &str = "JPEG XL support isn't included in this build";

pub(crate) fn decode(_bytes: &[u8], _limits: &crate::options::Limits) -> Result<Image, CodecError> {
    Err(CodecError::unsupported(Format::Jxl, NOT_IN_BUILD))
}
