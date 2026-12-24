//! The crate's own flat raster image type.
//!
//! Samples are stored interleaved (`RGBARGBA…`), row-major, top-to-bottom,
//! in **native endianness**. Integer samples are unsigned and normalized to
//! `[0, max]`; float samples are nominally `[0, 1]` but may exceed it (HDR).

use std::fmt;

use crate::error::CodecError;
use crate::format::Format;
use crate::options::Limits;
use half::f16;

/// Channel layout of an [`Image`]. Alpha, when present, is always the last
/// channel and is *straight* (not premultiplied).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelLayout {
    Gray,
    GrayA,
    Rgb,
    Rgba,
    /// Ink amounts, `0 = no ink`, `max = full ink` (not Adobe-inverted).
    Cmyk,
    CmykA,
    /// CIE L*a*b* (D50), as PhotoCraft's Lab documents hold it: L* 0..100 as 0..1, a* and b*
    /// −128..127 as `(v + 128) / 255` (Photoshop's unsigned encoding).
    Lab,
    LabA,
}

impl ChannelLayout {
    pub const ALL: [ChannelLayout; 8] = [
        ChannelLayout::Gray,
        ChannelLayout::GrayA,
        ChannelLayout::Rgb,
        ChannelLayout::Rgba,
        ChannelLayout::Cmyk,
        ChannelLayout::CmykA,
        ChannelLayout::Lab,
        ChannelLayout::LabA,
    ];

    /// Total number of channels including alpha.
    pub const fn channels(self) -> usize {
        match self {
            ChannelLayout::Gray => 1,
            ChannelLayout::GrayA => 2,
            ChannelLayout::Rgb | ChannelLayout::Lab => 3,
            ChannelLayout::Rgba | ChannelLayout::Cmyk | ChannelLayout::LabA => 4,
            ChannelLayout::CmykA => 5,
        }
    }

    /// Number of colour (non-alpha) channels.
    pub const fn color_channels(self) -> usize {
        self.channels() - self.has_alpha() as usize
    }

    pub const fn has_alpha(self) -> bool {
        matches!(self, ChannelLayout::GrayA | ChannelLayout::Rgba | ChannelLayout::CmykA | ChannelLayout::LabA)
    }

    pub const fn is_gray(self) -> bool {
        matches!(self, ChannelLayout::Gray | ChannelLayout::GrayA)
    }

    pub const fn is_rgb(self) -> bool {
        matches!(self, ChannelLayout::Rgb | ChannelLayout::Rgba)
    }

    pub const fn is_cmyk(self) -> bool {
        matches!(self, ChannelLayout::Cmyk | ChannelLayout::CmykA)
    }

    pub const fn is_lab(self) -> bool {
        matches!(self, ChannelLayout::Lab | ChannelLayout::LabA)
    }

    /// The same colour model with alpha added.
    pub const fn with_alpha(self) -> Self {
        match self {
            ChannelLayout::Gray | ChannelLayout::GrayA => ChannelLayout::GrayA,
            ChannelLayout::Rgb | ChannelLayout::Rgba => ChannelLayout::Rgba,
            ChannelLayout::Cmyk | ChannelLayout::CmykA => ChannelLayout::CmykA,
            ChannelLayout::Lab | ChannelLayout::LabA => ChannelLayout::LabA,
        }
    }

    /// The same colour model without alpha.
    pub const fn without_alpha(self) -> Self {
        match self {
            ChannelLayout::Gray | ChannelLayout::GrayA => ChannelLayout::Gray,
            ChannelLayout::Rgb | ChannelLayout::Rgba => ChannelLayout::Rgb,
            ChannelLayout::Cmyk | ChannelLayout::CmykA => ChannelLayout::Cmyk,
            ChannelLayout::Lab | ChannelLayout::LabA => ChannelLayout::Lab,
        }
    }

    /// `true` if both layouts share a colour model (ignoring alpha).
    pub const fn same_model(self, other: Self) -> bool {
        (self.is_gray() && other.is_gray())
            || (self.is_rgb() && other.is_rgb())
            || (self.is_cmyk() && other.is_cmyk())
            || (self.is_lab() && other.is_lab())
    }
}

/// Storage type of one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SampleType {
    U8,
    U16,
    /// IEEE 754 half float, stored as its 16 bit pattern.
    F16,
    F32,
}

impl SampleType {
    pub const ALL: [SampleType; 4] = [SampleType::U8, SampleType::U16, SampleType::F16, SampleType::F32];

    pub const fn bytes(self) -> usize {
        match self {
            SampleType::U8 => 1,
            SampleType::U16 | SampleType::F16 => 2,
            SampleType::F32 => 4,
        }
    }

