//! App-managed colour for printing (Acrobat's Color Handling ▸ "app manages colours"): printed
//! pages, rendered in sRGB, are converted into the printer's ICC profile with a rendering intent
//! and optional black point compensation before the driver sees them. The default leaves colour
//! to the printer, as before.
//!
//! The pages go as converted pictures, so the driver's own colour management should be off for
//! the job; otherwise the printer converts them a second time.

use std::path::Path;
use std::sync::Arc;

pub use halopdf_cms::Intent;
use halopdf_cms::{Builtin, ColorSpace, Profile, TransformOptions};

/// The largest profile read from disk. Printer profiles with large tables are a few megabytes.
pub const MAX_PROFILE_BYTES: u64 = 32 << 20;

/// An ICC profile pages can be printed into: an RGB or grey profile that can be a destination.
#[derive(Clone, Debug, PartialEq)]
pub struct PrinterProfile {
    profile: Arc<Profile>,
    name: String,
}

impl PrinterProfile {
    /// `bytes` as a printer profile. Refused when they are not an ICC profile, when it has no
    /// path from the PCS to the device, or when its device space is neither RGB nor grey (the
    /// pictures a print carries are RGB).
    pub fn from_bytes(bytes: &[u8]) -> Result<PrinterProfile, String> {
        let profile = Profile::parse(bytes).map_err(|e| format!("not a usable ICC profile: {e}"))?;
        if !matches!(profile.color_space, ColorSpace::Rgb | ColorSpace::Gray) {
            return Err(format!("a {:?} profile can't be printed into: choose an RGB or grey printer profile", profile.color_space));
        }
        if !profile.can_be_destination() {
            return Err("the profile only describes a source: it has no table to convert colours into it".into());
        }
        let name = profile.description.trim().to_string();
        Ok(PrinterProfile { profile: Arc::new(profile), name })
    }

    /// The profile in the file at `path`, at most [`MAX_PROFILE_BYTES`] long. Anything but a
    /// regular file (links followed) is refused before it is opened: opening a FIFO or a device
    /// can wait forever.
    pub fn read(path: &Path) -> Result<PrinterProfile, String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let meta = std::fs::metadata(path).map_err(|e| at(e.to_string()))?;
        if !meta.is_file() {
            return Err(at("not a regular file".into()));
        }
        if meta.len() > MAX_PROFILE_BYTES {
            return Err(at(too_large()));
        }
        let file = std::fs::File::open(path).map_err(|e| at(e.to_string()))?;
        let bytes = read_limited(file, MAX_PROFILE_BYTES).map_err(at)?;
        PrinterProfile::from_bytes(&bytes).map_err(at)
    }

    /// The profile's description (its `desc` tag), possibly empty.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The ICC bytes, as read.
    pub fn bytes(&self) -> Arc<Vec<u8>> {
        self.profile.to_bytes()
    }

    /// Whether the printer's device space is grey.
    pub fn is_gray(&self) -> bool {
        self.profile.color_space == ColorSpace::Gray
    }
}

