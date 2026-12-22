//! Chinese faces installed on this machine that can stand in for a paragraph's font when it has
//! no glyph for a character typed into it: the same font if it is installed, else one that looks
//! like it (a Song, Hei, Kai or Fangsong face of the same weight).
//!
//! What is written then depends on the machine, so nothing is looked for until the application
//! asks for it with [`allow`]. Only a face whose own embedding permissions let a document carry it
//! is used. The folders are looked through once, reading each font's names, and one face is read
//! at a time, when it is first needed.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::EmbeddedFace;

static ALLOWED: AtomicBool = AtomicBool::new(false);

/// Lets text written into documents take glyphs from installed fonts, unless
/// `HALOPDF_SYSTEM_FONTS=0` is set.
pub fn allow() {
    ALLOWED.store(std::env::var_os("HALOPDF_SYSTEM_FONTS").is_none_or(|v| v != "0"), Ordering::Relaxed);
}

/// The installed faces to draw Chinese characters with in text set in `source` (a PostScript
/// name, with or without a subset tag), best first. Empty before [`allow`], for a Japanese or
/// Korean font, and where no fitting face is installed.
pub fn stand_ins(source: &str, serif: bool, bold: bool) -> Vec<&'static EmbeddedFace> {
    if !ALLOWED.load(Ordering::Relaxed) {
        return Vec::new();
    }
    static CATALOGUE: OnceLock<Vec<Installed>> = OnceLock::new();
    faces_of(CATALOGUE.get_or_init(|| catalogue(&folders())), source, serif, bold)
}

/// How a Chinese typeface looks, which is what a reader notices when one stands in for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Song,
    Hei,
    Kai,
    Fangsong,
}

/// The look a font's name says it has. `None` when the name says nothing about a Chinese font.
pub fn look(name: &str) -> Option<Look> {
    let name = key(name);
    let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
    if has(&["fangsong", "fangsung", "仿宋", "fzfs"]) {
        Some(Look::Fangsong)
    } else if has(&["kaiti", "wenkai", "楷", "fzkt", "biaukai", "dfkai", "simkai"]) {
        Some(Look::Kai)
    } else if has(&[
        "simsun",
        "songti",
        "stsong",
        "宋",
        "fzss",
        "fzxbs",
        "mingliu",
        "notoserifcjk",
        "notoserifsc",
        "notoseriftc",
        "sourcehanserif",
        "adobesong",
    ]) {
        Some(Look::Song)
    } else if has(&[
        "pingfang",
        "heiti",
        "simhei",
        "黑",
        "yahei",
        "fzht",
        "hiraginosansgb",
        "notosanscjk",
        "notosanssc",
        "notosanstc",
        "sourcehansans",
        "dengxian",
        "jhenghei",
        "wenquanyi",
        "adobeheiti",
        "harmonyossans",
        "alibabapuhuiti",
        "misans",
    ]) {
        Some(Look::Hei)
    } else {
        None
    }
}

fn other_language(name: &str) -> bool {
    let name = key(name);
    [
        "mincho",
        "msgothic",
        "mspgothic",
        "msuigothic",
        "yugothic",
        "ipagothic",
        "ipaexgothic",
        "ipapgothic",
        "gothicbbb",
        "hygothic",
        "applegothic",
        "nanumgothic",
        "hiraginosans",
        "hiraginokaku",
        "hiraginomaru",
        "meiryo",
        "kozmin",
        "kozgo",
        "ryumin",
        "osaka",
        "yugo",
        "notosanscjkjp",
        "notoserifcjkjp",
        "sourcehansansjp",
        "sourcehanserifjp",
        "batang",
        "gulim",
        "dotum",
        "malgun",
        "nanum",
        "applesdgothic",
        "cjkkr",
    ]
    .iter()
    .any(|p| name.contains(p))
        && !name.contains("hiraginosansgb")
}

/// A name without its subset tag, spaces, hyphens and case.
fn key(name: &str) -> String {
    let name = match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
        _ => name,
    };
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | ',')).flat_map(char::to_lowercase).collect()
}

/// The faces of each look, regular then bold, best first, by PostScript name.
fn liked(look: Look, bold: bool) -> &'static [&'static str] {
    match (look, bold) {
        (Look::Song, false) => &["STSongti-SC-Regular", "STSong", "FZSSK--GBK1-0"],
        (Look::Song, true) => &["STSongti-SC-Bold", "FZXBSK--GBK1-0"],
        (Look::Hei, false) => &["HiraginoSansGB-W3", "STHeitiSC-Light", "FZHTK--GBK1-0"],
        (Look::Hei, true) => &["HiraginoSansGB-W6", "STHeitiSC-Medium", "FZHTK--GBK1-0"],
        (Look::Kai, false) => &["STKaitiSC-Regular", "STKaiti", "FZKTK--GBK1-0"],
        (Look::Kai, true) => &["STKaitiSC-Bold", "FZKTK--GBK1-0"],
        (Look::Fangsong, _) => &["STFangsong", "FZFSK--GBK1-0"],
    }
}