    pub const fn is_float(self) -> bool {
        matches!(self, SampleType::F16 | SampleType::F32)
    }
}

/// Basic, format-independent metadata.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    /// Raw EXIF payload in TIFF structure (starting with `II*\0`/`MM\0*`),
    /// **without** the JPEG `Exif\0\0` prefix.
    pub exif: Option<Vec<u8>>,
    /// XMP packet as UTF-8.
    pub xmp: Option<String>,
    /// Horizontal and vertical resolution in dots per inch.
    pub dpi: Option<(f32, f32)>,
    /// Free-form key/value text (PNG tEXt/iTXt, TIFF ASCII tags).
    pub text: Vec<(String, String)>,
    /// HDR content light levels carried by formats such as PNG `cLLI`, in units of
    /// 0.0001 cd/m² per value. A zero value means that level is unknown.
    pub content_light_level: Option<crate::cicp::ContentLightLevel>,
    /// Photoshop image resources (`8BIM` resource blocks): TIFF tag 34377. Kept opaque here;
    /// `photocraft-io` reads and writes them through `photocraft-psd`.
    pub photoshop_resources: Option<Vec<u8>>,
    /// Photoshop layer data (TIFF tag 37724 `ImageSourceData`): a layered TIFF's layers. Kept
    /// opaque here; `photocraft-io` reads and writes it through `photocraft-psd`.
    pub photoshop_layers: Option<Vec<u8>>,
    /// Samples per pixel beyond the colour channels and the one alpha sample. TIFF extra
    /// samples (spot colours, extra alpha channels) the pixel layout does not hold. Each entry
    /// is one sample per pixel, native endian, in the image's [`SampleType`], row-major.
    pub extra_samples: Vec<ExtraSample>,
}

/// How many extra TIFF samples an encoded file may carry. Decoders keep at most this many.
/// Sixteen covers a UV-DTF stack (white, varnish, gloss, primer, and further spots) without
/// approaching the PSD 56-channel limit.
pub const MAX_EXTRA_SAMPLES: usize = 16;

/// One TIFF extra sample (a spot channel or an alpha channel that is not the image alpha).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraSample {
    /// TIFF ExtraSamples value: 0 unspecified, 1 associated alpha, 2 unassociated alpha.
    pub kind: u16,
    /// One sample per pixel, native endian, same sample type as the image.
    pub data: Vec<u8>,
}

/// Something a decoder noticed about the file that the decoded pixels don't show: the file
/// held more than was decoded, or less than it should.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeWarning {
    /// Only the first frame of an animation was decoded; `total` counts every frame when known.
    MoreFrames { total: Option<u32> },
    /// Only the first page of a multi-page file was decoded; `total` counts every page when known.
    MorePages { total: Option<u32> },
    /// The image data ends early (truncated or damaged file); the decoder filled in the rest
    /// (a baseline JPEG's missing rows come out grey).
    Truncated { format: Format },
    /// The file's `count` extra samples (spot or extra alpha channels) did not fit the allocation
    /// limit next to the image, so only the image was decoded.
    ExtraSamplesDropped { format: Format, count: u32 },
    /// The file has `count` extra samples past the first [`MAX_EXTRA_SAMPLES`], which are all a
    /// decoder keeps; those past the cap were not imported.
    ExtraSamplesOverLimit { format: Format, count: u32 },
}

impl fmt::Display for DecodeWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeWarning::MoreFrames { total: Some(n) } => write!(f, "only the first of {n} frames was imported"),
            DecodeWarning::MoreFrames { total: None } => write!(f, "only the first frame of the animation was imported"),
            DecodeWarning::MorePages { total: Some(n) } => write!(f, "only the first of {n} pages was imported"),
            DecodeWarning::MorePages { total: None } => write!(f, "only the first page of the file was imported"),
            DecodeWarning::Truncated { format } => {
                write!(f, "{} data ends early (the file is truncated or damaged); part of the image is missing", format.name())
            }
            DecodeWarning::ExtraSamplesDropped { format, count } => write!(
                f,
                "{count} extra {} file channel{} (spot or alpha) did not fit in memory and {} not imported",
                format.name(),
                if *count == 1 { "" } else { "s" },
                if *count == 1 { "was" } else { "were" }
            ),
            DecodeWarning::ExtraSamplesOverLimit { format, count } => write!(
                f,
                "{count} extra {} file channel{} (spot or alpha) past the first {MAX_EXTRA_SAMPLES} {} not imported",
                format.name(),
                if *count == 1 { "" } else { "s" },
                if *count == 1 { "was" } else { "were" }
            ),
        }
    }
}