/// At most `limit` bytes of `source`: a file that grew after it was measured is refused, not read
/// whole.
fn read_limited(source: impl std::io::Read, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    source.take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

fn too_large() -> String {
    format!("larger than an ICC profile can be here ({} MB)", MAX_PROFILE_BYTES >> 20)
}

/// App-managed colour: the profile the pages are converted into, how, and whether black point
/// compensation maps the darkest sRGB black onto the printer's darkest black.
#[derive(Clone, Debug, PartialEq)]
pub struct ManagedColour {
    pub profile: PrinterProfile,
    pub intent: Intent,
    pub black_point: bool,
}

impl ManagedColour {
    /// Converts opaque sRGB pixels (RGBA, alpha ignored and kept) into the printer profile in
    /// place. A grey profile's value is written to all three channels.
    pub fn convert(&self, rgba: &mut [u8]) -> Result<(), String> {
        let opts = TransformOptions { intent: self.intent, bpc: self.black_point, ..TransformOptions::default() };
        let t = halopdf_cms::cached(Builtin::Srgb.profile(), &self.profile.profile, opts)
            .map_err(|e| format!("can't convert into the printer profile: {e}"))?;
        let source = rgba.to_vec();
        if self.profile.is_gray() {
            let mut grey = vec![0u8; source.len() / 4];
            t.convert_u8(&source, 4, &mut grey, 1, false).map_err(|e| format!("can't convert into the printer profile: {e}"))?;
            for (px, g) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(grey) {
                px[..3].fill(g);
            }
            Ok(())
        } else {
            t.convert_u8(&source, 4, rgba, 4, true).map_err(|e| format!("can't convert into the printer profile: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halopdf_cms::Curve;

    /// A source longer than the limit is refused after reading one byte past it, not read whole.
    #[test]
    fn a_profile_read_stops_one_byte_past_the_limit() {
        let source = [7u8; 100];
        assert_eq!(read_limited(&source[..], 100).map(|b| b.len()), Ok(100));
        let mut rest = &source[..];
        assert!(read_limited(&mut rest, 10).is_err());
        assert_eq!(rest.len(), 89, "read the limit and one byte more");
    }

    /// A FIFO named like a profile is not opened: opening it for reading would wait for a writer that never comes.
    #[cfg(unix)]
    #[test]
    fn a_fifo_named_like_a_profile_is_skipped() {
        let dir = std::env::temp_dir().join(format!("halopdf-print-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("printer.icc");
        let _ = std::fs::remove_file(&fifo);
        let made = std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success());
        if !made {
            eprintln!("mkfifo is unavailable; skipped");
            return;
        }
        // On a thread, so that a read which blocks fails the test instead of hanging it.
        let (tx, rx) = std::sync::mpsc::channel();
        let path = fifo.clone();
        std::thread::spawn(move || {
            let _ = tx.send(PrinterProfile::read(&path).err());
        });
        let outcome = rx.recv_timeout(std::time::Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&dir);
        let refused = outcome.expect("reading the FIFO blocked");
        assert!(refused.is_some_and(|e| e.contains("not a regular file")), "the FIFO was refused before it was opened");
    }

    /// A grey printer profile whose darkest black is a light charcoal (8% luminance, L* 34):
    /// what a matte paper or a worn toner gives. Synthetic, from the built-in sGray.
    fn lifted_black_grey() -> Vec<u8> {
        let mut p = Builtin::SGray.profile().clone();
        p.gray_trc = Some(Curve::Table((0..=255).map(|i| 0.08 + 0.92 * (i as f32 / 255.0)).collect()));
        p.black_point = None;
        p.description = "Lifted black grey".into();
        p.with_encoded_bytes().to_bytes().to_vec()
    }

    fn convert(profile: &[u8], bpc: bool, rgba: &[u8]) -> Vec<u8> {
        let colour = ManagedColour { profile: PrinterProfile::from_bytes(profile).unwrap(), intent: Intent::RelativeColorimetric, black_point: bpc };
        let mut out = rgba.to_vec();
        colour.convert(&mut out).unwrap();
        out
    }

    /// Dark sRGB greys below the printer's black: without compensation they all clip to its
    /// black; with it they stay apart and in order (test the shadows, not only mid grey).
    #[test]
    fn black_point_compensation_keeps_dark_shadows_apart() {
        let profile = lifted_black_grey();
        let darks = [20u8, 40, 60].iter().flat_map(|&v| [v, v, v, 255]).collect::<Vec<u8>>();
        let clipped = convert(&profile, false, &darks);
        assert_eq!((clipped[0], clipped[4], clipped[8]), (0, 0, 0), "{clipped:?}");
        let kept = convert(&profile, true, &darks);
        assert!(kept[0] < kept[4] && kept[4] < kept[8], "{kept:?}");
        assert!(kept.as_chunks::<4>().0.iter().all(|&[r, g, b, a]| r == g && g == b && a == 255), "grey written to R, G and B: {kept:?}");
    }

    /// An RGB printer profile changes the values (sRGB's green is not the profile's green) and
    /// keeps alpha.
    #[test]
    fn rgb_profiles_convert_the_values_and_keep_alpha() {
        let wide = Builtin::AdobeRgbCompat.profile().to_bytes().to_vec();
        let out = convert(&wide, true, &[0, 255, 0, 128, 255, 255, 255, 255]);
        assert!(out[0] > 100 && out[1] > 240 && out[2] > 20, "sRGB green inside a wider gamut: {out:?}");
        assert_eq!(out[3], 128);
        assert!(out[4..7].iter().all(|&v| v >= 254), "white stays white: {out:?}");
        let same = convert(&Builtin::Srgb.profile().to_bytes(), true, &[10, 120, 230, 255]);
        assert!(same.iter().zip([10u8, 120, 230, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "sRGB into sRGB: {same:?}");
    }

    #[test]
    fn cmyk_and_other_bytes_are_refused() {
        let cmyk = Builtin::CoatedCmyk.profile().to_bytes();
        assert!(PrinterProfile::from_bytes(&cmyk).is_err_and(|e| e.contains("RGB or grey")));
        assert!(PrinterProfile::from_bytes(b"not a profile").is_err());
        assert!(PrinterProfile::from_bytes(&[]).is_err());
    }
}
