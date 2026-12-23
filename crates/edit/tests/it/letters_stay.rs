//! Changing a word changes that word: the other letters stay where they are, in the font and the codes
//! they were in, and letters the font hasn't got look like it. Pages are built the way Word, Chrome and
//! LaTeX write them, each with a part of a bundled font, and compared with what the whole font prints.

use std::collections::BTreeSet;
use std::process::Command;
use std::sync::Arc;

use halopdf_cos::{Document, SaveOptions, write_full};
use halopdf_edit::{BlockStyle, rewrite_block, text_blocks};
use halopdf_render::{PageRenderer, RenderRequest};

static INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Writer {
    /// A simple TrueType font in WinAnsi codes, with a width of 0 for the letters left out.
    Word,
    /// A composite font whose codes are glyph numbers, and a `ToUnicode` for those it has.
    Chrome,
    /// A Type 1 font whose encoding and widths cover letters that were left out, and no space.
    Latex,
}

pub(super) const WRITERS: [Writer; 3] = [Writer::Word, Writer::Chrome, Writer::Latex];
pub(super) const ROWS: [&str; 3] =
    ["The committee met on Monday and will read", "the yearly report. Two of its members, Tara", "and Wyatt, had asked for more time."];
pub(super) const SIZE: f64 = 20.0;
pub(super) const LEADING: f64 = 26.0;

fn u16_at(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u16_at(bytes, at) << 16 | u16_at(bytes, at + 2)
}

fn table(tag: &[u8]) -> usize {
    (0..u16_at(INTER, 4)).map(|i| 12 + i * 16).find(|at| INTER[*at..].starts_with(tag)).map(|at| u32_at(INTER, at + 8)).unwrap()
}

/// The number of `c`'s glyph.
pub(super) fn glyph_number(c: char) -> usize {
    let cmap = table(b"cmap");
    let sub = (0..u16_at(INTER, cmap + 2)).map(|i| cmap + u32_at(INTER, cmap + 4 + i * 8 + 4)).find(|at| u16_at(INTER, *at) == 4).unwrap();
    let (code, segments) = (u32::from(c) as usize, u16_at(INTER, sub + 6) / 2);
    let field = |row: usize, i: usize| sub + 14 + row * segments * 2 + usize::from(row > 0) * 2 + i * 2;
    let i = (0..segments).find(|i| u16_at(INTER, field(0, *i)) >= code).unwrap();
    let (start, delta, offset) = (u16_at(INTER, field(1, i)), u16_at(INTER, field(2, i)), u16_at(INTER, field(3, i)));
    assert!(start <= code, "{c}");
    let glyph = if offset == 0 { code } else { u16_at(INTER, field(3, i) + offset + (code - start) * 2) };
    (glyph + delta) % 65536
}

/// The font with nothing in the glyphs `chars` doesn't use.
pub(super) fn subset(chars: &str) -> Vec<u8> {
    let (glyf, loca, long) = (table(b"glyf"), table(b"loca"), u16_at(INTER, table(b"head") + 50) == 1);
    let count = u16_at(INTER, table(b"maxp") + 4);
    let start = |i: usize| if long { u32_at(INTER, loca + i * 4) } else { u16_at(INTER, loca + i * 2) * 2 };
    let mut keep = BTreeSet::new();
    let mut left: Vec<usize> = chars.chars().map(glyph_number).collect();
    while let Some(glyph) = left.pop() {
        if !keep.insert(glyph) || start(glyph) == start(glyph + 1) || u16_at(INTER, glyf + start(glyph)) < 0x8000 {
            continue;
        }
        // Made of others, whose numbers follow.
        let mut at = glyf + start(glyph) + 10;
        loop {
            let flags = u16_at(INTER, at);
            left.push(u16_at(INTER, at + 2));
            at += 4 + if flags & 1 != 0 { 4 } else { 2 } + [0, 2, 4, 8][[0x8, 0x40, 0x80].iter().position(|f| flags & f != 0).map_or(0, |i| i + 1)];
            if flags & 0x20 == 0 {
                break;
            }
        }
    }
    let mut bytes = INTER.to_vec();
    for i in 0..count {
        // An empty glyph ends where it starts, which is where the next one that stays does.
        let at = start(keep.range(i..).next().copied().unwrap_or(count));
        if long {
            bytes[loca + i * 4..loca + i * 4 + 4].copy_from_slice(&(at as u32).to_be_bytes());
        } else {
            bytes[loca + i * 2..loca + i * 2 + 2].copy_from_slice(&((at / 2) as u16).to_be_bytes());
        }
    }
    bytes
}

