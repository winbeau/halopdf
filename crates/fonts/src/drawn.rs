//! What the codes of a document's font draw, read from its embedded program. A subset may name a
//! character, and give it a width, without having its glyph (pdfTeX does, for every code between the
//! first and the last it uses): only the program says whether typing with it shows anything, and only
//! the outlines say whether a font installed under the same name is the same font.

use std::collections::HashMap;

use halopdf_cos::{Dict, Document, Object};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider as _;
use skrifa::raw::ps::cff::{CffFontRef, charset::CharsetKind};
use skrifa::raw::ps::string::Sid;
use skrifa::raw::ps::type1::Type1Font;
use skrifa::{FontRef, GlyphId, MetadataProvider as _};

use crate::pdf::{Metrics, glyph_text};
use crate::script::{Flatten, GlyphOutline, finished};

/// The largest program read, and the largest glyph description of a Type 3 font.
const MAX_PROGRAM: usize = 16 << 20;
const MAX_PROCEDURE: usize = 1 << 18;

/// An embedded font program, and which of its glyphs each code shows.
pub struct Drawn {
    program: Program,
    codes: Codes,
}

enum Program {
    /// TrueType or OpenType.
    Sfnt(Vec<u8>),
    /// A bare CFF font.
    Cff(Vec<u8>),
    Type1(Box<Type1Font>),
    /// The glyph descriptions of a Type 3 font, by code, and its font matrix.
    Procedures(HashMap<u32, Vec<u8>>, [f64; 6]),
}

enum Codes {
    /// The glyph of each code of a simple font.
    Simple(HashMap<u32, GlyphId>),
    /// A composite font's glyphs, by CID, through its `/CIDToGIDMap` when it has one.
    Cids { map: Option<Vec<u8>>, metrics: Box<Metrics> },
    /// A CID-keyed CFF font finds them by CID itself.
    Own(Box<Metrics>),
}

impl Drawn {
    /// The program of `font`, whose metrics are `metrics`. `None` when it isn't embedded or can't be
    /// read: then nothing is known of what its codes draw.
    pub fn read(doc: &Document, font: &Dict, metrics: &Metrics) -> Option<Drawn> {
        if font.name(b"Subtype") == Some(b"Type3") {
            return Self::type3(doc, font);
        }
        let below = |dict: &Dict, key: &[u8]| dict.get(key).and_then(|o| doc.resolve(o).as_dict().cloned());
        let first = |o: &Object| doc.resolve(o).as_array().and_then(|a| a.first().cloned());
        let descendant = font.get(b"DescendantFonts").and_then(first).and_then(|o| doc.resolve(&o).as_dict().cloned());
        let descriptor = below(descendant.as_ref().unwrap_or(font), b"FontDescriptor")?;
        let stream = |key: &[u8]| match descriptor.get(key).map(|o| doc.resolve(o)).as_deref() {
            Some(Object::Stream(s)) => doc.with_direct_parms(s).decoded_strict_within(MAX_PROGRAM).ok(),
            _ => None,
        };
        let program = if let Some(bytes) = stream(b"FontFile2") {
            FontRef::from_index(&bytes, 0).ok()?;
            Program::Sfnt(bytes)
        } else if let Some(bytes) = stream(b"FontFile3") {
            if FontRef::from_index(&bytes, 0).is_ok() {
                Program::Sfnt(bytes)
            } else {
                CffFontRef::new(&bytes, 0, None).ok()?;
                Program::Cff(bytes)
            }
        } else {
            Program::Type1(Box::new(Type1Font::new(&stream(b"FontFile")?).ok()?))
        };
        let codes = if let Some(descendant) = &descendant {
            let metrics = Box::new(metrics.clone());
            match (&program, descendant.get(b"CIDToGIDMap").map(|o| doc.resolve(o)).as_deref()) {
                (Program::Cff(bytes), _) if CffFontRef::new(bytes, 0, None).is_ok_and(|f| f.is_cid()) => Codes::Own(metrics),
                (_, Some(Object::Stream(map))) => Codes::Cids { map: Some(doc.with_direct_parms(map).decoded_strict_within(1 << 18).ok()?), metrics },
                _ => Codes::Cids { map: None, metrics },
            }
        } else {
            Codes::Simple(simple_codes(doc, font, metrics, &program))
        };
        Some(Drawn { program, codes })
    }

