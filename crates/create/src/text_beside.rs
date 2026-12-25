//! Text set on pages in Helvetica with the faces beside it that draw what Helvetica lacks: Chinese, Japanese and Korean,
//! Thai, and Greek and Cyrillic among them, as Add text draws them (`halopdf_fonts::shaped_text`). Only the glyphs the
//! text uses are in the document, once for every page.
//!
//! Lines whose words are parted by several spaces or tabs, or that draw a table with lines, are columns: they are set on a
//! grid as a fixed-pitch font sets them, a Chinese character as wide as two letters, so that what stood in columns in
//! the file still does.

use std::cell::RefCell;
use std::collections::HashMap;

use halopdf_cos::{Dict, Document, Object};
use halopdf_fonts::shaped_text::{CJK_REACH, Fallback, Piece, ShapedFonts, clusters, joins_previous};
use halopdf_fonts::{ShapedCluster, has_kana, helvetica_width, is_hangul, is_wide, literal, shaped_glyph, win_ansi, wrap_with};

use crate::{CreateError, Pages};

/// The distance between tab stops in columns, as editors and terminals set them.
const TAB: usize = 8;
/// The least a table is reduced to fit the width of the page; a wider one is broken into rows.
const LEAST_TABLE: f64 = 0.6;
/// The room of a line: Chinese fills its em box, so it takes more than Helvetica's 1.25.
const LEADING: f64 = 1.5;

/// The language a paragraph's characters say it is in, which its faces follow.
#[derive(Clone, Copy, PartialEq)]
enum Language {
    /// Neither of the others.
    Chinese,
    Japanese,
    Korean,
}

impl Language {
    fn of(line: &str) -> Self {
        if line.chars().any(is_hangul) {
            Self::Korean
        } else if has_kana(line) {
            Self::Japanese
        } else {
            Self::Chinese
        }
    }
}

/// The faces beside Helvetica for the paragraphs of each language: a Chinese text keeps its look though a line of it quotes
/// Japanese or Korean.
struct Faces {
    chinese: Fallback,
    japanese: Fallback,
    korean: Fallback,
}

impl Faces {
    fn new(text: &str) -> Self {
        let of = |language: Language| {
            let lines: String = text.split(['\n', '\r', '\u{c}']).filter(|line| Language::of(line) == language).collect();
            Fallback::new(&lines, true, true, true)
        };
        Self { chinese: of(Language::Chinese), japanese: of(Language::Japanese), korean: of(Language::Korean) }
    }

    fn of(&self, language: Language) -> &Fallback {
        match language {
            Language::Chinese => &self.chinese,
            Language::Japanese => &self.japanese,
            Language::Korean => &self.korean,
        }
    }
}

/// A line of a page, of a paragraph in a language.
struct Row {
    line: String,
    language: Language,
    /// Set in columns.
    grid: Option<Grid>,
}

/// How a row in columns is set: at this share of the text's size, its characters outside ASCII as wide as Chinese or not.
#[derive(Clone, Copy)]
struct Grid {
    scale: f64,
    wide: bool,
}

/// The columns `c` takes: two for Chinese, and with `wide`, for what a Chinese font makes as wide ("—", "①", "─").
fn columns(c: char, wide: bool) -> usize {
    if joins_previous(c) {
        0
    } else if is_wide(c) || wide && !c.is_ascii() && !matches!(c, '\u{a0}' | '\u{ff61}'..='\u{ffdc}' | '\u{0e00}'..='\u{0e7f}') {
        2
    } else {
        1
    }
}

fn width_of(line: &str, wide: bool) -> usize {
    line.chars().map(|c| columns(c, wide)).sum()
}

/// `line` with its tabs as spaces up to the next stop.
fn without_tabs(line: &str, wide: bool) -> String {
    let (mut out, mut at) = (String::with_capacity(line.len()), 0);
    for c in line.chars() {
        if c == '\t' {
            let stop = (at / TAB + 1) * TAB;
            out.extend(std::iter::repeat_n(' ', stop - at));
            at = stop;
        } else {
            out.push(c);
            at += columns(c, wide);
        }
    }
    out
}

/// The lines, corners and crossings a table is drawn with.
fn is_table_line(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{257f}')
}

/// Whether `line` is laid out in columns: a tab or several spaces between its words, or the lines of a drawn table.
fn in_columns(line: &str) -> bool {
    let words = line.trim();
    words.contains('\t') || words.contains("  ") || words.chars().any(is_table_line)
}