fn width(c: char) -> f64 {
    (halopdf_fonts::glyph_at(INTER, 0, &[], c).unwrap().width * 1000.0).round()
}

/// The names Adobe gives the characters used here.
fn name(c: char) -> String {
    match c {
        '.' => "period".into(),
        ',' => "comma".into(),
        'ü' => "udieresis".into(),
        c => c.into(),
    }
}

fn encrypted(plain: &[u8], mut key: u16) -> Vec<u8> {
    let mut out = Vec::new();
    for b in [0u8; 4].iter().chain(plain) {
        let c = b ^ (key >> 8) as u8;
        key = (u16::from(c).wrapping_add(key)).wrapping_mul(52845).wrapping_add(22719);
        out.push(c);
    }
    out
}

/// A Type 1 program with the letters `chars`, and the lengths of its three parts.
fn type1(font: &str, chars: &str) -> (Vec<u8>, [usize; 3]) {
    let number = |v: f64, out: &mut Vec<u8>| {
        out.push(255);
        out.extend_from_slice(&(v as i32).to_be_bytes());
    };
    let glyph = |c: Option<char>| {
        let mut out = Vec::new();
        let outline = c.map(|c| halopdf_fonts::glyph_at(INTER, 0, &[], c).unwrap());
        number(0.0, &mut out);
        number(outline.as_ref().map_or(500.0, |g| (g.width * 1000.0).round()), &mut out);
        out.push(13);
        let mut at = [0.0, 0.0];
        for contour in outline.iter().flat_map(|g| &g.contours) {
            for (i, p) in contour.iter().enumerate() {
                let p = p.map(|v| (v * 1000.0).round());
                number(p[0] - at[0], &mut out);
                number(p[1] - at[1], &mut out);
                out.push(if i == 0 { 21 } else { 5 });
                at = p;
            }
            out.push(9);
        }
        out.push(14);
        encrypted(&out, 4330)
    };
    let clear = format!(
        "%!PS-AdobeFont-1.0: {font} 1.0\n11 dict begin\n/FontName /{font} def\n/PaintType 0 def\n/FontType 1 def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/Encoding StandardEncoding def\n/FontBBox {{-500 -500 2000 1500}} readonly def\ncurrentdict end\ncurrentfile eexec\n"
    );
    let mut private = b"dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n/ND {noaccess def} executeonly def\n/NP {noaccess put} executeonly def\n/BlueValues [] def\n/MinFeature {16 16} def\n/password 5839 def\n/lenIV 4 def\n/Subrs 0 array\nND\n".to_vec();
    let letters: BTreeSet<char> = chars.chars().filter(|c| *c != ' ').collect();
    private.extend(format!("2 index /CharStrings {} dict dup begin\n", letters.len() + 1).bytes());
    for c in std::iter::once(None).chain(letters.into_iter().map(Some)) {
        let program = glyph(c);
        private.extend(format!("/{} {} RD ", c.map_or(".notdef".into(), name), program.len()).bytes());
        private.extend(program);
        private.extend(b" ND\n");
    }
    private.extend(b"end\nend\nreadonly put\nnoaccess put\ndup /FontName get exch definefont pop\nmark currentfile closefile\n");
    let private = encrypted(&private, 55665);
    let zeros = format!("{}cleartomark\n", format!("{}\n", "0".repeat(64)).repeat(8));
    let lengths = [clear.len(), private.len(), zeros.len()];
    ([clear.into_bytes(), private, zeros.into_bytes()].concat(), lengths)
}

fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    [format!("<< {entries} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat()
}

/// The objects from number 5 on of the font `font` as `writer` embeds it, with the letters `chars`.
fn font_objects(writer: Writer, font: &str, chars: &str) -> Vec<Vec<u8>> {
    let descriptor = |file: &str| {
        format!("<< /Type /FontDescriptor /FontName /{font} /Flags 32 /FontBBox [-500 -500 2000 1500] /ItalicAngle 0 /Ascent 969 /Descent -242 /CapHeight 727 /StemV 80 /{file} 7 0 R >>").into_bytes()
    };
    let code_width = |code: u8, all: bool| {
        let c = if code == 252 { 'ü' } else { char::from(code) };
        if chars.contains(c) || (all && (c.is_ascii_alphabetic() || c == 'ü')) { width(c) } else { 0.0 }
    };
    let widths = |all: bool| (32..=252u8).map(|code| format!("{} ", code_width(code, all))).collect::<String>();
    match writer {
        Writer::Word => vec![
            format!("<< /Type /Font /Subtype /TrueType /BaseFont /{font} /FirstChar 32 /LastChar 252 /Widths [{}] /Encoding /WinAnsiEncoding /FontDescriptor 6 0 R >>", widths(false)).into_bytes(),
            descriptor("FontFile2"),
            stream("", &subset(chars)),
        ],
        Writer::Chrome => {
            let used: BTreeSet<char> = chars.chars().collect();
            let list: String = used.iter().map(|c| format!("{} [{}] ", glyph_number(*c), width(*c))).collect();
            let unicode: String = used.iter().map(|c| format!("<{:04X}> <{:04X}>\n", glyph_number(*c), u32::from(*c))).collect();
            let cmap = format!("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{} beginbfchar\n{unicode}endbfchar\nendcmap\nend\nend", used.len());
            vec![
                format!("<< /Type /Font /Subtype /Type0 /BaseFont /{font} /Encoding /Identity-H /DescendantFonts [8 0 R] /ToUnicode 9 0 R >>").into_bytes(),
                descriptor("FontFile2"),
                stream("", &subset(chars)),
                format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{font} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /CIDToGIDMap /Identity /DW 0 /W [{list}] /FontDescriptor 6 0 R >>").into_bytes(),
                stream("", cmap.as_bytes()),
            ]
        }
        Writer::Latex => {
            let names: String = (33..=126u8).filter(|c| c.is_ascii_alphabetic() || matches!(c, b'.' | b',')).map(|c| format!("{c} /{} ", name(char::from(c)))).collect();
            let (program, [a, b, c]) = type1(font.split_once('+').unwrap().1, chars);
            vec![
                format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /FirstChar 32 /LastChar 252 /Widths [{}] /Encoding << /Type /Encoding /Differences [{names} 252 /udieresis] >> /FontDescriptor 6 0 R >>", widths(true)).into_bytes(),
                descriptor("FontFile"),
                stream(&format!("/Length1 {a} /Length2 {b} /Length3 {c}"), &program),
            ]
        }
    }
}

/// How much closer than their advances these letters stand, in thousandths of the size.
fn kern(a: char, b: char) -> i32 {
    match (a, b) {
        ('T', 'w' | 'a') => 90,
        ('W', 'y') => 40,
        ('r' | 'y' | 't', '.' | ',') => 60,
        _ => 0,
    }
}

/// `text` as the operand of a `TJ`; `by` more in each space.
fn array(writer: Writer, text: &str, by: f64) -> String {
    let mut out = String::from("[");
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        match (writer, c) {
            (Writer::Latex, ' ') => out.push_str(&format!("{} ", -width(' ') - by)),
            (Writer::Chrome, c) => out.push_str(&format!("<{:04X}> ", glyph_number(*c))),
            (_, c) => out.push_str(&format!("<{:02X}> ", halopdf_fonts::win_ansi(c.encode_utf8(&mut [0; 4]))[0])),
        }
        if *c == ' ' && writer != Writer::Latex && by != 0.0 {
            out.push_str(&format!("{} ", -by));
        }
        if let Some(k) = chars.get(i + 1).map(|b| kern(*c, *b)).filter(|k| *k != 0) {
            out.push_str(&format!("{k} "));
        }
    }
    out + "] TJ\n"
}

