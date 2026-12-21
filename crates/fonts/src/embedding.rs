//! Unicode embedding of an explicitly supplied, embeddable TrueType face. Font files are
//! document inputs or the optional craft-fonts build input, never system-interface fallbacks.

use std::borrow::Cow;
use std::collections::HashMap;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};
use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    raw::TableProvider,
};

use craft_pdf::fonts::wire::{
    CidMapping, FontDescriptorSpec, build_cid_encoding_cmap, build_cid_font_dict, build_font_descriptor, build_to_unicode_cmap,
    build_type0_font_dict, font_program_stream,
};

/// Maximum size of a standalone SFNT font program that may be embedded (64 MiB).
pub const MAX_STANDALONE_BYTES: usize = 64 << 20;
/// Maximum size of a TrueType/OpenType collection (`.ttc`/`.otc`) accepted for single-face extraction (128 MiB).
pub const MAX_COLLECTION_BYTES: usize = 128 << 20;

/// Whether `bytes` begins with a TrueType/OpenType collection header (`ttcf`).
pub fn is_collection(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"ttcf"
}

/// Number of faces declared in a `.ttc`/`.otc` collection, or `1` for a standalone SFNT font (`0` if unreadable).
pub fn collection_face_count(bytes: &[u8]) -> u32 {
    if is_collection(bytes) {
        u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]])
    } else if FontRef::new(bytes).is_ok() {
        1
    } else {
        0
    }
}

/// Extract a single standalone SFNT (`.ttf`/`.otf`) font program from a `.ttc`/`.otc` collection at `face_index`.
/// For standalone fonts with `face_index == 0`, returns the bytes unchanged.
pub fn standalone_face(bytes: &[u8], face_index: u32) -> Result<Cow<'_, [u8]>, String> {
    if !is_collection(bytes) {
        return if face_index == 0 {
            Ok(Cow::Borrowed(bytes))
        } else {
            Err(format!("face index {face_index} out of range for standalone font"))
        };
    }
    extract_ttc_face(bytes, face_index).map(Cow::Owned)
}

/// Pick the most suitable default static face inside a `.ttc`/`.otc` collection when a user loads
/// a collection file directly: prefers Simplified Chinese (`SC`/`GB`) Regular, then Regular, else face `0`.
pub fn best_collection_face(bytes: &[u8]) -> u32 {
    use skrifa::string::StringId;
    if !is_collection(bytes) {
        return 0;
    }
    let count = collection_face_count(bytes).min(64);
    let mut best: Option<(u32, u32)> = None;
    for index in 0..count {
        let Ok(font) = FontRef::from_index(bytes, index) else { continue };
        if font.fvar().is_ok() || (font.glyf().is_err() && font.cff().is_err()) {
            continue;
        }
        let family: String = font.localized_strings(StringId::FAMILY_NAME).map(|s| s.to_string()).collect::<Vec<_>>().join(" ");
        let style: String = font.localized_strings(StringId::SUBFAMILY_NAME).map(|s| s.to_string()).collect::<Vec<_>>().join(" ").to_ascii_lowercase();
        let mut score = 1u32;
        if family.contains("SC") || family.contains("GB") || family.contains("简") {
            score += 4;
        }
        if style.is_empty() || style.contains("regular") || style.contains("normal") || style == "w3" {
            score += 2;
        }
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((index, score));
        }
    }
    best.map_or(0, |(idx, _)| idx)
}

fn read_be_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn sfnt_checksum(slice: &[u8]) -> u32 {
    let mut sum = 0u32;
    let (chunks, rem) = slice.as_chunks::<4>();
    for chunk in chunks {
        sum = sum.wrapping_add(u32::from_be_bytes(*chunk));
    }
    if !rem.is_empty() {
        let mut tail = [0u8; 4];
        tail[..rem.len()].copy_from_slice(rem);
        sum = sum.wrapping_add(u32::from_be_bytes(tail));
    }
    sum
}