/// A single flat raster image.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    width: u32,
    height: u32,
    layout: ChannelLayout,
    sample: SampleType,
    data: Vec<u8>,
    /// Embedded ICC profile (must describe `layout`'s colour model).
    pub icc: Option<Vec<u8>>,
    /// The file's CICP colour description (a HEIF `nclx`), when it has one. Only an image whose
    /// `icc` is `None` relies on it.
    pub cicp: Option<crate::cicp::Cicp>,
    pub meta: Metadata,
    /// What the decoder noticed about the file: empty for a complete, single image and for
    /// images built in memory. Encoders ignore it.
    pub warnings: Vec<DecodeWarning>,
}

fn byte_len(width: u32, height: u32, layout: ChannelLayout, sample: SampleType) -> Option<usize> {
    (width as usize).checked_mul(height as usize)?.checked_mul(layout.channels())?.checked_mul(sample.bytes())
}

impl Image {
    /// A zero-filled image, or an error if the byte size overflows `usize`.
    pub fn new(width: u32, height: u32, layout: ChannelLayout, sample: SampleType) -> Result<Self, CodecError> {
        let len = byte_len(width, height, layout, sample).ok_or_else(|| CodecError::InvalidImage("image size overflows usize".into()))?;
        Ok(Image { width, height, layout, sample, data: vec![0; len], icc: None, cicp: None, meta: Metadata::default(), warnings: Vec::new() })
    }

    /// Wrap raw interleaved, native-endian bytes.
    pub fn from_raw(width: u32, height: u32, layout: ChannelLayout, sample: SampleType, data: Vec<u8>) -> Result<Self, CodecError> {
        let expected = byte_len(width, height, layout, sample).ok_or_else(|| CodecError::InvalidImage("image size overflows usize".into()))?;
        if data.len() != expected {
            return Err(CodecError::InvalidImage(format!(
                "buffer has {} bytes, expected {expected} for {width}x{height} {layout:?} {sample:?}",
                data.len()
            )));
        }
        Ok(Image { width, height, layout, sample, data, icc: None, cicp: None, meta: Metadata::default(), warnings: Vec::new() })
    }

    pub fn from_u8(width: u32, height: u32, layout: ChannelLayout, data: Vec<u8>) -> Result<Self, CodecError> {
        Self::from_raw(width, height, layout, SampleType::U8, data)
    }

    pub fn from_u16(width: u32, height: u32, layout: ChannelLayout, data: &[u16]) -> Result<Self, CodecError> {
        let bytes = data.iter().flat_map(|v| v.to_ne_bytes()).collect();
        Self::from_raw(width, height, layout, SampleType::U16, bytes)
    }

    pub fn from_f16(width: u32, height: u32, layout: ChannelLayout, data: &[f16]) -> Result<Self, CodecError> {
        let bytes = data.iter().flat_map(|v| v.to_bits().to_ne_bytes()).collect();
        Self::from_raw(width, height, layout, SampleType::F16, bytes)
    }

    pub fn from_f32(width: u32, height: u32, layout: ChannelLayout, data: &[f32]) -> Result<Self, CodecError> {
        let bytes = data.iter().flat_map(|v| v.to_ne_bytes()).collect();
        Self::from_raw(width, height, layout, SampleType::F32, bytes)
    }

    /// Build an image from normalized f32 samples (`[0,1]` for integer
    /// targets; values are clamped and rounded when quantizing).
    pub fn from_normalized(width: u32, height: u32, layout: ChannelLayout, sample: SampleType, values: &[f32]) -> Result<Self, CodecError> {
        let data = quantize(values, sample);
        Self::from_raw(width, height, layout, sample, data)
    }

    pub fn with_icc(mut self, icc: Option<Vec<u8>>) -> Self {
        self.icc = icc;
        self
    }