/// A page with `rows` below one another; `turned` says how it is turned (`cm` operands).
pub(super) struct Page<'a> {
    pub(super) writer: Writer,
    pub(super) font: &'a str,
    /// The letters its font has.
    pub(super) chars: &'a str,
    pub(super) turned: &'a str,
    /// How much wider each row's spaces are.
    pub(super) spread: [f64; 3],
}

pub(super) const UPRIGHT: &str = "1 0 0 1 0 0";

impl Page<'_> {
    pub(super) fn new(writer: Writer) -> Page<'static> {
        Page { writer, font: "ABCDEF+HalopdfTst-Rg", chars: "", turned: UPRIGHT, spread: [0.0; 3] }
    }

    pub(super) fn show(&self, rows: &[&str]) -> Vec<u8> {
        let chars = if self.chars.is_empty() { rows.concat() } else { self.chars.to_owned() };
        let mut content = format!("q {} cm\n", self.turned);
        // LaTeX moves from row to row in one text object, the others start each at its place.
        if self.writer == Writer::Latex {
            content.push_str(&format!("BT /F1 {SIZE} Tf 60 700 Td "));
        }
        for (i, row) in rows.iter().enumerate() {
            let shown = array(self.writer, row, self.spread.get(i).copied().unwrap_or(0.0));
            content.push_str(&match self.writer {
                Writer::Latex if i == 0 => shown,
                Writer::Latex => format!("0 -{LEADING} Td {shown}"),
                _ => format!("BT /F1 {SIZE} Tf 1 0 0 1 60 {} Tm {shown}ET\n", 700.0 - LEADING * i as f64),
            });
        }
        content.push_str(if self.writer == Writer::Latex { "ET\nQ" } else { "Q" });
        let mut objects = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
            stream("", content.as_bytes()),
        ];
        objects.extend(font_objects(self.writer, self.font, &chars));
        let (mut out, mut offsets) = (b"%PDF-1.7\n".to_vec(), Vec::new());
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(&[format!("{} 0 obj\n", i + 1).as_bytes(), body, b"\nendobj\n"].concat());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        offsets.iter().for_each(|o| out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()));
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
        out
    }
}

/// Pixels to a point.
pub(super) const SCALE: f64 = 2.0;

pub(super) struct Print {
    width: usize,
    pixels: Vec<[u8; 3]>,
}

/// A part of the page before it is turned: from `x0` to `x1` on row `row`, or the row in place of another.
pub(super) type Part = (f64, f64, f64);

impl Print {
    pub(super) fn of(bytes: Vec<u8>) -> Print {
        let page =
            PageRenderer::new(Arc::new(bytes), Default::default()).render(RenderRequest { page: 0, scale: SCALE as f32, ..Default::default() });
        Print { width: page.width as usize, pixels: page.rgba.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect() }
    }

    /// The pixels of `part` of a page turned by `turned`, row by row as they are read.
    pub(super) fn part(&self, (x0, x1, row): Part, turned: &str) -> Vec<[u8; 3]> {
        let base = 700.0 - LEADING * row;
        let mut out = Vec::new();
        for y in 0..(LEADING * SCALE) as usize {
            for x in (x0 * SCALE) as usize..(x1 * SCALE) as usize {
                let (x, y) = ((x as f64 + 0.5) / SCALE, base + 19.0 - (y as f64 + 0.5) / SCALE);
                let (x, y) = if turned == UPRIGHT { (x, y) } else { (760.0 - y, x) };
                out.push(self.pixels[((800.0 - y) * SCALE) as usize * self.width + (x * SCALE) as usize]);
            }
        }
        out
    }
}