/// Pure-Rust extraction of face `face_index` from a `.ttc`/`.otc` into a standalone SFNT binary.
fn extract_ttc_face(bytes: &[u8], face_index: u32) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_COLLECTION_BYTES {
        return Err("the selected font collection exceeds 128 MiB".into());
    }
    let count = collection_face_count(bytes);
    if face_index >= count {
        return Err(format!("face index {face_index} out of range (collection has {count} faces)"));
    }
    let offset_pos = 12usize
        .checked_add((face_index as usize).checked_mul(4).ok_or("font collection offset overflow")?)
        .ok_or("font collection offset overflow")?;
    let sfnt_offset = read_be_u32(bytes, offset_pos).ok_or("truncated font collection header")? as usize;
    let sfnt_version = bytes.get(sfnt_offset..sfnt_offset.checked_add(4).ok_or("overflow")?).ok_or("truncated SFNT header")?;
    let num_tables = usize::from(read_be_u16(bytes, sfnt_offset + 4).ok_or("truncated SFNT table count")?);
    if num_tables == 0 || num_tables > 256 {
        return Err("invalid SFNT table count in font collection".into());
    }
    let mut records: Vec<([u8; 4], u32, usize, usize)> = Vec::with_capacity(num_tables);
    let dir_start = sfnt_offset.checked_add(12).ok_or("overflow")?;
    for i in 0..num_tables {
        let rec = dir_start.checked_add(i * 16).ok_or("overflow")?;
        let tag_slice = bytes.get(rec..rec + 4).ok_or("truncated SFNT table record")?;
        let tag = [tag_slice[0], tag_slice[1], tag_slice[2], tag_slice[3]];
        let checksum = read_be_u32(bytes, rec + 4).ok_or("truncated SFNT checksum")?;
        let offset = read_be_u32(bytes, rec + 8).ok_or("truncated SFNT offset")? as usize;
        let length = read_be_u32(bytes, rec + 12).ok_or("truncated SFNT length")? as usize;
        let end = offset.checked_add(length).ok_or("SFNT table length overflow")?;
        if end > bytes.len() {
            return Err("SFNT table extends past end of font collection".into());
        }
        records.push((tag, checksum, offset, length));
    }
    records.sort_by_key(|(tag, _, _, _)| *tag);

    let header_len = 12usize.checked_add(num_tables * 16).ok_or("overflow")?;
    let mut total_len = header_len;
    for &(_, _, _, length) in &records {
        let padded = (length.checked_add(3).ok_or("overflow")?) & !3usize;
        total_len = total_len.checked_add(padded).ok_or("extracted font exceeds size limit")?;
        if total_len > MAX_STANDALONE_BYTES {
            return Err("the extracted font face exceeds 64 MiB".into());
        }
    }

    let num_u16 = u16::try_from(num_tables).map_err(|_| "invalid SFNT table count")?;
    let max_pow2 = 1u16 << (15 - num_u16.leading_zeros());
    let search_range = max_pow2.saturating_mul(16);
    let entry_selector = max_pow2.trailing_zeros() as u16;
    let range_shift = num_u16.saturating_mul(16).saturating_sub(search_range);

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(sfnt_version);
    out.extend_from_slice(&num_u16.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut cursor = header_len;
    let mut head_dir_pos: Option<usize> = None;
    let mut head_data_pos: Option<(usize, usize)> = None;
    for (i, &(tag, checksum, _, length)) in records.iter().enumerate() {
        let rec_pos = 12 + i * 16;
        if &tag == b"head" {
            head_dir_pos = Some(rec_pos);
            head_data_pos = Some((cursor, length));
        }
        out.extend_from_slice(&tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        let off_u32 = u32::try_from(cursor).map_err(|_| "extracted font too large")?;
        let len_u32 = u32::try_from(length).map_err(|_| "table too large")?;
        out.extend_from_slice(&off_u32.to_be_bytes());
        out.extend_from_slice(&len_u32.to_be_bytes());
        cursor += (length + 3) & !3usize;
    }

    for &(_, _, offset, length) in &records {
        out.extend_from_slice(&bytes[offset..offset + length]);
        let pad = (4 - (length % 4)) % 4;
        out.resize(out.len() + pad, 0);
    }

    if let (Some(dir_pos), Some((head_pos, head_len))) = (head_dir_pos, head_data_pos)
        && head_len >= 12
        && let Some(adj_slot) = out.get_mut(head_pos + 8..head_pos + 12)
    {
        adj_slot.copy_from_slice(&[0u8; 4]);
        let padded_head = (head_len + 3) & !3usize;
        if let Some(head_slice) = out.get(head_pos..head_pos + padded_head) {
            let head_cs = sfnt_checksum(head_slice);
            if let Some(cs_slot) = out.get_mut(dir_pos + 4..dir_pos + 8) {
                cs_slot.copy_from_slice(&head_cs.to_be_bytes());
            }
        }
        let whole = sfnt_checksum(&out);
        let adjustment = 0xB1B0_AFBA_u32.wrapping_sub(whole);
        if let Some(adj_slot) = out.get_mut(head_pos + 8..head_pos + 12) {
            adj_slot.copy_from_slice(&adjustment.to_be_bytes());
        }
    }

    Ok(out)
}

/// Compare PDF subset/PostScript names with the full face's family name.
pub fn face_key(name: &str) -> String {
    name.rsplit('+').next().unwrap_or(name).chars().filter(char::is_ascii_alphanumeric).flat_map(char::to_lowercase).collect()
}

/// Full, approved faces of the source family. This never silently selects another family.
pub fn matching_faces(name: &str) -> Vec<&'static crate::EmbeddedFace> {
    let key = face_key(name);
    crate::CRAFT_FONTS.iter().filter(|f| face_key(f.family) == key || face_key(&f.name()) == key).collect()
}