    pub fn with_meta(mut self, meta: Metadata) -> Self {
        self.meta = meta;
        self
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn layout(&self) -> ChannelLayout {
        self.layout
    }
    pub fn sample_type(&self) -> SampleType {
        self.sample
    }
    pub fn pixel_count(&self) -> usize {
        self.width as usize * self.height as usize
    }
    /// Number of samples (pixels × channels).
    pub fn sample_count(&self) -> usize {
        self.pixel_count() * self.layout.channels()
    }
    /// Raw interleaved native-endian bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }
    pub fn into_data(self) -> Vec<u8> {
        self.data
    }

    /// Borrow samples as `u8` (only when the sample type is `U8`).
    pub fn as_u8(&self) -> Option<&[u8]> {
        (self.sample == SampleType::U8).then_some(&self.data[..])
    }

    /// Copy samples out as `u16` (only when the sample type is `U16`).
    pub fn to_u16_samples(&self) -> Option<Vec<u16>> {
        (self.sample == SampleType::U16).then(|| self.data.as_chunks::<2>().0.iter().map(|c| u16::from_ne_bytes([c[0], c[1]])).collect())
    }

    /// Copy samples out as `f16` (only when the sample type is `F16`).
    pub fn to_f16_samples(&self) -> Option<Vec<f16>> {
        (self.sample == SampleType::F16)
            .then(|| self.data.as_chunks::<2>().0.iter().map(|c| f16::from_bits(u16::from_ne_bytes([c[0], c[1]]))).collect())
    }

    /// Copy samples out as `f32` (only when the sample type is `F32`).
    pub fn to_f32_samples(&self) -> Option<Vec<f32>> {
        (self.sample == SampleType::F32).then(|| self.data.as_chunks::<4>().0.iter().map(|c| f32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect())
    }

    /// Sample `index` (in samples, not bytes) as a normalized f32.
    pub fn sample_normalized(&self, index: usize) -> f32 {
        read_normalized(&self.data, self.sample, index)
    }

    /// Normalized f32 of channel `c` at pixel `(x, y)`.
    pub fn get(&self, x: u32, y: u32, c: usize) -> f32 {
        let idx = (y as usize * self.width as usize + x as usize) * self.layout.channels() + c;
        self.sample_normalized(idx)
    }

    /// All samples as normalized f32 (integers mapped to `[0,1]`).
    pub fn to_normalized(&self) -> Vec<f32> {
        to_normalized(&self.data, self.sample)
    }

    /// `true` when the image has alpha and at least one pixel is not fully
    /// opaque.
    pub fn has_translucency(&self) -> bool {
        if !self.layout.has_alpha() {
            return false;
        }
        let ch = self.layout.channels();
        (0..self.pixel_count()).any(|p| self.sample_normalized(p * ch + ch - 1) < 1.0)
    }

    /// `true` when this is a float image with any sample outside `[0, 1]`
    /// (or NaN).
    pub fn has_out_of_range(&self) -> bool {
        if !self.sample.is_float() {
            return false;
        }
        (0..self.sample_count()).any(|i| {
            let v = self.sample_normalized(i);
            !(0.0..=1.0).contains(&v)
        })
    }

    /// Convert to another layout and/or sample type. The ICC profile is kept
    /// only if the colour model is unchanged (an RGB profile on CMYK data
    /// would be wrong). Metadata is kept.
    pub fn convert(&self, layout: ChannelLayout, sample: SampleType) -> Image {
        if layout == self.layout && sample == self.sample {
            return self.clone();
        }
        let data = convert_data(&self.data, self.layout, self.sample, layout, sample);
        let mut meta = self.meta.clone();
        if sample != self.sample {
            // Extra samples are stored in the image's sample type, so they convert with it. A
            // plane of the wrong size is left as it is: importers drop it with a warning.
            let plane_len = (self.width as usize).saturating_mul(self.height as usize).saturating_mul(self.sample.bytes());
            for e in meta.extra_samples.iter_mut().filter(|e| e.data.len() == plane_len) {
                if let Ok(plane) = Image::from_raw(self.width, self.height, ChannelLayout::Gray, self.sample, std::mem::take(&mut e.data)) {
                    e.data = plane.convert(ChannelLayout::Gray, sample).data;
                }
            }
        }
        Image {
            width: self.width,
            height: self.height,
            layout,
            sample,
            data,
            icc: if layout.same_model(self.layout) { self.icc.clone() } else { None },
            cicp: if layout.same_model(self.layout) { self.cicp } else { None },
            meta,
            warnings: self.warnings.clone(),
        }
    }

    /// [`Image::convert`], borrowing `self` when it already has that layout and sample type
    /// (encoders use it so a full-size image isn't copied for nothing).
    pub fn converted(&self, layout: ChannelLayout, sample: SampleType) -> std::borrow::Cow<'_, Image> {
        if layout == self.layout && sample == self.sample {
            std::borrow::Cow::Borrowed(self)
        } else {
            std::borrow::Cow::Owned(self.convert(layout, sample))
        }
    }

    /// Interleaved RGBA, 8 bits per sample.
    pub fn to_rgba8(&self) -> Vec<u8> {
        self.convert(ChannelLayout::Rgba, SampleType::U8).data
    }

    /// Interleaved RGBA, 16 bits per sample.
    pub fn to_rgba16(&self) -> Vec<u16> {
        self.convert(ChannelLayout::Rgba, SampleType::U16).to_u16_samples().unwrap_or_default()
    }

    /// Interleaved RGBA as f32 (integer inputs normalized to `[0,1]`), with the same values as
    /// [`Image::convert`] to RGBA F32. The output buffer is checked against `limits` (dimensions,
    /// pixel count and `max_alloc`) and reserved before any pixel is converted, and the pixels are
    /// written straight into it. A size over the limits, or a reservation the allocator refuses,
    /// returns [`CodecError::LimitExceeded`]. An image with no pixels gives an empty vector.
    pub fn to_rgba_f32(&self, limits: &Limits) -> Result<Vec<f32>, CodecError> {
        if self.width == 0 || self.height == 0 {
            return Ok(Vec::new());
        }
        limits.check(self.width, self.height, ChannelLayout::Rgba, SampleType::F32)?;
        let len = self
            .pixel_count()
            .checked_mul(ChannelLayout::Rgba.channels())
            .ok_or_else(|| CodecError::LimitExceeded("RGBA f32 size overflows usize".into()))?;
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|e| CodecError::LimitExceeded(format!("cannot reserve {len} f32 samples for RGBA: {e}")))?;
        let fc = self.layout.channels();
        let mut px = [0.0f32; 5];
        for p in 0..self.pixel_count() {
            for (c, v) in px[..fc].iter_mut().enumerate() {
                *v = read_normalized(&self.data, self.sample, p * fc + c);
            }
            convert_pixel(&px[..fc], self.layout, ChannelLayout::Rgba, &mut out);
        }
        Ok(out)
    }
}