/// How many pixels differ by more than `least`.
pub(super) fn differ(a: &[[u8; 3]], b: &[[u8; 3]], least: u8) -> usize {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > least)).count()
}

/// How far `a` is from `b`, as a share of the ink of `b`.
fn apart(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    let sum = |values: &mut dyn Iterator<Item = u8>| values.map(f64::from).sum::<f64>();
    let ink = sum(&mut b.iter().map(|p| 255 - p[0]));
    sum(&mut a.iter().zip(b).map(|(a, b)| a[0].abs_diff(b[0]))) / ink
}

/// The room `text` takes, in points.
pub(super) fn advance(text: &str, by: f64) -> f64 {
    let chars: Vec<char> = text.chars().collect();
    let kerns: i32 = chars.windows(2).map(|p| kern(p[0], p[1])).sum();
    (chars.iter().map(|c| width(*c) + if *c == ' ' { by } else { 0.0 }).sum::<f64>() - f64::from(kerns)) * SIZE / 1000.0
}

/// The page with `old` changed to `new`, what the edit says, and the text the page has then.
fn edited(page: Vec<u8>, old: &str, new: &str) -> (Vec<u8>, Option<String>, String) {
    let mut doc = Document::open(Arc::new(page)).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    let draft = blocks[0].editor_text.replacen(old, new, 1);
    assert_ne!(draft, blocks[0].editor_text);
    let told = rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap().substituted;
    let saved = write_full(&doc, &SaveOptions::default()).unwrap();
    let read = text_blocks(&Document::open(Arc::new(saved.clone())).unwrap(), 0).unwrap();
    (saved, told, read.iter().map(|b| b.text.clone()).collect::<Vec<_>>().join(" | "))
}

/// Changes Monday to Zürich, letters no page has, and compares with the same page printed in the whole
/// font: nothing else may change, and what follows on the row moves on by the difference. Returns what
/// the edit said and how far the new word is from the font's own.
fn monday_to_zurich(writer: Writer, turned: &'static str) -> (Option<String>, f64) {
    let rows = ROWS;
    let all = rows.concat() + "Zürich";
    let new = rows[0].replace("Monday", "Zürich");
    let page = Page { turned, ..Page::new(writer) };
    let was = Print::of(page.show(&rows));
    let whole = Print::of(Page { turned, chars: &all, ..Page::new(writer) }.show(&[&new, rows[1], rows[2]]));
    let (saved, told, text) = edited(page.show(&rows), "Monday", "Zürich");
    let is = Print::of(saved);
    let case = format!("{writer:?} {turned}");
    assert_eq!(text, [&new, rows[1], rows[2]].join(" "), "{case}");
    let word = 60.0 + advance("The committee met on ", 0.0);
    let end = word + advance("Zürich", 0.0);
    let same = |a: &Print, b: &Print, part: Part, least: u8, what: &str| {
        assert_eq!(differ(&a.part(part, turned), &b.part(part, turned), least), 0, "{case}: {what}");
    };
    same(&was, &is, (0.0, word - 1.0, 0.0), 0, "the letters before the word");
    same(&was, &is, (0.0, 590.0, 1.0), 0, "the second row");
    same(&was, &is, (0.0, 590.0, 2.0), 0, "the third row");
    if told.is_none() {
        same(&whole, &is, (end + 1.0, 590.0, 0.0), 40, "the letters after the word");
    }
    (told, apart(&is.part((word - 1.0, end + 1.0, 0.0), turned), &whole.part((word - 1.0, end + 1.0, 0.0), turned)))
}

pub(super) const TURNED: &str = "0 1 -1 0 760 0";