/// The rows of `block`, lines without an empty one among them, in columns at most `most` wide.
fn table(block: &[&str], most: usize) -> Vec<Row> {
    // Whether the characters both kinds of font have are as wide as Chinese here: whichever makes the lines more alike.
    let widths = |wide: bool| {
        let mut widths: Vec<usize> = block.iter().map(|l| width_of(without_tabs(l, wide).trim_end(), wide)).collect();
        widths.sort_unstable();
        widths.dedup();
        widths
    };
    let (narrow, broad) = (widths(false), widths(true));
    let wide = broad.len() < narrow.len() || broad.len() == narrow.len() && block.iter().any(|l| l.chars().any(is_wide));
    let widest = if wide { broad } else { narrow }.last().copied().unwrap_or(0).max(1);
    let scale = (most as f64 / widest as f64).clamp(LEAST_TABLE, 1.0);
    let most = (most as f64 / scale + 1e-6).floor() as usize;
    let grid = Some(Grid { scale, wide });
    let mut rows = Vec::new();
    for line in block {
        let (mut row, mut at, language) = (String::new(), 0, Language::of(line));
        for c in without_tabs(line, wide).trim_end().chars() {
            let taken = columns(c, wide);
            if at + taken > most.max(2) {
                rows.push(Row { line: std::mem::take(&mut row), language, grid });
                at = 0;
            }
            row.push(c);
            at += taken;
        }
        rows.push(Row { line: row, language, grid });
    }
    rows
}

/// The rows of `page`, a text without a page break, at `size` in `width` points.
fn rows(page: &str, size: f64, width: f64, measure: impl Fn(Language, &str, f64) -> f64) -> Vec<Row> {
    let mut out = Vec::new();
    let lines: Vec<&str> = page.split(['\n', '\r']).collect();
    for block in lines.chunk_by(|a, b| a.trim().is_empty() == b.trim().is_empty()) {
        // One line with a wide space in it is text; columns take two.
        if block.iter().filter(|l| in_columns(l)).count() >= 2 {
            out.extend(table(block, (width / (size / 2.0) + 1e-6).floor() as usize));
            continue;
        }
        for line in block {
            let language = Language::of(line);
            let wrapped = wrap_with(&line.replace('\t', "    "), size, width, |s, size| measure(language, s, size));
            out.extend(wrapped.into_iter().map(|line| Row { line, language, grid: None }));
        }
    }
    out
}