/// The samples of `data` (`from` layout and sample type) in the `layout` and `sample` type: the
/// arithmetic of [`Image::convert`], on borrowed bytes.
fn convert_data(data: &[u8], from: ChannelLayout, from_sample: SampleType, layout: ChannelLayout, sample: SampleType) -> Vec<u8> {
    if layout == from && sample == from_sample {
        data.to_vec()
    } else if sample == from_sample && !from.has_alpha() && layout == from.with_alpha() {
        // Fast path (opening any opaque file): copy the samples, append an opaque alpha.
        let bps = sample.bytes();
        let src = from.channels() * bps;
        let one: Vec<u8> = match sample {
            SampleType::U8 => vec![u8::MAX],
            SampleType::U16 => u16::MAX.to_ne_bytes().to_vec(),
            SampleType::F16 => f16::ONE.to_bits().to_ne_bytes().to_vec(),
            SampleType::F32 => 1.0f32.to_ne_bytes().to_vec(),
        };
        let mut out = Vec::with_capacity(data.len() / src * (src + bps));
        for px in data.chunks_exact(src) {
            out.extend_from_slice(px);
            out.extend_from_slice(&one);
        }
        out
    } else if let Some(fast) = convert_int_direct(data, from, from_sample, layout, sample) {
        fast
    } else if layout == from {
        quantize(&to_normalized(data, from_sample), sample)
    } else {
        let src = to_normalized(data, from_sample);
        let values = convert_layout(&src, from, layout);
        quantize(&values, sample)
    }
}