    fn type3(doc: &Document, font: &Dict) -> Option<Drawn> {
        let numbers: Vec<f64> = doc.resolve(font.get(b"FontMatrix")?).as_array()?.iter().filter_map(|n| doc.resolve(n).as_f64()).collect();
        let matrix = <[f64; 6]>::try_from(numbers).ok()?;
        let procedures = doc.resolve(font.get(b"CharProcs")?).as_dict()?.clone();
        let mut by_code = HashMap::new();
        for (code, name) in differences(doc, font) {
            if let Some(Object::Stream(s)) = procedures.get(&name).map(|p| doc.resolve(p)).as_deref()
                && let Ok(bytes) = doc.with_direct_parms(s).decoded_strict_within(MAX_PROCEDURE)
            {
                by_code.insert(code, bytes);
            }
        }
        Some(Drawn { program: Program::Procedures(by_code, matrix), codes: Codes::Simple(HashMap::new()) })
    }

    /// What `code` draws, in ems with `width` as its advance. No contours when it draws nothing, as for
    /// a space or a glyph the subset left out. `None` when that can't be told.
    pub fn outline(&self, code: u32, width: f64) -> Option<GlyphOutline> {
        let glyph = match &self.codes {
            Codes::Simple(codes) => codes.get(&code).copied(),
            Codes::Cids { map: None, metrics } => Some(GlyphId::new(metrics.cid(code))),
            Codes::Cids { map: Some(map), metrics } => {
                let at = metrics.cid(code) as usize * 2;
                map.get(at..at + 2).map(|b| GlyphId::new(u32::from(u16::from_be_bytes([b[0], b[1]]))))
            }
            Codes::Own(metrics) => Some(GlyphId::new(metrics.cid(code))),
        };
        let blank = || Some(GlyphOutline { contours: Vec::new(), width, bbox: [0.0; 4] });
        let mut pen;
        match &self.program {
            Program::Sfnt(bytes) => {
                let font = FontRef::from_index(bytes, 0).ok()?;
                let Some(outline) = glyph.and_then(|g| font.outline_glyphs().get(g)) else { return blank() };
                let em = font.head().ok()?.units_per_em().max(1);
                pen = Flatten::new(1.0 / f64::from(em));
                outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
            }
            Program::Cff(bytes) => {
                let font = CffFontRef::new(bytes, 0, None).ok()?;
                let Some(glyph) = glyph.and_then(|g| if matches!(self.codes, Codes::Own(_)) { cff_glyph_of_cid(&font, g) } else { Some(g) }) else {
                    return blank();
                };
                if glyph.to_u32() >= font.num_glyphs() {
                    return blank();
                }
                pen = Flatten::new(1.0 / f64::from(font.upem().max(1)));
                let part = font.subfont(font.subfont_index(glyph).unwrap_or(0), &[]).ok()?;
                font.draw(&part, glyph, &[], None, &mut pen).ok()?;
            }
            Program::Type1(font) => {
                let Some(glyph) = glyph else { return blank() };
                pen = Flatten::new(1.0 / f64::from(font.upem().max(1)));
                font.draw(glyph, None, &mut pen).ok()?;
            }
            Program::Procedures(procedures, matrix) => {
                let Some(procedure) = procedures.get(&code) else { return blank() };
                pen = Flatten::new(1.0);
                run_procedure(procedure, *matrix, &mut pen)?;
            }
        }
        finished(pen, width).ok()
    }
}

