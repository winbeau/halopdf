//! JPEG XL is recognised, and opening one says that it can't be read.

use halopdf_image_codecs::{ASYMMETRIC_EXCEPTIONS, CodecError, Format, caps, decode, detect, from_extension};

#[test]
fn jpeg_xl_is_neither_read_nor_written_and_both_signatures_are_detected() {
    let c = caps(Format::Jxl);
    assert!(!c.write);
    assert!(!c.read);
    assert_eq!(Format::Jxl.mime_type(), "image/jxl");
    assert_eq!(from_extension("image.JXL"), Some(Format::Jxl));
    assert_eq!(detect(&[0xff, 0x0a, 0, 0]), Some(Format::Jxl));
    assert_eq!(detect(b"\0\0\0\x0cJXL \r\n\x87\n"), Some(Format::Jxl));
    assert!(ASYMMETRIC_EXCEPTIONS.iter().any(|(format, reason)| *format == Format::Jxl && !reason.is_empty()));
    let err = decode(&[0xff, 0x0a]);
    assert!(
        matches!(&err, Err(CodecError::Unsupported { format: Format::Jxl, reason }) if reason.contains("isn't included in this build")),
        "{err:?}"
    );
}