fn n(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// The operators that show a row of columns from `x` on baseline `y`: Courier's letters narrowed to a column, and each
/// character of a face of its own, or as wide as one, in the middle of its columns.
fn show_columns(out: &mut Vec<u8>, pieces: &[Piece], shaped: &ShapedFonts, [x, y]: [f64; 2], size: f64, wide: bool) {
    let column = size / 2.0;
    // Courier's letters are 0.6 em wide.
    let narrow = 0.5 / 0.6;
    let mut at = 0;
    for piece in pieces {
        match piece {
            Piece::Latin(text) => {
                let mut rest = text.as_str();
                while let Some(first) = rest.chars().next() {
                    let taken = columns(first, wide);
                    let end = if taken == 1 { rest.find(|c| columns(c, wide) != 1).unwrap_or(rest.len()) } else { first.len_utf8() };
                    let (run, more) = rest.split_at(end);
                    let left = x + (at as f64 + (taken as f64 - 1.0) / 2.0) * column;
                    out.extend(format!("/F2 {} Tf {} 0 0 1 {} {} Tm ", n(size), n(narrow), n(left), n(y)).bytes());
                    out.extend(literal(&win_ansi(run)));
                    out.extend_from_slice(b" Tj\n");
                    at += width_of(run, wide);
                    rest = more;
                }
            }
            Piece::Shaped(run) => {
                for cluster in run {
                    let taken = width_of(&cluster.text, wide);
                    let (room, own) = (taken as f64 * column, cluster.advance * size);
                    let squeeze = if own > room && own > 0.0 { room / own } else { 1.0 };
                    // The lines of a table reach those of the rows above and below it.
                    let stretch = if cluster.text.chars().all(is_table_line) { LEADING } else { 1.0 };
                    let rise = (1.0 - stretch) * (CJK_REACH[0] + CJK_REACH[1]) / 2.0 * size;
                    if let Some((font, code)) = shaped.code(cluster) {
                        let left = x + at as f64 * column + (room - own * squeeze) / 2.0;
                        out.extend(format!("/{font} {} Tf {} 0 0 {} {} {} Tm ", n(size), n(squeeze), n(stretch), n(left), n(y + rise)).bytes());
                        out.extend(literal(&[code]));
                        out.extend_from_slice(b" Tj\n");
                    }
                    at += taken;
                }
            }
        }
    }
}

/// A standard font in WinAnsiEncoding.
fn standard(name: &str) -> Object {
    let mut font = Dict::new();
    font.set(b"Type".to_vec(), Object::name("Font"));
    font.set(b"Subtype".to_vec(), Object::name("Type1"));
    font.set(b"BaseFont".to_vec(), Object::name(name));
    font.set(b"Encoding".to_vec(), Object::name("WinAnsiEncoding"));
    Object::Dict(font)
}

/// Sets `text`, which [`halopdf_fonts::shaped_text::first_undrawable`] finds nothing wrong with, on pages of `page` size
/// with margins of `margin`, at `size` points.
pub(crate) fn set(doc: &mut Document, tree: &mut Pages, text: &str, page: (f64, f64), margin: f64, size: f64) -> Result<(), CreateError> {
    let (w, h) = page;
    let width = (w - 2.0 * margin).max(36.0);
    let faces = Faces::new(text);
    // Chinese is measured a character at a time, and has few different ones.
    let known: RefCell<HashMap<char, f64>> = RefCell::default();
    let measure = |language: Language, s: &str, size: f64| {
        let whole = |size: f64| faces.of(language).width(s, size, helvetica_width);
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if language == Language::Chinese => *known.borrow_mut().entry(c).or_insert_with(|| whole(1.0)) * size,
            _ => whole(size),
        }
    };
    let pages: Vec<Vec<Row>> = text.replace("\r\n", "\n").split('\u{c}').map(|page| rows(page, size, width, measure)).collect();
    let pieces = |row: &Row| {
        let pieces = faces.of(row.language).pieces(&row.line);
        pieces.map_err(|_| CreateError::Invalid(format!("the fonts beside Helvetica can't draw \"{}\"", row.line.escape_debug())))
    };
    // Every glyph the text needs, each once.
    let mut used: HashMap<String, Vec<ShapedCluster>> = HashMap::new();
    for row in pages.iter().flatten() {
        let line = pieces(row)?;
        for cluster in clusters([line.as_slice()]) {
            match used.get_mut(&cluster.text) {
                Some(same) if same.contains(cluster) => {}
                Some(same) => same.push(cluster.clone()),
                None => {
                    used.insert(cluster.text.clone(), vec![cluster.clone()]);
                }
            }
        }
    }
    let mut used: Vec<ShapedCluster> = used.into_values().flatten().collect();
    used.sort_by(|a, b| (&a.text, &a.glyphs.first().map(|g| g.0)).cmp(&(&b.text, &b.glyphs.first().map(|g| g.0))));
    let mut fonts = Dict::new();
    fonts.set(b"F1".to_vec(), Object::Ref(doc.add(standard("Helvetica"))));
    if pages.iter().flatten().any(|row| row.grid.is_some()) {
        fonts.set(b"F2".to_vec(), Object::Ref(doc.add(standard("Courier"))));
    }
    let shaped = ShapedFonts::new(&used, shaped_glyph, &Dict::new(), &mut fonts, "PCLa", &mut |o| Object::Ref(doc.add(o)))
        .map_err(|(_, c)| CreateError::Invalid(format!("the glyph for \"{}\" is too complex", c.text.escape_debug())))?;
    let mut resources = Dict::new();
    resources.set(b"Font".to_vec(), Object::Ref(doc.add(Object::Dict(fonts))));

    let line_h = size * LEADING;
    let per_page = (((h - 2.0 * margin) / line_h).floor() as usize).max(1);
    // An empty page has no rows to share out, and is a page.
    let sheets = pages.iter().flat_map(|rows| if rows.is_empty() { vec![rows.as_slice()] } else { rows.chunks(per_page).collect() });
    for rows in sheets {
        let mut c = b"BT\n".to_vec();
        for (i, row) in rows.iter().enumerate().filter(|(_, row)| !row.line.is_empty()) {
            let (line, y) = (pieces(row)?, h - margin - size - i as f64 * line_h);
            if let Some(Grid { scale, wide }) = row.grid {
                show_columns(&mut c, &line, &shaped, [margin, y], size * scale, wide);
            } else {
                // The font is chosen anew for each line, as a line in columns changes it.
                c.extend(format!("/F1 {} Tf\n", n(size)).bytes());
                shaped.show_line(&mut c, &line, margin, y, size, "F1", win_ansi, |s| helvetica_width(s, size), &mut None);
            }
        }
        c.extend_from_slice(b"ET\n");
        tree.add(doc, w, h, resources.clone(), Some(c));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