fn faces_of(catalogue: &[Installed], source: &str, serif: bool, bold: bool) -> Vec<&'static EmbeddedFace> {
    if other_language(source) {
        return Vec::new();
    }
    let look = look(source).unwrap_or(if serif { Look::Song } else { Look::Hei });
    let own = key(source);
    let same = catalogue.iter().filter(|f| !own.is_empty() && key(&f.name) == own);
    let like = liked(look, bold).iter().filter_map(|name| catalogue.iter().find(|f| f.name == *name));
    let mut faces: Vec<&'static EmbeddedFace> = Vec::new();
    // One is enough: a caller goes on to the bundled faces for what it lacks.
    if let Some(face) = same.chain(like).find_map(Installed::face) {
        faces.push(face);
    }
    faces
}

/// A face found in a font folder.
struct Installed {
    path: PathBuf,
    /// Where its table directory starts in the file.
    offset: u32,
    /// Its PostScript name.
    name: String,
    face: OnceLock<Option<&'static EmbeddedFace>>,
}

impl Installed {
    /// The face, read when first asked for and then kept for as long as the program runs. `None`
    /// if it can't be read or its permissions keep it out of documents.
    fn face(&self) -> Option<&'static EmbeddedFace> {
        *self.face.get_or_init(|| {
            let bytes = read_face(&self.path, self.offset).ok()??;
            crate::embedding::validate(&bytes).ok()?;
            let (family, style) = self.name.rsplit_once('-').unwrap_or((&self.name, ""));
            Some(Box::leak(Box::new(EmbeddedFace {
                family: family.to_owned().leak(),
                style: style.to_owned().leak(),
                scripts: &["Hans"],
                index: 0,
                bytes: bytes.leak(),
                role: None,
            })))
        })
    }
}

fn folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if cfg!(target_os = "macos") {
        folders.extend(std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Fonts")));
        folders.extend(["/Library/Fonts", "/System/Library/Fonts", "/System/Library/Fonts/Supplemental"].map(PathBuf::from));
    }
    folders
}

/// The faces in the font files directly in `folders`, in order.
fn catalogue(folders: &[PathBuf]) -> Vec<Installed> {
    const MAX_FILES: usize = 4096;
    let mut files = Vec::new();
    for folder in folders {
        let mut found: Vec<PathBuf> =
            std::fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).take(MAX_FILES).collect();
        found.retain(|p| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["ttf", "otf", "ttc", "otc"].contains(&e.to_ascii_lowercase().as_str()))
        });
        found.sort();
        files.extend(found);
    }
    files
        .iter()
        .take(MAX_FILES)
        .flat_map(|path| {
            names_in(path).unwrap_or_default().into_iter().map(|(offset, name)| Installed { path: path.clone(), offset, name, face: OnceLock::new() })
        })
        .collect()
}

/// A font file's bytes at `at`, `None` past its end.
fn read_at(file: &mut File, at: u64, len: usize) -> std::io::Result<Option<Vec<u8>>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::new();
    file.take(len as u64).read_to_end(&mut bytes)?;
    Ok((bytes.len() == len).then_some(bytes))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_be_bytes)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes)
}

/// A table as its directory lists it: tag, offset in the file, length.
type Table = ([u8; 4], u32, u32);

/// The tables of the face whose directory starts at `offset`.
fn tables(file: &mut File, offset: u32) -> std::io::Result<Option<Vec<Table>>> {
    let Some(count) = read_at(file, u64::from(offset) + 4, 2)?.and_then(|b| u16_at(&b, 0)) else { return Ok(None) };
    let Some(records) = read_at(file, u64::from(offset) + 12, usize::from(count) * 16)? else { return Ok(None) };
    let table = |r: &[u8; 16]| Some((r[..4].try_into().ok()?, u32_at(r, 8)?, u32_at(r, 12)?));
    Ok(records.as_chunks::<16>().0.iter().map(table).collect())
}