/// Whether a complete font program can show every non-newline character.
pub fn covers(bytes: &[u8], text: &str) -> bool {
    FontRef::new(bytes).is_ok_and(|f| text.chars().all(|c| matches!(c, '\n' | '\r') || f.charmap().map(c).is_some_and(|g| g.to_u32() != 0)))
}

/// Names come from the program, never a caller's guessed family.
pub fn names(bytes: &[u8]) -> Result<(String, String), String> {
    names_at(bytes, 0)
}

/// Family and PostScript names of face `face_index` in `bytes` (standalone SFNT or `.ttc`/`.otc`).
pub fn names_at(bytes: &[u8], face_index: u32) -> Result<(String, String), String> {
    use skrifa::string::StringId;
    validate_face(bytes, face_index)?;
    let f = FontRef::from_index(bytes, face_index).map_err(|e| e.to_string())?;
    let name = |id| {
        f.localized_strings(id)
            .find(|s| s.language() == Some("en"))
            .or_else(|| f.localized_strings(id).next())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty() && s.len() <= 128)
    };
    let family = name(StringId::TYPOGRAPHIC_FAMILY_NAME)
        .or_else(|| name(StringId::FAMILY_NAME))
        .ok_or("the font has no family name")?;
    let postscript = name(StringId::POSTSCRIPT_NAME).unwrap_or_else(|| family.replace(' ', ""));
    Ok((family, postscript))
}

/// Subfamily / style name of face `face_index` in `bytes` (e.g. `"Regular"`, `"Bold"`, `"W3"`).
pub fn style_at(bytes: &[u8], face_index: u32) -> String {
    use skrifa::string::StringId;
    let Ok(font) = FontRef::from_index(bytes, face_index) else {
        return "Regular".into();
    };
    [StringId::TYPOGRAPHIC_SUBFAMILY_NAME, StringId::SUBFAMILY_NAME]
        .into_iter()
        .find_map(|id| font.localized_strings(id).english_or_first().map(|s| s.to_string()).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "Regular".into())
}

/// Validate a user-selected or system-installed font file (standalone `.ttf`/`.otf` or `.ttc`/`.otc`).
pub fn validate_document_input(bytes: &[u8]) -> Result<(), String> {
    let idx = if is_collection(bytes) { best_collection_face(bytes) } else { 0 };
    validate_document_input_face(bytes, idx)
}

/// Validate face `face_index` of a user-selected or system-installed font file.
pub fn validate_document_input_face(bytes: &[u8], face_index: u32) -> Result<(), String> {
    let _ = names_at(bytes, face_index)?;
    Ok(())
}

/// Name-table text one policy check reads in all.
#[cfg(test)]
const MAX_NAME_BYTES: usize = 1 << 20;

/// Whether `found` holds for any record of the name-table strings `ids`, read one at a time
/// within [`MAX_NAME_BYTES`] in all.
#[cfg(test)]
fn any_name_record(font: &FontRef, ids: &[skrifa::string::StringId], found: impl Fn(&str) -> bool) -> Option<bool> {
    let mut left = MAX_NAME_BYTES;
    for s in ids.iter().flat_map(|id| font.localized_strings(*id)) {
        let text = s.to_string();
        if text.len() > left {
            return None;
        }
        left -= text.len().max(1).min(left);
        if found(&text) {
            return Some(true);
        }
    }
    Some(false)
}

/// Whether OS/2 `fsType` allows outline embedding: rejects bitmap-only (`0x0200`) fonts since they
/// have no vector outlines to embed, while permitting locally installed system and user outline fonts.
fn permits_editable_embedding(fs_type: u16) -> bool {
    const BITMAP_ONLY: u16 = 0x0200;
    fs_type & BITMAP_ONLY == 0
}

/// Validate a standalone font (or face `0` of a collection) before allocating any PDF objects.
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    validate_face(bytes, 0)
}

/// Validate face `face_index` in `bytes` (standalone SFNT or `.ttc`/`.otc` collection).
pub fn validate_face(bytes: &[u8], face_index: u32) -> Result<(), String> {
    let limit = if is_collection(bytes) { MAX_COLLECTION_BYTES } else { MAX_STANDALONE_BYTES };
    if bytes.len() > limit {
        return Err(format!("the selected font exceeds {} MiB", limit >> 20));
    }
    let font = FontRef::from_index(bytes, face_index).map_err(|_| "select a valid TrueType or OpenType font")?;
    if font.fvar().is_ok() {
        return Err("select a static instance of this variable font before embedding".into());
    }
    if (font.glyf().is_err() && font.cff().is_err()) || font.head().is_err() || font.hhea().is_err() || font.hmtx().is_err() {
        return Err("the selected font has no usable TrueType/CFF outlines and metrics".into());
    }
    if font.os2().is_ok_and(|t| !permits_editable_embedding(t.fs_type())) {
        return Err("this font's embedding permissions prohibit outline embedding".into());
    }
    let m = font.metrics(Size::unscaled(), LocationRef::default());
    if m.units_per_em == 0 || font.charmap().mappings().next().is_none() {
        return Err("the selected font has no Unicode mapping or valid units per em".into());
    }
    if font.charmap().mappings().take(65_534).any(|(_, g)| g.to_u32() >= u32::from(m.glyph_count)) {
        return Err("the selected font maps Unicode to a glyph outside its program".into());
    }
    Ok(())
}

