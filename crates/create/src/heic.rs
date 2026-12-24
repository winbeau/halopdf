//! HEIC pictures, as iPhones take them, through the converter macOS comes with (`/usr/bin/sips`). HaloPDF has no decoder of
//! its own for them, so elsewhere they are refused with a reason.

use crate::CreateError;

/// The quality of the JPEG a HEIC picture becomes. HEIC is lossy itself; at this quality the copy looks the same.
#[cfg(target_os = "macos")]
const QUALITY: &str = "95";
/// The largest HEIC file taken, and the largest JPEG taken back.
const MAX_BYTES: usize = 256 << 20;

/// Whether `bytes` are a HEIC or HEIF picture.
pub fn is_heic(bytes: &[u8]) -> bool {
    halopdf_image_codecs::detect(bytes) == Some(halopdf_image_codecs::Format::Heif)
}

/// The HEIC picture `bytes` named `name` as a JPEG, which keeps how the camera was held in its EXIF data.
pub fn heic_to_jpeg(name: &str, bytes: &[u8]) -> Result<Vec<u8>, CreateError> {
    if bytes.len() > MAX_BYTES {
        return Err(CreateError::Image(name.into(), "the HEIC picture is too large".into()));
    }
    convert(name, bytes)
}

#[cfg(not(target_os = "macos"))]
fn convert(name: &str, _: &[u8]) -> Result<Vec<u8>, CreateError> {
    Err(CreateError::Image(name.into(), "HEIC pictures can only be read on a Mac; save it as a JPEG or PNG first".into()))
}

#[cfg(target_os = "macos")]
fn convert(name: &str, bytes: &[u8]) -> Result<Vec<u8>, CreateError> {
    use std::io::Read as _;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let failed = |why: String| CreateError::Image(name.into(), format!("the Mac could not read this HEIC picture ({why})"));
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let folder = std::env::temp_dir().join(format!("halopdf-heic-{}-{stamp}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    // Made new and for this user alone: the picture may be of a seal.
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&folder).map_err(|e| failed(e.to_string()))?;
    let result = (|| {
        let (from, to) = (folder.join("in.heic"), folder.join("out.jpg"));
        std::fs::write(&from, bytes).map_err(|e| failed(e.to_string()))?;
        let mut sips = Command::new("/usr/bin/sips");
        sips.args(["-s", "format", "jpeg", "-s", "formatOptions", QUALITY]).arg(&from).arg("--out").arg(&to);
        let done = sips.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| failed(e.to_string()))?;
        if !done.success() {
            return Err(failed("it is damaged or of an unknown kind".into()));
        }
        let mut jpeg = Vec::new();
        let file = std::fs::File::open(&to).map_err(|e| failed(e.to_string()))?;
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut jpeg).map_err(|e| failed(e.to_string()))?;
        if jpeg.len() > MAX_BYTES || !jpeg.starts_with(&[0xFF, 0xD8]) {
            return Err(failed("the result is no picture".into()));
        }
        Ok(jpeg)
    })();
    let _ = std::fs::remove_dir_all(&folder);
    result
}