/// Each face in the file that a document may carry and that has outlines: where its directory
/// starts, and its PostScript name.
fn names_in(path: &Path) -> Option<Vec<(u32, String)>> {
    const MAX_NAMES: u32 = 1 << 20;
    let mut file = File::open(path).ok()?;
    let head = read_at(&mut file, 0, 12).ok()??;
    let starts = if head.starts_with(b"ttcf") {
        let count = u32_at(&head, 8)?.min(64) as usize;
        let list = read_at(&mut file, 12, count * 4).ok()??;
        (0..count).filter_map(|i| u32_at(&list, i * 4)).collect()
    } else {
        vec![0]
    };
    let mut found = Vec::new();
    for start in starts {
        let Ok(Some(tables)) = tables(&mut file, start) else { continue };
        let table = |tag: &[u8; 4]| tables.iter().find(|t| t.0 == *tag).copied();
        // A variable font's outlines are those of one style only, and Apple's `hvgl` can't be read.
        if (table(b"glyf").is_none() && table(b"CFF ").is_none()) || table(b"fvar").is_some() {
            continue;
        }
        let Some((_, at, _)) = table(b"OS/2") else { continue };
        let permitted = read_at(&mut file, u64::from(at) + 8, 2).ok().flatten().and_then(|b| u16_at(&b, 0)).is_some_and(permits);
        let Some((_, at, len)) = table(b"name").filter(|t| permitted && t.2 <= MAX_NAMES) else { continue };
        if let Some(name) = read_at(&mut file, u64::from(at), len as usize).ok().flatten().and_then(|b| postscript_name(&b)) {
            found.push((start, name));
        }
    }
    Some(found)
}

/// Whether OS/2 `fsType` lets a document that stays editable carry some of the font's glyphs:
/// installable or editable embedding, with subsetting allowed, and outlines.
fn permits(fs_type: u16) -> bool {
    const RIGHTS: u16 = 0x000f;
    const EDITABLE: u16 = 0x0008;
    const NO_SUBSET_OR_BITMAPS_ONLY: u16 = 0x0300;
    (fs_type & RIGHTS == 0 || fs_type & EDITABLE != 0) && fs_type & NO_SUBSET_OR_BITMAPS_ONLY == 0
}

/// The PostScript name (ID 6) in a `name` table, which is ASCII.
fn postscript_name(table: &[u8]) -> Option<String> {
    let strings = usize::from(u16_at(table, 4)?);
    let name = |i: usize| {
        let at = 6 + i * 12;
        (u16_at(table, at + 6)? == 6).then_some(())?;
        let (len, from) = (usize::from(u16_at(table, at + 8)?), strings + usize::from(u16_at(table, at + 10)?));
        // UTF-16 names have a zero before each ASCII byte.
        let name: String = table.get(from..from + len)?.iter().filter(|b| **b != 0).map(|b| char::from(*b)).collect();
        (!name.is_empty() && name.len() <= 63 && name.bytes().all(|b| b.is_ascii_graphic())).then_some(name)
    };
    (0..usize::from(u16_at(table, 2)?)).find_map(name)
}