#[test]
fn letters_no_font_here_has_come_in_a_standard_one_and_the_rest_stays() {
    for writer in WRITERS {
        for turned in [UPRIGHT, TURNED] {
            let (told, apart) = monday_to_zurich(writer, turned);
            assert_eq!(told.as_deref(), Some("Helvetica"), "{writer:?}");
            println!("{writer:?} {turned}: Helvetica's Z and ü in the word: {apart:.3} of its ink");
            assert!(apart > 0.0 && apart < 1.2, "the word is there: {apart}");
        }
    }
}

pub(super) const CHILD: &str = "HALOPDF_TEST_LETTERS";

/// What is installed is looked up once for the whole process, so each of these runs in one of its own,
/// with a home folder that has the font under `name`.
pub(super) fn with_installed(name: &str, test: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let home = std::env::temp_dir().join(format!("halopdf-letters-{}-{name}", std::process::id()));
    std::fs::create_dir_all(home.join("Library/Fonts")).unwrap();
    let mut bytes = INTER.to_vec();
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    for (own, new) in [(wide("Inter-Regular"), wide(name)), (b"Inter-Regular".to_vec(), name.as_bytes().to_vec())] {
        assert_eq!(own.len(), new.len());
        while let Some(at) = bytes.windows(own.len()).position(|w| w == own) {
            bytes[at..at + own.len()].copy_from_slice(&new);
        }
    }
    std::fs::write(home.join("Library/Fonts/test.ttf"), bytes).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, name)
        .env("HALOPDF_SYSTEM_FONTS", "1")
        .env("HOME", &home)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success() && out.contains("1 passed"), "{out}{}", String::from_utf8_lossy(&child.stderr));
    print!("{out}");
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn letters_the_page_lacks_come_from_the_installed_font() {
    with_installed("HalopdfTst-Rg", "letters_stay::in_a_process_with_the_font");
}

/// Not the page's font by its name, but the most like it of those installed.
#[test]
fn letters_the_page_lacks_come_from_the_installed_font_most_like_it() {
    with_installed("Arial-Regular", "letters_stay::in_a_process_with_the_font");
}

/// The work of the two tests above; started by itself it has nothing to do.
#[test]
fn in_a_process_with_the_font() {
    let Ok(installed) = std::env::var(CHILD) else { return };
    halopdf_fonts::installed::allow();
    for writer in WRITERS {
        for turned in [UPRIGHT, TURNED] {
            let (told, apart) = monday_to_zurich(writer, turned);
            println!("{writer:?} {turned}: the new word is {apart:.3} of its ink from the font's own");
            match installed.as_str() {
                "HalopdfTst-Rg" => assert_eq!(told, None, "its own font, so there is nothing to tell"),
                _ => assert_eq!(told.as_deref(), Some("Arial Type3")),
            }
            assert!(apart < 0.08, "{writer:?}: {apart}");
        }
    }
}

/// A row that gets longer than the column goes on in a row of its own. The rows below move down as they
/// are, and all letters keep their shape and what stands between them.
#[test]
fn a_row_without_room_goes_on_below_and_no_letter_changes() {
    let new = "Monday, on Tara or on Wyatt";
    for writer in WRITERS {
        for turned in [UPRIGHT, TURNED] {
            for even in [false, true] {
                let edge = advance(ROWS[1], 0.0) + 15.0;
                let spread = |row: &str| (edge - advance(row, 0.0)) / row.matches(' ').count() as f64 / SIZE * 1000.0;
                let spreads = if even { [spread(ROWS[0]), spread(ROWS[1]), 0.0] } else { [0.0; 3] };
                let page = Page { turned, spread: spreads, ..Page::new(writer) }.show(&ROWS);
                let was = Print::of(page.clone());
                let (saved, told, text) = edited(page, "Monday", new);
                let case = format!("{writer:?} {turned} {even}");
                assert_eq!((told, text), (None, ROWS.join(" ").replace("Monday", new)), "{case}");
                let is = Print::of(saved);
                for row in [1.0, 2.0] {
                    let (a, b) = (was.part((0.0, 590.0, row), turned), is.part((0.0, 590.0, row + 1.0), turned));
                    // The renderer rounds a place 26 points lower a little differently.
                    assert_eq!(differ(&a, &b, 1), 0, "{case}: row {row} is as it was, one row down");
                }
                if !even {
                    let before = (0.0, 60.0 + advance("The committee met on Monday", 0.0) - 1.0, 0.0);
                    assert_eq!(differ(&was.part(before, turned), &is.part(before, turned), 0), 0, "{case}: the letters before the change");
                }
            }
        }
    }
}