/// Integer fast path of [`Image::convert`] for U8/U16 sources and targets whose result is
/// a pure channel copy: same colour model (alpha added as opaque, or dropped) or gray to
/// RGB. Bit-identical to the generic f32 route (see the equivalence tests) but without
/// the two intermediate f32 buffers. Returns `None` for everything else.
fn convert_int_direct(data: &[u8], from: ChannelLayout, from_sample: SampleType, layout: ChannelLayout, sample: SampleType) -> Option<Vec<u8>> {
    let int = |s: SampleType| matches!(s, SampleType::U8 | SampleType::U16);
    if !int(from_sample) || !int(sample) {
        return None;
    }
    let gray_to_rgb = from.is_gray() && layout.is_rgb();
    if !gray_to_rgb && !layout.same_model(from) {
        return None;
    }
    let one: &[u8] = match sample {
        SampleType::U8 => &[u8::MAX],
        _ => &u16::MAX.to_ne_bytes(),
    };
    let (fc, tc) = (from.channels(), layout.channels());
    let (sb, db) = (from_sample.bytes(), sample.bytes());
    let (src_color, dst_color) = (from.color_channels(), layout.color_channels());
    let n = data.len() / (fc * sb);
    let mut out = Vec::with_capacity(n.checked_mul(tc)?.checked_mul(db)?);
    macro_rules! run {
        ($conv:expr) => {{
            let conv = $conv;
            for px in data.chunks_exact(fc * sb) {
                for j in 0..dst_color {
                    let c = if src_color == 1 { 0 } else { j };
                    conv(&px[c * sb..(c + 1) * sb], &mut out);
                }
                if layout.has_alpha() {
                    if from.has_alpha() {
                        conv(&px[src_color * sb..(src_color + 1) * sb], &mut out);
                    } else {
                        out.extend_from_slice(one);
                    }
                }
            }
        }};
    }
    match (from_sample, sample) {
        (SampleType::U8, SampleType::U8) => run!(|s: &[u8], o: &mut Vec<u8>| o.push(s[0])),
        (SampleType::U16, SampleType::U16) => run!(|s: &[u8], o: &mut Vec<u8>| o.extend_from_slice(s)),
        (SampleType::U8, SampleType::U16) => run!(|s: &[u8], o: &mut Vec<u8>| o.extend_from_slice(&(u16::from(s[0]) * 257).to_ne_bytes())),
        _ => run!(|s: &[u8], o: &mut Vec<u8>| o.push(((u32::from(u16::from_ne_bytes([s[0], s[1]])) + 128) / 257) as u8)),
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Sample conversion helpers
// ---------------------------------------------------------------------------

#[inline]
pub(crate) fn read_normalized(data: &[u8], sample: SampleType, i: usize) -> f32 {
    match sample {
        SampleType::U8 => data[i] as f32 / 255.0,
        SampleType::U16 => u16::from_ne_bytes([data[2 * i], data[2 * i + 1]]) as f32 / 65535.0,
        SampleType::F16 => f16::from_bits(u16::from_ne_bytes([data[2 * i], data[2 * i + 1]])).to_f32(),
        SampleType::F32 => f32::from_ne_bytes([data[4 * i], data[4 * i + 1], data[4 * i + 2], data[4 * i + 3]]),
    }
}

pub(crate) fn to_normalized(data: &[u8], sample: SampleType) -> Vec<f32> {
    match sample {
        SampleType::U8 => data.iter().map(|&v| v as f32 / 255.0).collect(),
        SampleType::U16 => data.as_chunks::<2>().0.iter().map(|c| u16::from_ne_bytes([c[0], c[1]]) as f32 / 65535.0).collect(),
        SampleType::F16 => data.as_chunks::<2>().0.iter().map(|c| f16::from_bits(u16::from_ne_bytes([c[0], c[1]])).to_f32()).collect(),
        SampleType::F32 => data.as_chunks::<4>().0.iter().map(|c| f32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect(),
    }
}

#[inline]
fn clamp01(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

pub(crate) fn quantize(values: &[f32], sample: SampleType) -> Vec<u8> {
    match sample {
        SampleType::U8 => values.iter().map(|&v| (clamp01(v) * 255.0).round() as u8).collect(),
        SampleType::U16 => values.iter().flat_map(|&v| ((clamp01(v) * 65535.0).round() as u16).to_ne_bytes()).collect(),
        SampleType::F16 => values.iter().flat_map(|&v| f16::from_f32(v).to_bits().to_ne_bytes()).collect(),
        SampleType::F32 => values.iter().flat_map(|&v| v.to_ne_bytes()).collect(),
    }
}

/// Rec. 709 luma weights applied to encoded values.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn cmyk_to_rgb(c: f32, m: f32, y: f32, k: f32) -> [f32; 3] {
    [(1.0 - c) * (1.0 - k), (1.0 - m) * (1.0 - k), (1.0 - y) * (1.0 - k)]
}

fn rgb_to_cmyk(r: f32, g: f32, b: f32) -> [f32; 4] {
    let k = 1.0 - r.max(g).max(b);
    if k >= 1.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let d = 1.0 - k;
    [(1.0 - r - k) / d, (1.0 - g - k) / d, (1.0 - b - k) / d, k]
}

/// Convert normalized interleaved samples between layouts. Naive
/// (non-colour-managed) formulas; colour-managed conversion belongs in
/// `photocraft-color`.
pub(crate) fn convert_layout(src: &[f32], from: ChannelLayout, to: ChannelLayout) -> Vec<f32> {
    if from == to {
        return src.to_vec();
    }
    let fc = from.channels();
    let tc = to.channels();
    let n = src.len() / fc;
    let mut out = Vec::with_capacity(n * tc);
    for px in src.chunks_exact(fc) {
        convert_pixel(px, from, to, &mut out);
    }
    out
}

/// One pixel of [`convert_layout`]: the normalized samples `px` (`from` layout) appended to `out`
/// in the `to` layout.
fn convert_pixel(px: &[f32], from: ChannelLayout, to: ChannelLayout, out: &mut Vec<f32>) {
    let alpha = if from.has_alpha() { px[from.channels() - 1] } else { 1.0 };
    let color = &px[..from.color_channels()];
    if from.same_model(to) {
        out.extend_from_slice(color);
    } else {
        let rgb = match from {
            ChannelLayout::Gray | ChannelLayout::GrayA => [color[0]; 3],
            ChannelLayout::Rgb | ChannelLayout::Rgba => [color[0], color[1], color[2]],
            ChannelLayout::Cmyk | ChannelLayout::CmykA => cmyk_to_rgb(color[0], color[1], color[2], color[3]),
            ChannelLayout::Lab | ChannelLayout::LabA => crate::lab::lab_to_srgb([color[0], color[1], color[2]]),
        };
        match to {
            ChannelLayout::Gray | ChannelLayout::GrayA => {
                out.push(rgb[0] * LUMA[0] + rgb[1] * LUMA[1] + rgb[2] * LUMA[2]);
            }
            ChannelLayout::Rgb | ChannelLayout::Rgba => out.extend_from_slice(&rgb),
            ChannelLayout::Cmyk | ChannelLayout::CmykA => out.extend_from_slice(&rgb_to_cmyk(rgb[0], rgb[1], rgb[2])),
            ChannelLayout::Lab | ChannelLayout::LabA => out.extend_from_slice(&crate::lab::srgb_to_lab(rgb)),
        }
    }
    if to.has_alpha() {
        out.push(alpha);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn adding_alpha_fast_path_matches_the_general_conversion() {
        for sample in SampleType::ALL {
            for layout in [ChannelLayout::Gray, ChannelLayout::Rgb, ChannelLayout::Cmyk] {
                let n = 7 * 3 * layout.channels();
                let vals: Vec<f32> = (0..n).map(|i| (i as f32 * 0.137) % 1.0).collect();
                let img = super::Image::from_normalized(7, 3, layout, sample, &vals).unwrap();
                let fast = img.convert(layout.with_alpha(), sample);
                let slow = super::quantize(&super::convert_layout(&img.to_normalized(), layout, layout.with_alpha()), sample);
                assert_eq!(fast.data(), &slow[..], "{layout:?} {sample:?}");
            }
        }
    }

    use super::*;

    /// The generic f32 route `convert` used before the integer fast paths (the reference).
    fn convert_via_f32(img: &Image, layout: ChannelLayout, sample: SampleType) -> Vec<u8> {
        quantize(&convert_layout(&img.to_normalized(), img.layout, layout), sample)
    }

    #[test]
    fn int_fast_path_matches_f32_route_for_every_value() {
        // Every U8 and every U16 value through every depth pair (alpha goes through the same per-sample conversion; covered by the layout test).
        let all8: Vec<u8> = (0..=255).collect();
        let all16: Vec<u16> = (0..=65535).collect();
        for (src, to) in [
            (SampleType::U8, SampleType::U8),
            (SampleType::U8, SampleType::U16),
            (SampleType::U16, SampleType::U8),
            (SampleType::U16, SampleType::U16),
        ] {
            let img = if src == SampleType::U8 {
                Image::from_u8(256, 1, ChannelLayout::Gray, all8.clone()).unwrap()
            } else {
                Image::from_u16(65536, 1, ChannelLayout::Gray, &all16).unwrap()
            };
            for layout in [ChannelLayout::Gray, ChannelLayout::Rgb] {
                assert_eq!(img.convert(layout, to).data(), &convert_via_f32(&img, layout, to)[..], "{src:?}->{to:?} {layout:?}");
            }
        }
    }

    #[test]
    fn int_fast_path_matches_f32_route_for_every_layout() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for from_s in [SampleType::U8, SampleType::U16] {
            for from_l in ChannelLayout::ALL {
                let n = 64 * from_l.channels();
                let mut vals = Vec::new();
                for i in 0..n {
                    // Edge values (0, 1, max-1, max, mid) mixed with random ones.
                    let r = next();
                    let v = match i % 7 {
                        0 => 0.0,
                        1 => 1.0,
                        2 => 1.0 / 255.0,
                        3 => 254.0 / 255.0,
                        _ => (r % 65536) as f32 / 65535.0,
                    };
                    vals.push(v);
                }
                let img = Image::from_normalized(64, 1, from_l, from_s, &vals).unwrap();
                for to_l in ChannelLayout::ALL {
                    for to_s in SampleType::ALL {
                        let got = img.convert(to_l, to_s);
                        assert_eq!(got.data(), &convert_via_f32(&img, to_l, to_s)[..], "{from_l:?}/{from_s:?} -> {to_l:?}/{to_s:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn u8_u16_roundtrip_exact() {
        let v: Vec<u8> = (0..=255).collect();
        let img = Image::from_u8(256, 1, ChannelLayout::Gray, v.clone()).unwrap();
        let back = img.convert(ChannelLayout::Gray, SampleType::U16).convert(ChannelLayout::Gray, SampleType::U8);
        assert_eq!(back.data(), &v[..]);
    }

    #[test]
    fn u16_f32_roundtrip_exact() {
        let v: Vec<u16> = (0..=65535u32).step_by(7).map(|x| x as u16).collect();
        let img = Image::from_u16(v.len() as u32, 1, ChannelLayout::Gray, &v).unwrap();
        let back = img.convert(ChannelLayout::Gray, SampleType::F32).convert(ChannelLayout::Gray, SampleType::U16);
        assert_eq!(back.to_u16_samples().unwrap(), v);
    }

    #[test]
    fn icc_dropped_on_model_change() {
        let img = Image::new(2, 2, ChannelLayout::Cmyk, SampleType::U8).unwrap().with_icc(Some(vec![1, 2, 3]));
        assert!(img.convert(ChannelLayout::Rgb, SampleType::U8).icc.is_none());
        assert!(img.convert(ChannelLayout::CmykA, SampleType::U16).icc.is_some());
    }

    #[test]
    fn from_raw_rejects_bad_len() {
        assert!(Image::from_raw(2, 2, ChannelLayout::Rgb, SampleType::U8, vec![0; 11]).is_err());
    }

    #[test]
    fn rgba_f32_limit_rejects_before_allocation() {
        // 3x2 pixels: the RGBA f32 output is 3 * 2 * 4 * 4 = 96 bytes. Most sources here are
        // smaller than that, so the source fitting the budget does not let the output through.
        for sample in SampleType::ALL {
            for layout in ChannelLayout::ALL {
                let img = Image::new(3, 2, layout, sample).unwrap();
                let tight = Limits::new(3, 2, 6, 95);
                assert!(matches!(img.to_rgba_f32(&tight), Err(CodecError::LimitExceeded(_))), "{layout:?} {sample:?}: max_alloc");
                let exact = Limits::new(3, 2, 6, 96);
                assert_eq!(img.to_rgba_f32(&exact).map(|v| v.len()).ok(), Some(24), "{layout:?} {sample:?}");
                for limits in [Limits::new(2, 2, 6, 96), Limits::new(3, 1, 6, 96), Limits::new(3, 2, 5, 96)] {
                    assert!(matches!(img.to_rgba_f32(&limits), Err(CodecError::LimitExceeded(_))), "{layout:?} {sample:?}: {limits:?}");
                }
            }
        }
    }

    #[test]
    fn rgba_f32_matches_existing_conversions() {
        // Edge, mid and (for float samples) out-of-range values, so the CMYK, Lab and alpha
        // formulas and the f16 and f32 reads are all compared bit for bit.
        let base = [0.0, 1.0, 0.5, 0.25, 0.75, 1.0 / 255.0, 0.3, 0.9, 1.5, -0.25];
        for sample in SampleType::ALL {
            for layout in ChannelLayout::ALL {
                let n = 7 * 3 * layout.channels();
                let vals: Vec<f32> = (0..n).map(|i| base[(i * 7 + i / 3) % base.len()]).collect();
                let img = Image::from_normalized(7, 3, layout, sample, &vals).unwrap();
                let got = img.to_rgba_f32(&Limits::default()).unwrap();
                let want = convert_layout(&img.to_normalized(), layout, ChannelLayout::Rgba);
                let via_convert = img.convert(ChannelLayout::Rgba, SampleType::F32).to_f32_samples().unwrap();
                let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                assert_eq!(bits(&got), bits(&want), "{layout:?} {sample:?}");
                assert_eq!(bits(&got), bits(&via_convert), "{layout:?} {sample:?}: convert");
            }
        }
    }

    #[test]
    fn rgba_f32_of_an_empty_image_is_empty() {
        for (w, h) in [(0, 0), (0, 3), (4, 0)] {
            let img = Image::new(w, h, ChannelLayout::Rgb, SampleType::U8).unwrap();
            assert_eq!(img.to_rgba_f32(&Limits::new(1, 1, 1, 0)).ok(), Some(Vec::new()), "{w}x{h}");
        }
    }

    #[test]
    fn rgba8_of_gray() {
        let img = Image::from_u8(1, 1, ChannelLayout::GrayA, vec![10, 20]).unwrap();
        assert_eq!(img.to_rgba8(), vec![10, 10, 10, 20]);
    }

    #[test]
    fn cmyk_rgb_basic() {
        let img = Image::from_u8(1, 1, ChannelLayout::Cmyk, vec![0, 0, 0, 255]).unwrap();
        assert_eq!(img.to_rgba8(), vec![0, 0, 0, 255]);
        let img = Image::from_u8(1, 1, ChannelLayout::Rgb, vec![255, 0, 0]).unwrap();
        let c = img.convert(ChannelLayout::Cmyk, SampleType::U8);
        assert_eq!(c.data(), &[0, 255, 255, 0]);
    }
}