/// The names `/Differences` gives codes, and the codes.
fn differences(doc: &Document, font: &Dict) -> Vec<(u32, Vec<u8>)> {
    let encoding = font.get(b"Encoding").and_then(|e| doc.resolve(e).as_dict().cloned());
    let list = encoding.and_then(|e| e.get(b"Differences").and_then(|d| doc.resolve(d).as_array().cloned())).unwrap_or_default();
    let mut code = 0u32;
    let mut out = Vec::new();
    for item in list {
        match doc.resolve(&item).as_ref() {
            Object::Int(n) => code = u32::try_from((*n).max(0)).unwrap_or(u32::MAX),
            Object::Name(name) => {
                out.push((code, name.clone()));
                code = code.saturating_add(1);
            }
            _ => {}
        }
    }
    out
}

/// The glyph each code of a simple font shows: by the name its encoding gives the code, else by the
/// character the code stands for, else as the program itself has it.
fn simple_codes(doc: &Document, font: &Dict, metrics: &Metrics, program: &Program) -> HashMap<u32, GlyphId> {
    let mut codes = HashMap::new();
    let text = |code: u32| metrics.text_of(code).map(|t| t.into_owned());
    match program {
        Program::Sfnt(bytes) => {
            let Ok(face) = FontRef::from_index(bytes, 0) else { return codes };
            let (charmap, cmap) = (face.charmap(), face.cmap().ok());
            let found = |g: Option<GlyphId>| g.filter(|g| *g != GlyphId::NOTDEF);
            for code in 0..=255u32 {
                let only = text(code).and_then(|t| Some(t.chars().next()?).filter(|c| t.len() == c.len_utf8()));
                let glyph = found(only.and_then(|c| charmap.map(c)))
                    .or_else(|| [0, 0xF000, 0xF100, 0xF200].into_iter().find_map(|o| found(cmap.as_ref()?.map_codepoint(code + o))));
                codes.extend(glyph.map(|g| (code, g)));
            }
        }
        Program::Cff(_) | Program::Type1(_) => {
            let mut names: HashMap<Vec<u8>, GlyphId> = HashMap::new();
            let mut own: HashMap<u32, GlyphId> = HashMap::new();
            match program {
                Program::Cff(bytes) => {
                    let Ok(face) = CffFontRef::new(bytes, 0, None) else { return codes };
                    if let Some(charset) = face.charset() {
                        for glyph in (0..face.num_glyphs().min(65_536)).map(GlyphId::new) {
                            if let Some(name) = charset.string_id(glyph).ok().and_then(|sid| cff_string(&face, sid)) {
                                names.entry(name).or_insert(glyph);
                            }
                        }
                    }
                    if let Some(encoding) = face.encoding() {
                        own.extend((0..=255u8).filter_map(|code| Some((u32::from(code), encoding.map(code)?))));
                    }
                }
                Program::Type1(face) => {
                    names.extend(face.glyph_names().map(|(glyph, name)| (name.as_bytes().to_vec(), glyph)));
                    if let Some(encoding) = face.encoding() {
                        own.extend((0..=255u8).filter_map(|code| Some((u32::from(code), encoding.map(code)?))));
                    }
                }
                _ => {}
            }
            // By character, for the codes of a named encoding.
            let by_text: HashMap<String, GlyphId> =
                names.iter().filter_map(|(name, glyph)| Some((glyph_text(std::str::from_utf8(name).ok()?)?, *glyph))).collect();
            let named = differences(doc, font);
            let has_base = font.get(b"Encoding").is_some_and(|e| match doc.resolve(e).as_ref() {
                Object::Name(_) => true,
                Object::Dict(d) => d.contains(b"BaseEncoding"),
                _ => false,
            });
            for code in 0..=255u32 {
                let glyph = if has_base { text(code).and_then(|t| by_text.get(&t)) } else { own.get(&code) };
                codes.extend(glyph.map(|g| (code, *g)));
            }
            for (code, name) in named {
                match names.get(&name) {
                    Some(glyph) => codes.insert(code, *glyph),
                    None => codes.remove(&code),
                };
            }
        }
        Program::Procedures(..) => {}
    }
    codes
}

fn cff_string(font: &CffFontRef<'_>, sid: Sid) -> Option<Vec<u8>> {
    font.string(sid).map(<[u8]>::to_vec)
}