/// Sanitize a family or PostScript name into a valid, non-empty ASCII PDF `/BaseFont` name.
/// Non-ASCII-only Chinese font names (e.g. `方正仿宋_GBK`, `宋体`) receive a stable ASCII identifier.
fn pdf_font_name(family: &str) -> Result<String, String> {
    if family.trim().is_empty() || family.len() > 256 {
        return Err("the font family name is invalid".into());
    }
    let ascii: String = family.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    if ascii.chars().any(|c| c.is_ascii_alphanumeric()) && ascii.len() <= 128 && ascii.len() == family.chars().filter(|c| !c.is_whitespace()).count() {
        return Ok(ascii);
    }
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    family.hash(&mut h);
    let digest = h.finish();
    let suffix: String = ascii.chars().filter(char::is_ascii_alphanumeric).take(48).collect();
    if suffix.is_empty() {
        Ok(format!("PCFont-{digest:016x}"))
    } else {
        Ok(format!("PCFont-{suffix}-{digest:08x}"))
    }
}

/// Embed the complete font once and provide separate CIDs for Unicode aliases. /ToUnicode,
/// /CIDToGIDMap and widths agree, including supplementary characters, so reopening needs no
/// installed font. Keeping the full program also lets subsequent edits add other glyphs.
pub fn embed(doc: &mut Document, fonts: &mut Dict, bytes: &[u8], family: &str) -> Result<String, String> {
    embed_face(doc, fonts, bytes, 0, family)
}

/// Embed face `face_index` of `bytes` (standalone SFNT or `.ttc`/`.otc` collection).
pub fn embed_face(doc: &mut Document, fonts: &mut Dict, bytes: &[u8], face_index: u32, family: &str) -> Result<String, String> {
    let standalone = standalone_face(bytes, face_index)?;
    validate(&standalone)?;
    let font = FontRef::new(&standalone).map_err(|e| e.to_string())?;
    let mappings: Vec<_> = font
        .charmap()
        .mappings()
        .filter(|(_, gid)| gid.to_u32() > 0)
        .filter_map(|(cp, gid)| char::from_u32(cp).map(|c| (c.to_string(), gid)))
        .take(65_534)
        .collect();
    embed_mapping(doc, fonts, &standalone, family, &mappings)
}