/// The face whose directory starts at `offset`, as a font file of its own: a collection holds
/// several times what one of its faces needs.
fn read_face(path: &Path, offset: u32) -> std::io::Result<Option<Vec<u8>>> {
    const NEEDED: [&[u8; 4]; 10] = [b"CFF ", b"OS/2", b"cmap", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"name"];
    const MAX_FACE: u64 = 64 << 20;
    let mut file = File::open(path)?;
    let Some(mut tables) = tables(&mut file, offset)? else { return Ok(None) };
    tables.retain(|t| NEEDED.contains(&&t.0));
    tables.sort_by_key(|t| t.0);
    if tables.iter().map(|t| u64::from(t.2)).sum::<u64>() > MAX_FACE {
        return Ok(None);
    }
    let count = tables.len();
    let version: &[u8] = if tables.iter().any(|t| t.0 == *b"CFF ") { b"OTTO" } else { &[0, 1, 0, 0] };
    let mut out = version.to_vec();
    out.extend_from_slice(&u16::try_from(count).unwrap_or(0).to_be_bytes());
    // The search fields and checksums are for readers in hardware; nothing here reads them.
    out.extend_from_slice(&[0; 6]);
    let mut at = 12 + count * 16;
    for (tag, _, len) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&u32::try_from(at).unwrap_or(u32::MAX).to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        at += (*len as usize).next_multiple_of(4);
    }
    for (_, from, len) in &tables {
        let Some(bytes) = read_at(&mut file, u64::from(*from), *len as usize)? else { return Ok(None) };
        out.extend_from_slice(&bytes);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    static INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");

    /// `INTER` with `fsType` `rights` and the PostScript name `name` (as long as its own).
    fn font(rights: u16, name: &str) -> Vec<u8> {
        let mut bytes = INTER.to_vec();
        let table = |tag: &[u8]| {
            (0..usize::from(u16_at(INTER, 4).unwrap()))
                .map(|i| 12 + i * 16)
                .find(|at| INTER[*at..].starts_with(tag))
                .map(|at| u32_at(INTER, at + 8).unwrap() as usize)
                .unwrap()
        };
        let os2 = table(b"OS/2");
        bytes[os2 + 8..os2 + 10].copy_from_slice(&rights.to_be_bytes());
        // The name is there as UTF-16, and as ASCII too in some builds of the font.
        let wide = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
        let ascii = |s: &str| s.as_bytes().to_vec();
        let mut renamed = 0;
        for (own, new) in [(wide("Inter-Regular"), wide(name)), (ascii("Inter-Regular"), ascii(name))] {
            assert_eq!(own.len(), new.len());
            while let Some(at) = bytes.windows(own.len()).position(|w| w == own) {
                bytes[at..at + own.len()].copy_from_slice(&new);
                renamed += 1;
            }
        }
        assert!(renamed > 0);
        bytes
    }

    /// A collection of `fonts`, each with its table offsets counted from the start of the file.
    fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"ttcf\0\x01\0\0".to_vec();
        out.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
        let mut at = 12 + fonts.len() * 4;
        for font in fonts {
            out.extend_from_slice(&(at as u32).to_be_bytes());
            at += font.len();
        }
        for font in fonts {
            let (start, mut font) = (out.len() as u32, font.clone());
            for i in 0..usize::from(u16_at(&font, 4).unwrap()) {
                let field = 12 + i * 16 + 8;
                let moved = u32_at(&font, field).unwrap() + start;
                font[field..field + 4].copy_from_slice(&moved.to_be_bytes());
            }
            out.extend_from_slice(&font);
        }
        out
    }

    fn folder(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("halopdf-installed-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        files.iter().for_each(|(file, bytes)| std::fs::write(folder.join(file), bytes).unwrap());
        folder
    }

    #[test]
    fn a_face_is_found_by_name_and_read_out_of_its_collection() {
        let folder = folder(
            "found",
            &[
                ("a.ttc", collection(&[font(0, "Other-Regular"), font(8, "FZSSK--GBK1-0")])),
                ("b.txt", b"not a font".to_vec()),
                ("c.ttf", b"nor this".to_vec()),
            ],
        );
        let found = catalogue(std::slice::from_ref(&folder));
        assert_eq!(found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Other-Regular", "FZSSK--GBK1-0"]);
        let face = |source: &str, serif| faces_of(&found, source, serif, false).first().map(|f| f.family);
        assert_eq!(face("ABCDEF+Other-Regular", false), Some("Other"), "the font itself, whatever it looks like");
        assert_eq!(face("SimSun", false), Some("FZSSK--GBK1"), "one that looks like it");
        assert_eq!(face("SimHei", false), None, "and not one that doesn't");
        assert_eq!(face("Times-Roman", true), Some("FZSSK--GBK1"), "a serif font");
        assert_eq!(face("ABCDEF+ShipporiMincho-Regular", true), None, "a Japanese font has the Japanese faces");
        // Read out of the collection it draws what the font alone does.
        let alone = EmbeddedFace { bytes: INTER, ..*crate::document_latin_fonts(false)[0] };
        let read = faces_of(&found, "SimSun", false, false)[0];
        assert_eq!(crate::japanese_glyph_from(read, 'g').unwrap().contours, crate::japanese_glyph_from(&alone, 'g').unwrap().contours);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_face_a_document_may_not_carry_is_passed_over() {
        for (rights, usable) in [(0x0000, true), (0x0008, true), (0x000c, true), (0x0002, false), (0x0004, false), (0x0108, false), (0x0200, false)] {
            assert_eq!(permits(rights), usable, "{rights:#06x}");
        }
        let folder = folder("rights", &[("a.ttf", font(2, "FZSSK--GBK1-0"))]);
        assert!(catalogue(std::slice::from_ref(&folder)).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_is_looked_for_until_it_is_allowed() {
        assert!(stand_ins("STSongti-SC-Regular", true, false).is_empty());
    }

    #[test]
    fn a_name_says_how_the_font_looks() {
        for (name, expected) in [
            ("BAAAAA+STSongti-SC-Regular", Some(Look::Song)),
            ("SimSun", Some(Look::Song)),
            ("ABCDEF+NotoSerifCJKsc-Bold", Some(Look::Song)),
            ("PingFangSC-Semibold", Some(Look::Hei)),
            ("MicrosoftYaHei-Bold", Some(Look::Hei)),
            ("方正黑体简体", Some(Look::Hei)),
            ("KaiTi_GB2312", Some(Look::Kai)),
            ("LXGWWenKaiLite-Regular", Some(Look::Kai)),
            ("STFangsong", Some(Look::Fangsong)),
            ("仿宋_GB2312", Some(Look::Fangsong)),
            ("Helvetica", None),
            ("", None),
        ] {
            assert_eq!(look(name), expected, "{name}");
        }
        for (name, expected) in [
            ("HiraginoSans-W3", true),
            ("MS-PGothic", true),
            ("YuGothic-Medium", true),
            ("NotoSansCJKkr-Regular", true),
            ("HiraginoSansGB-W3", false),
            ("CenturyGothic", false),
        ] {
            assert_eq!(other_language(name), expected, "{name}");
        }
    }
}