/// Justified with a word that makes its row too long, a paragraph fills its rows again; the letters it
/// had stay in their font, those it hadn't are the only ones in another.
#[test]
fn a_paragraph_justified_with_a_longer_word_fills_its_rows() {
    for writer in WRITERS {
        let mut doc = Document::open(Arc::new(Page::new(writer).show(&ROWS))).unwrap();
        let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("Monday and", "Monday or Zürich and");
        let style = BlockStyle { align: Some(halopdf_edit::Align::Justify), ..Default::default() };
        let told = rewrite_block(&mut doc, 0, 0, Some(&draft), &style).unwrap().substituted;
        assert_eq!(told.as_deref(), Some("Helvetica"), "{writer:?}");
        let blocks = text_blocks(&doc, 0).unwrap();
        assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), [draft.replace('\n', " ")], "{writer:?}");
        let lines = halopdf_edit::text_lines(&doc, 0).unwrap();
        assert!(lines.iter().all(|l| l.font == "F1"), "{writer:?}: {lines:?}");
        let ends: Vec<f64> = lines.iter().map(|l| l.rect[2]).collect();
        let (last, full) = ends.split_last().unwrap();
        assert!(full.len() == 3 && full.iter().all(|end| (end - full[0]).abs() < 1.0) && *last < full[0] - 20.0, "{writer:?}: {ends:?}");
    }
}

/// A centred heading with no room for its words goes on in a row below, both with their middle where its
/// middle was, and its letters are as they were, kerning and all.
#[test]
fn a_centred_heading_without_room_goes_on_below_around_its_middle() {
    const HEADING: &str = "Two Wyatts, Tara";
    let more = " and some of the others on the committee who had asked for more time";
    for writer in WRITERS {
        let left = 300.0 - 0.5 * advance(HEADING, 0.0);
        let chars = [HEADING, more].concat();
        // The page moves its content instead of its text, which starts at 60.
        let turned = format!("1 0 0 1 {} 0", left - 60.0);
        let show = |rows: &[&str], left: f64| Page { chars: &chars, turned: &format!("1 0 0 1 {} 0", left - 60.0), ..Page::new(writer) }.show(rows);
        let page = Page { chars: &chars, turned: &turned, ..Page::new(writer) }.show(&[HEADING]);
        let (saved, told, text) = edited(page, HEADING, &chars);
        assert_eq!((told, text.as_str()), (None, chars.as_str()), "{writer:?}");
        let doc = Document::open(Arc::new(saved.clone())).unwrap();
        let lines = halopdf_edit::text_lines(&doc, 0).unwrap();
        assert_eq!(lines.len(), 2, "{writer:?}: {lines:?}");
        let is = Print::of(saved);
        for (row, line) in lines.iter().enumerate() {
            let text = line.text.trim_end();
            let own = 300.0 - 0.5 * advance(text, 0.0);
            assert!((line.ink.first().unwrap()[0] - own).abs() < 0.01, "{writer:?}: {text:?} starts at {:?}, not {own}", line.ink);
            assert!(own > 35.0, "{text:?} is inside the margins");
            // As the row alone is printed there.
            let alone = Print::of(show(&[text], own));
            let (a, b) = (is.part((10.0, 590.0, row as f64 * 1.2 * SIZE / LEADING), UPRIGHT), alone.part((10.0, 590.0, 0.0), UPRIGHT));
            // A row put in below a single one is 1.2 times the size down: whole pixels here.
            assert!(apart(&a, &b) < 0.02, "{writer:?}: {text:?} is {} of its ink from the row alone", apart(&a, &b));
        }
    }
}