/// Explicit glyph mapping for shaped text. A CID can represent a contextual glyph or a
/// ligature, while its ToUnicode retains the logical cluster. The full source program stays exact.
pub fn embed_mapping(
    doc: &mut Document,
    fonts: &mut Dict,
    bytes: &[u8],
    family: &str,
    mappings: &[(String, skrifa::GlyphId)],
) -> Result<String, String> {
    validate(bytes)?;
    if mappings.len() > 65_534 || mappings.iter().any(|(s, _)| s.len() > 4096) {
        return Err("shaped font mapping exceeds its budget".into());
    }
    let font = FontRef::new(bytes).map_err(|e| e.to_string())?;
    let cff = font.glyf().is_err();
    let loc = LocationRef::default();
    let m = font.metrics(Size::unscaled(), loc);
    let scale = 1000.0 / f64::from(m.units_per_em);
    let advances = font.glyph_metrics(Size::unscaled(), loc);
    let mut cff_widths = std::collections::BTreeMap::new();
    let mut gids = vec![0, 0];
    let mut widths = Vec::with_capacity(mappings.len());
    let mut cid_mappings = Vec::with_capacity(mappings.len());
    for (index, (unicode, gid)) in mappings.iter().enumerate() {
        let cid = u16::try_from(index.saturating_add(1)).map_err(|_| "font mapping limit")?;
        let glyph = u16::try_from(gid.to_u32()).map_err(|_| "font glyph limit")?;
        if glyph == 0 || u32::from(glyph) >= u32::from(m.glyph_count) {
            return Err("font contains an unavailable shaped glyph".into());
        }
        let width = advances.advance_width(*gid).unwrap_or(0.0) as f64 * scale;
        if !width.is_finite() || !(0.0..=16_000.0).contains(&width) {
            return Err("font contains an invalid advance".into());
        }
        gids.extend_from_slice(&glyph.to_be_bytes());
        widths.push(Object::Real(width));
        cff_widths.insert(glyph, width);
        cid_mappings.push(CidMapping { cid, glyph, width, unicode });
    }
    let cid_encoding = build_cid_encoding_cmap(&cid_mappings);
    let cmap = build_to_unicode_cmap(&cid_mappings);
    let name = pdf_font_name(family)?;
    let glyph_map = if cff { cid_encoding.as_bytes() } else { gids.as_slice() };
    let mut programs = ProgramMatch::new(bytes);
    if let Some(resource) = same_resource(doc, fonts, &name, &mut programs, glyph_map, cmap.as_bytes()) {
        return Ok(resource);
    }
    let bounds = m.bounds.ok_or("font has no outline bounds")?;
    // Reuse the program another resource of this page already has, else one registered on another
    // page; source subset programs stay untouched.
    let program = existing_program(doc, fonts, &mut programs).unwrap_or_else(|| font_program_stream(doc, bytes, cff));
    let descriptor = build_font_descriptor(&FontDescriptorSpec {
        font_name: &name,
        family,
        italic_angle: f64::from(m.italic_angle),
        ascent: f64::from(m.ascent) * scale,
        descent: f64::from(m.descent) * scale,
        cap_height: f64::from(m.cap_height.unwrap_or(m.ascent)) * scale,
        bbox: [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(|v| f64::from(v) * scale),
        cff,
        program,
    });
    let desc = Object::Ref(doc.add(Object::Dict(descriptor)));
    let cid = build_cid_font_dict(doc, &name, desc, cff, cff_widths, gids, widths);
    let descendant = Object::Ref(doc.add(Object::Dict(cid)));
    let top = build_type0_font_dict(doc, &name, descendant, cff.then(|| cid_encoding.into_bytes()), cmap.into_bytes());
    let mut index = 0usize;
    while fonts.contains(format!("PCFull{index}").as_bytes()) {
        index = index.saturating_add(1);
    }
    let resource = format!("PCFull{index}");
    fonts.set(resource.as_bytes().to_vec(), Object::Ref(doc.add(Object::Dict(top))));
    Ok(resource)
}

/// Whether the stream `object` refers to decodes to `expected`.
fn stream_is(doc: &Document, object: Option<&Object>, expected: &[u8]) -> bool {
    object.is_some_and(|o| match doc.resolve(o).as_ref() {
        Object::Stream(s) => s.decoded_within(expected.len()).is_ok_and(|d| d == expected),
        _ => false,
    })
}

/// Full programs one embedding decodes at most while looking for its own. A real match passes
/// the cheap checks and decodes once; many candidates that pass them come from a hostile file.
const MAX_PROGRAM_DECODES: usize = 16;

/// Recognises the full program written for `bytes`: each candidate stream decodes at most once
/// and within `bytes.len()`, and at most [`MAX_PROGRAM_DECODES`] decode in all.
struct ProgramMatch<'a> {
    bytes: &'a [u8],
    known: HashMap<ObjRef, bool>,
    decodes: usize,
}

impl<'a> ProgramMatch<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, known: HashMap::new(), decodes: 0 }
    }

    /// Whether `r`, holding `object`, is the program.
    fn is(&mut self, doc: &Document, r: ObjRef, object: &Object) -> bool {
        if let Some(&known) = self.known.get(&r) {
            return known;
        }
        let found = match object {
            Object::Stream(s)
                if s.dict.get(b"PCFullFont").is_some()
                    && s.dict.get(b"Length1").and_then(|l| doc.resolve(l).as_int()) == i64::try_from(self.bytes.len()).ok()
                    && self.decodes < MAX_PROGRAM_DECODES =>
            {
                self.decodes = self.decodes.saturating_add(1);
                s.decoded_within(self.bytes.len()).is_ok_and(|data| data == self.bytes)
            }
            _ => false,
        };
        self.known.insert(r, found);
        found
    }

    /// Whether the resource's program is this one.
    fn written(&mut self, doc: &Document, w: &Written) -> bool {
        w.program.as_ref().is_some_and(|r| self.is(doc, r, &doc.get(r)))
    }
}

/// The program for `programs.bytes` that this page's `PCFull` resources, or else the first
/// objects of the document, already have.
fn existing_program(doc: &Document, fonts: &Dict, programs: &mut ProgramMatch) -> Option<Object> {
    written(doc, fonts)
        .find(|w| programs.written(doc, w))
        .map(|w| w.program)
        .or_else(|| doc.scan_objects().take(8192).find_map(|(r, o)| programs.is(doc, r, &o).then_some(Object::Ref(r))))
}

/// A `PCFull` resource that [`embed_mapping`] wrote.
struct Written {
    resource: String,
    top: Dict,
    cid: Dict,
    /// The reference to its full program.
    program: Object,
}