/// The glyph a CID-keyed CFF font has for `cid`.
fn cff_glyph_of_cid(font: &CffFontRef<'_>, cid: GlyphId) -> Option<GlyphId> {
    let charset = font.charset()?;
    if matches!(charset.kind(), CharsetKind::IsoAdobe | CharsetKind::Expert | CharsetKind::ExpertSubset) {
        return Some(cid);
    }
    charset.glyph_id(Sid::new(u16::try_from(cid.to_u32()).ok()?)).ok()
}

/// Whether a Type 3 glyph description is one that shows nothing.
pub(crate) fn draws_nothing(procedure: &[u8]) -> bool {
    let mut pen = Flatten::new(1.0);
    run_procedure(procedure, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &mut pen).is_some() && finished(pen, 0.0).is_ok_and(|glyph| glyph.contours.is_empty())
}

/// Draws a Type 3 glyph description that is made of filled paths, as writers that turn a font's
/// outlines into one write them. `None` for one that draws anything else.
fn run_procedure(procedure: &[u8], font_matrix: [f64; 6], pen: &mut Flatten) -> Option<()> {
    let (mut numbers, mut matrix, mut saved) = (Vec::<f64>::new(), font_matrix, Vec::new());
    let mut at = [0.0f64; 2];
    // A comment goes on to the end of its line.
    let lines = procedure.split(|b| matches!(b, b'\n' | b'\r')).map(|line| line.split(|b| *b == b'%').next().unwrap_or_default());
    for token in lines.flat_map(|line| line.split(u8::is_ascii_whitespace)).filter(|t| !t.is_empty()) {
        if let Some(n) = std::str::from_utf8(token).ok().and_then(|t| t.parse::<f64>().ok()).filter(|n| n.is_finite()) {
            numbers.push(n);
            if numbers.len() > 64 {
                return None;
            }
            continue;
        }
        let place = |x: f64, y: f64| {
            let m = matrix;
            ((m[0] * x + m[2] * y + m[4]) as f32, (m[1] * x + m[3] * y + m[5]) as f32)
        };
        match (token, numbers.as_slice()) {
            (b"m", &[x, y]) => {
                let p = place(x, y);
                pen.move_to(p.0, p.1);
                at = [x, y];
            }
            (b"l", &[x, y]) => {
                let p = place(x, y);
                pen.line_to(p.0, p.1);
                at = [x, y];
            }
            (b"c" | b"v" | b"y", points) => {
                let [a, b, c, d, x, y] = match (token, points) {
                    (b"c", &[a, b, c, d, x, y]) => [a, b, c, d, x, y],
                    (b"v", &[c, d, x, y]) => [at[0], at[1], c, d, x, y],
                    (b"y", &[a, b, x, y]) => [a, b, x, y, x, y],
                    _ => return None,
                };
                let (p, q, r) = (place(a, b), place(c, d), place(x, y));
                pen.curve_to(p.0, p.1, q.0, q.1, r.0, r.1);
                at = [x, y];
            }
            (b"re", &[x, y, w, h]) => {
                for (i, (x, y)) in [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into_iter().enumerate() {
                    let p = place(x, y);
                    if i == 0 { pen.move_to(p.0, p.1) } else { pen.line_to(p.0, p.1) }
                }
                OutlinePen::close(pen);
                at = [x, y];
            }
            (b"h", &[]) => OutlinePen::close(pen),
            (b"cm", &[a, b, c, d, e, f]) => {
                let m = matrix;
                matrix = [
                    a * m[0] + b * m[2],
                    a * m[1] + b * m[3],
                    c * m[0] + d * m[2],
                    c * m[1] + d * m[3],
                    e * m[0] + f * m[2] + m[4],
                    e * m[1] + f * m[3] + m[5],
                ];
            }
            (b"q", &[]) if saved.len() < 32 => saved.push(matrix),
            (b"Q", &[]) => matrix = saved.pop()?,
            (b"d0", _) | (b"d1", _) | (b"f" | b"f*" | b"F" | b"n", &[]) => {}
            _ => return None,
        }
        numbers.clear();
    }
    Some(())
}
