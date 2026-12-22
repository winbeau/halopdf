//! Viewer parser policy and error mapping; independent from a generic importer's defaults.

use std::sync::Arc;

use craft_pdf::syntax::{DecryptionError, LoadPdfError, Pdf};

use crate::OpenError;

fn open_options() -> craft_pdf::OpenOptions {
    // The existing viewer accepts an already-loaded input without a fixed byte cap.
    // File/link entry points keep their own policies; stream decoding remains bounded.
    craft_pdf::OpenOptions { max_input_bytes: usize::MAX, ..Default::default() }
}

pub(crate) fn open(bytes: Arc<Vec<u8>>, password: Option<&str>) -> Result<Pdf, OpenError> {
    craft_pdf::open_with_options(bytes.clone(), password, &open_options()).map_err(|error| match error {
        craft_pdf::OpenError::Load(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
            if password.is_some() {
                OpenError::WrongPassword
            } else {
                OpenError::NeedsPassword
            }
        }
        craft_pdf::OpenError::Load(LoadPdfError::Decryption(other)) => OpenError::Unsupported(format!("encryption not supported: {other:?}")),
        craft_pdf::OpenError::Load(LoadPdfError::Invalid) => OpenError::Invalid(what_is_wrong(&bytes).into()),
        craft_pdf::OpenError::BackendPanic => OpenError::Invalid("the parser crashed".into()),
        other => OpenError::Invalid(other.to_string()),
    })
}

/// Why a file that can't be read as a PDF can't, as far as its bytes tell, for the person who has
/// it: whether it is worth getting again, or is another kind of file.
fn what_is_wrong(bytes: &[u8]) -> &'static str {
    /// How far into the file a reader looks for the header, and back from its end for the last line.
    const REACH: usize = 1024;
    let has = |part: &[u8], what: &[u8]| part.windows(what.len()).any(|w| w == what);
    let head = bytes.get(..REACH).unwrap_or(bytes);
    let tail = bytes.get(bytes.len().saturating_sub(REACH)..).unwrap_or(bytes);
    if bytes.is_empty() {
        return "it is empty (0 bytes)";
    }
    if bytes.iter().all(|b| *b == 0) {
        return "it holds only zeros, so copying or downloading it went wrong";
    }
    if has(head, b"%PDF-") {
        return if has(tail, b"%%EOF") {
            "it is damaged: no list of its pages was found"
        } else {
            "it ends partway, so it may not have been downloaded or copied in full"
        };
    }
    const KINDS: [(&[u8], &str); 12] = [
        (b"\x89PNG", "it is a PNG picture"),
        (b"\xff\xd8\xff", "it is a JPEG picture"),
        (b"GIF8", "it is a GIF picture"),
        (b"II*\0", "it is a TIFF picture"),
        (b"MM\0*", "it is a TIFF picture"),
        (b"PK\x03\x04", "it is an Office document or a ZIP archive"),
        (b"\xd0\xcf\x11\xe0", "it is an Office document in the older format"),
        (b"{\\rtf", "it is an RTF document"),
        (b"%!PS", "it is a PostScript file"),
        (b"Rar!", "it is a RAR archive"),
        (b"7z\xbc\xaf", "it is a 7z archive"),
        (b"SQLite format 3", "it is a database"),
    ];
    if let Some((_, kind)) = KINDS.iter().find(|(start, _)| bytes.starts_with(start)) {
        return kind;
    }
    let text = head.to_ascii_lowercase();
    if has(&text, b"<html") || has(&text, b"<!doctype html") {
        return "it is a web page, which is what some links give instead of the file";
    }
    "it does not start like a PDF"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that is no PDF, or half of one, is told apart from a damaged one.
    #[test]
    fn a_file_that_cannot_be_opened_is_said_to_be_what_it_is() {
        for (file, told) in [
            (&b""[..], "empty"),
            (&[0; 4096], "zeros"),
            (b"%PDF-1.7\n1 0 obj\n<< /Type /Cata", "ends partway"),
            (b"%PDF-1.7\nnothing\n%%EOF\n", "damaged"),
            (b"\x89PNG\r\n\x1a\n....", "PNG"),
            (b"\xff\xd8\xff\xe0....", "JPEG"),
            (b"PK\x03\x04....", "Office"),
            (b"\xd0\xcf\x11\xe0....", "older"),
            (b"\n<!DOCTYPE HTML><title>Sign in</title>", "web page"),
            (b"Dear all,", "does not start like a PDF"),
        ] {
            let Err(OpenError::Invalid(message)) = open(Arc::new(file.to_vec()), None) else { panic!("{told}: opened") };
            assert!(message.contains(told), "{told}: {message}");
        }
    }

    #[test]
    fn viewer_policy_does_not_inherit_the_small_importer_input_limit() {
        let size = (1usize << 30) + 1;
        assert!(craft_pdf::check_input_size(size).is_err());
        assert!(craft_pdf::check_input_size_with(size, &open_options()).is_ok());
    }
}