/// The `PCFull` resources in `fonts`, in order.
fn written<'a>(doc: &'a Document, fonts: &'a Dict) -> impl Iterator<Item = Written> + 'a {
    fonts.iter().filter(|(key, _)| key.starts_with(b"PCFull")).take(256).filter_map(move |(key, value)| {
        let top = doc.dict(value)?;
        let cid = doc.dict(doc.resolve(top.get(b"DescendantFonts")?).as_array()?.first()?)?;
        let descriptor = doc.dict(cid.get(b"FontDescriptor")?)?;
        let program = descriptor.get(b"FontFile2").or_else(|| descriptor.get(b"FontFile3")).filter(|p| matches!(p, Object::Ref(_)))?.clone();
        Some(Written { resource: String::from_utf8_lossy(key).into_owned(), top, cid, program })
    })
}

/// A resource in `fonts` that already is this embedding: the same font name, program, glyph map
/// and Unicode map. Editing the same text again reuses it instead of adding another copy.
fn same_resource(doc: &Document, fonts: &Dict, name: &str, programs: &mut ProgramMatch, glyph_map: &[u8], unicode: &[u8]) -> Option<String> {
    written(doc, fonts)
        .find(|w| {
            let glyphs = w.cid.get(b"CIDToGIDMap").or_else(|| w.top.get(b"Encoding"));
            w.top.name(b"BaseFont") == Some(name.as_bytes())
                && stream_is(doc, w.top.get(b"ToUnicode"), unicode)
                && stream_is(doc, glyphs, glyph_map)
                && programs.written(doc, w)
        })
        .map(|w| w.resource)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::Metrics;
    use pdfcraft_cos::Stream;

    /// Offset of a table in an sfnt, from its table directory.
    fn table(bytes: &[u8], tag: &[u8; 4]) -> usize {
        let count = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
        (0..count)
            .map(|i| 12 + 16 * i)
            .find(|&r| &bytes[r..r + 4] == tag)
            .map(|r| u32::from_be_bytes(bytes[r + 8..r + 12].try_into().unwrap()) as usize)
            .unwrap()
    }

    /// The bundled Inter with its OS/2 `fsType` replaced.
    fn inter_with_fs_type(fs_type: u16) -> Vec<u8> {
        let mut bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf").to_vec();
        let os2 = table(&bytes, b"OS/2");
        bytes[os2 + 8..os2 + 10].copy_from_slice(&fs_type.to_be_bytes());
        bytes
    }

    #[test]
    fn several_embedding_bits_resolve_to_the_least_restrictive() {
        // Local outline fonts are permitted across installable / editable / preview-and-print;
        // bitmap-only faces still fail because they have no vector outlines to embed.
        for allowed in [0x0000, 0x0002, 0x0004, 0x0006, 0x0008, 0x000A, 0x000C, 0x0108] {
            assert!(validate(&inter_with_fs_type(allowed)).is_ok(), "{allowed:#06x}");
        }
        for refused in [0x0208, 0x0200] {
            assert!(validate(&inter_with_fs_type(refused)).is_err(), "{refused:#06x}");
        }
    }

    #[test]
    fn non_ascii_chinese_family_names_embed_with_valid_ascii_pdf_names() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        let res1 = embed(&mut doc, &mut fonts, bytes, "方正仿宋_GBK").expect("Chinese family name");
        let res2 = embed(&mut doc, &mut fonts, bytes, "宋体").expect("pure CJK family name");
        assert!(fonts.get(res1.as_bytes()).is_some());
        assert!(fonts.get(res2.as_bytes()).is_some());
        assert_ne!(pdf_font_name("方正仿宋_GBK").unwrap(), pdf_font_name("方正楷体_GBK").unwrap());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ttc_extraction_produces_valid_standalone_sfnt_from_macos_songti() {
        let path = std::path::Path::new("/System/Library/Fonts/Supplemental/Songti.ttc");
        if !path.is_file() {
            return;
        }
        let bytes = std::fs::read(path).unwrap();
        assert!(is_collection(&bytes));
        assert!(collection_face_count(&bytes) > 1);
        let idx = best_collection_face(&bytes);
        let extracted = standalone_face(&bytes, idx).expect("extract face");
        assert!(!is_collection(&extracted));
        assert!(validate(&extracted).is_ok());
        assert!(covers(&extracted, "中文宋体测试"));
    }

    #[test]
    fn full_unicode_embedding_keeps_outlines_advances_and_roundtrip_codes() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        let name = embed(&mut doc, &mut fonts, bytes, "Inter").unwrap();
        let font = doc.dict(fonts.get(name.as_bytes()).unwrap()).unwrap();
        let m = Metrics::from_dict(&doc, &font);
        let text = "Aé ΩЖ €";
        let codes = m.encode(text).unwrap();
        assert_eq!(m.decode(&codes), text);
        assert_eq!(crate::pdf::embedded_sfnt(&doc, &font).unwrap(), bytes);
        let sfnt = FontRef::new(bytes).unwrap();
        for (ch, (code, _)) in text.chars().zip(m.codes(&codes)) {
            let gid = sfnt.charmap().map(ch).unwrap();
            let w = sfnt.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(gid).unwrap() as f64
                / f64::from(sfnt.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
            assert!((m.width(code) - w).abs() < 1e-8);
        }
        let before = doc.object_numbers().len();
        assert!(embed(&mut doc, &mut fonts, b"broken font", "Broken").is_err());
        assert!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &[("X".into(), skrifa::GlyphId::new(65_535))]).is_err());
        assert_eq!(doc.object_numbers().len(), before);
        let programs = || doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count();
        assert_eq!(programs(), 1);
        let mut second = Dict::new();
        embed(&mut doc, &mut second, bytes, "Inter").unwrap();
        assert_eq!(doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count(), 1);
        assert_eq!(face_key("ABCDEF+Droid-Sans-Fallback"), face_key("Droid Sans Fallback"));
    }

    #[test]
    fn licence_policy_reads_name_records_one_at_a_time() {
        use skrifa::string::StringId;
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        assert!(validate_document_input(bytes).is_ok(), "an OFL font passes");
        let face = FontRef::new(bytes).unwrap();
        assert_eq!(any_name_record(&face, &[StringId::LICENSE_DESCRIPTION], |t| t.contains("SIL Open Font")), Some(true));
        assert_eq!(any_name_record(&face, &[StringId::LICENSE_DESCRIPTION], |_| false), Some(false));
        assert_eq!(any_name_record(&face, &[], |_| true), Some(false), "no ids, no records");
    }

    #[test]
    fn embedding_the_same_text_again_reuses_its_resource_and_program() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let face = FontRef::new(bytes).unwrap();
        let glyph = |c| face.charmap().map(c).unwrap();
        let programs = |doc: &Document| {
            doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count()
        };
        // Objects before the program push it past the first 8192 that the document-wide search reads.
        let mut doc = Document::new_empty();
        for _ in 0..9000 {
            doc.add(Object::Null);
        }
        let mut fonts = Dict::new();
        let full = embed(&mut doc, &mut fonts, bytes, "Inter").unwrap();
        let objects = doc.scan_objects().count();
        assert_eq!(embed(&mut doc, &mut fonts, bytes, "Inter").unwrap(), full, "the same embedding is the same resource");
        let shaped = [("fi".to_string(), glyph('f')), ("é".to_string(), glyph('é'))];
        let first = embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped).unwrap();
        assert_ne!(first, full, "another mapping is another resource");
        assert_eq!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped).unwrap(), first);
        assert_eq!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped[..1]).map(|r| r != first), Ok(true), "a different mapping");
        assert_eq!(programs(&doc), 1, "one program for every mapping");
        assert_eq!(fonts.iter().count(), 3);
        assert!(doc.scan_objects().count() > objects);
        // Another writer may have compressed the streams since; the page still recognises them.
        for (r, o) in doc.scan_objects().collect::<Vec<_>>() {
            if let Object::Stream(st) = o.as_ref()
                && st.dict.get(b"Filter").is_none()
            {
                let data = st.decoded().unwrap();
                doc.set(r, Object::Stream(Stream::flate(st.dict.clone(), &data)));
            }
        }
        let objects = doc.scan_objects().count();
        assert_eq!(embed(&mut doc, &mut fonts, bytes, "Inter").unwrap(), full);
        assert_eq!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped).unwrap(), first);
        assert_eq!(doc.scan_objects().count(), objects, "nothing new is written");
        // A different program under the same name is not taken for this one.
        let other = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
        let mut more = fonts.clone();
        let medium = embed(&mut doc, &mut more, other, "Inter").unwrap();
        assert!(!fonts.contains(medium.as_bytes()), "{medium} is new");
        assert_eq!(programs(&doc), 2);
    }

    #[test]
    fn the_program_search_decodes_each_candidate_once_and_few_in_all() {
        let bytes = b"the program".as_slice();
        let decoy = |doc: &mut Document| {
            let mut d = Dict::new();
            d.set(b"PCFullFont".to_vec(), Object::Bool(true));
            d.set(b"Length1".to_vec(), Object::Int(bytes.len() as i64));
            doc.add(Object::Stream(Stream::flate(d, &[0; 4096])))
        };
        let resource = |doc: &mut Document, program: ObjRef| {
            let mut descriptor = Dict::new();
            descriptor.set(b"FontFile2".to_vec(), Object::Ref(program));
            let mut cid = Dict::new();
            cid.set(b"FontDescriptor".to_vec(), Object::Dict(descriptor));
            let mut top = Dict::new();
            top.set(b"DescendantFonts".to_vec(), Object::Array(vec![Object::Dict(cid)]));
            doc.add(Object::Dict(top))
        };
        // 200 resources sharing one decoy program decode it once.
        let mut doc = Document::new_empty();
        let shared = decoy(&mut doc);
        let mut fonts = Dict::new();
        for i in 0..200 {
            let r = resource(&mut doc, shared);
            fonts.set(format!("PCFull{i}").into_bytes(), Object::Ref(r));
        }
        let mut programs = ProgramMatch::new(bytes);
        assert_eq!(existing_program(&doc, &fonts, &mut programs), None);
        assert_eq!(programs.decodes, 1);
        // 100 distinct decoys decode a bounded number of times.
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        for i in 0..100 {
            let program = decoy(&mut doc);
            let r = resource(&mut doc, program);
            fonts.set(format!("PCFull{i}").into_bytes(), Object::Ref(r));
        }
        let mut programs = ProgramMatch::new(bytes);
        assert_eq!(existing_program(&doc, &fonts, &mut programs), None);
        assert_eq!(programs.decodes, MAX_PROGRAM_DECODES);
    }

    #[test]
    fn the_full_program_is_written_compressed_and_another_page_reuses_it() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let mut doc = Document::new_empty();
        let mut first = Dict::new();
        embed(&mut doc, &mut first, bytes, "Inter").unwrap();
        let program = || {
            doc.scan_objects()
                .find_map(|(_, o)| match o.as_ref() {
                    Object::Stream(s) if s.dict.get(b"PCFullFont").is_some() => Some(s.clone()),
                    _ => None,
                })
                .unwrap()
        };
        let stream = program();
        assert_eq!(stream.dict.name(b"Filter"), Some(b"FlateDecode".as_slice()));
        assert!(stream.raw.len() < bytes.len(), "{} of {} bytes", stream.raw.len(), bytes.len());
        assert_eq!(stream.decoded().unwrap(), bytes);
        // Another page's resources don't have it, so it is found among the document's objects.
        let objects = doc.scan_objects().count();
        let mut second = Dict::new();
        embed(&mut doc, &mut second, bytes, "Inter").unwrap();
        let programs = doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count();
        assert_eq!(programs, 1, "one program for both pages");
        assert!(doc.scan_objects().count() > objects, "the second page gets its own resource");
    }

    #[test]
    fn custom_cmap_wire_builders_round_trip_through_metrics_across_chunks_and_surrogates() {
        let mut doc = Document::new_empty();
        let mut cff_widths = std::collections::BTreeMap::new();
        let mut entries: Vec<(u16, u16, f64, String)> =
            vec![(1, 301, 512.0, "A".into()), (2, 302, 625.0, "é".into()), (3, 303, 750.0, "fi".into()), (4, 304, 880.0, "𠀋".into())];
        // Exceed the 100-entry CMap chunk size so multi-block begincidchar/beginbfchar output is exercised.
        for i in 5..=125u16 {
            let ch = char::from_u32(0x4E00 + u32::from(i)).unwrap();
            entries.push((i, 300 + i, 500.0 + f64::from(i), ch.to_string()));
        }
        for &(_, glyph, width, _) in &entries {
            cff_widths.insert(glyph, width);
        }
        let cid_mappings: Vec<_> = entries
            .iter()
            .map(|(cid, glyph, width, unicode)| CidMapping { cid: *cid, glyph: *glyph, width: *width, unicode: unicode.as_str() })
            .collect();
        let cid_encoding = build_cid_encoding_cmap(&cid_mappings);
        let to_unicode = build_to_unicode_cmap(&cid_mappings);
        let program = font_program_stream(&mut doc, b"OTTO", true);
        let descriptor = build_font_descriptor(&FontDescriptorSpec {
            font_name: "CustomCffTest",
            family: "CustomCffTest",
            italic_angle: 0.0,
            ascent: 800.0,
            descent: -200.0,
            cap_height: 700.0,
            bbox: [0.0, -200.0, 1000.0, 800.0],
            cff: true,
            program,
        });
        let desc = Object::Ref(doc.add(Object::Dict(descriptor)));
        let cid = build_cid_font_dict(&mut doc, "CustomCffTest", desc, true, cff_widths, Vec::new(), Vec::new());
        let descendant = Object::Ref(doc.add(Object::Dict(cid)));
        let top = build_type0_font_dict(&mut doc, "CustomCffTest", descendant, Some(cid_encoding.into_bytes()), to_unicode.into_bytes());

        let m = Metrics::from_dict(&doc, &top);
        for &(cid_code, glyph, width, ref expected) in &entries {
            let code = u32::from(cid_code);
            let bytes = cid_code.to_be_bytes();
            assert_eq!(m.decode(&bytes), *expected, "cid {cid_code} ToUnicode");
            assert_eq!(m.cid(code), u32::from(glyph), "cid {cid_code} PCGlyphs mapping");
            assert!((m.width(code) - width / 1000.0).abs() < 1e-8, "cid {cid_code} width");
        }
    }
}
