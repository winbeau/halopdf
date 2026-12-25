//! Text set on pages in Helvetica with the faces beside it that draw what Helvetica lacks: Chinese, Japanese and Korean,
//! Thai, and Greek and Cyrillic among them, as Add text draws them (`halopdf_fonts::shaped_text`). Only the glyphs the
//! text uses are in the document, once for every page.
//!
//! Lines whose words are parted by several spaces or tabs, or that draw a table with lines, are columns: they are set on a
//! grid as a fixed-pitch font sets them, a Chinese character as wide as two letters, so that what stood in columns in
//! the file still does.

use std::collections::HashMap;

use halopdf_cos::{Dict, Document, Object};
use halopdf_fonts::shaped_text::{Fallback, Piece, ShapedFonts, clusters, joins_previous};
use halopdf_fonts::{ShapedCluster, helvetica_width, is_wide, literal, shaped_glyph, win_ansi, wrap_with};

use crate::{CreateError, Pages};

/// The distance between tab stops in columns, as editors and terminals set them.
const TAB: usize = 8;
/// The least a table is reduced to fit the width of the page; a wider one is broken into rows.
const LEAST_TABLE: f64 = 0.6;
/// The room of a line: Chinese fills its em box, so it takes more than Helvetica's 1.25.
const LEADING: f64 = 1.5;

/// A line of a page.
enum Row {
    Text(String),
    /// A line in columns, at this share of the text's size, its characters outside ASCII as wide as Chinese or not.
    Columns {
        line: String,
        scale: f64,
        wide: bool,
    },
    PageBreak,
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

/// Whether `line` is laid out in columns: a tab or several spaces between its words, or the lines of a drawn table.
fn in_columns(line: &str) -> bool {
    let words = line.trim();
    words.contains('\t') || words.contains("  ") || words.chars().any(|c| matches!(c, '\u{2500}'..='\u{257f}'))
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
    let mut rows = Vec::new();
    for line in block {
        let (mut row, mut at) = (String::new(), 0);
        for c in without_tabs(line, wide).trim_end().chars() {
            let taken = columns(c, wide);
            if at + taken > most.max(2) {
                rows.push(Row::Columns { line: std::mem::take(&mut row), scale, wide });
                at = 0;
            }
            row.push(c);
            at += taken;
        }
        rows.push(Row::Columns { line: row, scale, wide });
    }
    rows
}

/// `text` as rows at `size` in `width` points.
fn rows(text: &str, size: f64, width: f64, measure: impl Fn(&str, f64) -> f64) -> Vec<Row> {
    let mut out = Vec::new();
    for (i, page) in text.split('\u{c}').enumerate() {
        if i > 0 {
            out.push(Row::PageBreak);
        }
        let lines: Vec<&str> = page.split(['\n', '\r']).collect();
        for block in lines.chunk_by(|a, b| a.trim().is_empty() == b.trim().is_empty()) {
            // One line with a wide space in it is text; columns take two.
            if block.iter().filter(|l| in_columns(l)).count() >= 2 {
                out.extend(table(block, (width / (size / 2.0) + 1e-6).floor() as usize));
            } else {
                out.extend(block.iter().flat_map(|l| wrap_with(&l.replace('\t', "    "), size, width, &measure)).map(Row::Text));
            }
        }
    }
    out
}

fn n(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// The operators that show a row of columns from `x` on baseline `y`: each character of a face of its own, and each one of
/// Courier's that is wider than a letter, in the middle of its columns.
fn show_columns(out: &mut Vec<u8>, pieces: &[Piece], shaped: &ShapedFonts, x: f64, y: f64, size: f64, wide: bool) {
    let column = size / 2.0;
    // Courier's letters are 0.6 em wide: at this size, a column.
    let courier = column / 0.6;
    let mut at = 0;
    let courier_text = |out: &mut Vec<u8>, at: f64, text: &str| {
        out.extend(format!("/F2 {} Tf 1 0 0 1 {} {} Tm ", n(courier), n(x + at * column), n(y)).bytes());
        out.extend(literal(&win_ansi(text)));
        out.extend_from_slice(b" Tj\n");
    };
    for piece in pieces {
        match piece {
            Piece::Latin(text) => {
                let mut rest = text.as_str();
                while let Some(first) = rest.chars().next() {
                    let taken = columns(first, wide);
                    let end = if taken == 1 { rest.find(|c| columns(c, wide) != 1).unwrap_or(rest.len()) } else { first.len_utf8() };
                    let (run, more) = rest.split_at(end);
                    courier_text(out, at as f64 + (taken as f64 - 1.0) / 2.0, run);
                    at += width_of(run, wide);
                    rest = more;
                }
            }
            Piece::Shaped(run) => {
                for cluster in run {
                    let taken = width_of(&cluster.text, wide);
                    let (room, own) = (taken as f64 * column, cluster.advance * size);
                    let squeeze = if own > room && own > 0.0 { room / own } else { 1.0 };
                    if let Some((font, code)) = shaped.code(cluster) {
                        let left = x + at as f64 * column + (room - own * squeeze) / 2.0;
                        out.extend(format!("/{font} {} Tf {} 0 0 1 {} {} Tm ", n(size), n(squeeze), n(left), n(y)).bytes());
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
    let beside = Fallback::new(text, true, true, true);
    // Chinese is measured a character at a time, and has few different ones.
    let known: std::cell::RefCell<HashMap<char, f64>> = std::cell::RefCell::default();
    let measure = |s: &str, size: f64| {
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => *known.borrow_mut().entry(c).or_insert_with(|| beside.width(s, 1.0, helvetica_width)) * size,
            _ => beside.width(s, size, helvetica_width),
        }
    };
    let rows = rows(&text.replace("\r\n", "\n"), size, width, measure);
    let pieces = |line: &str| {
        beside.pieces(line).map_err(|_| CreateError::Invalid(format!("the fonts beside Helvetica can't draw \"{}\"", line.escape_debug())))
    };
    // Every glyph the text needs, each once.
    let mut used: HashMap<String, Vec<ShapedCluster>> = HashMap::new();
    let mut in_table = false;
    for row in &rows {
        let line = match row {
            Row::Text(line) => line,
            Row::Columns { line, .. } => {
                in_table = true;
                line
            }
            Row::PageBreak => continue,
        };
        let line = pieces(line)?;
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
    if in_table {
        fonts.set(b"F2".to_vec(), Object::Ref(doc.add(standard("Courier"))));
    }
    let shaped = ShapedFonts::new(&used, shaped_glyph, &Dict::new(), &mut fonts, "PCLa", &mut |o| Object::Ref(doc.add(o)))
        .map_err(|(_, c)| CreateError::Invalid(format!("the glyph for \"{}\" is too complex", c.text.escape_debug())))?;
    let mut resources = Dict::new();
    resources.set(b"Font".to_vec(), Object::Ref(doc.add(Object::Dict(fonts))));

    let line_h = size * LEADING;
    let per_page = (((h - 2.0 * margin) / line_h).floor() as usize).max(1);
    let pages =
        rows.split(|row| matches!(row, Row::PageBreak)).flat_map(|rows| if rows.is_empty() { vec![rows] } else { rows.chunks(per_page).collect() });
    for rows in pages {
        let mut c = b"BT\n".to_vec();
        for (i, row) in rows.iter().enumerate() {
            let y = h - margin - size - i as f64 * line_h;
            match row {
                Row::Text(line) if !line.is_empty() => {
                    // The font is chosen anew for each line, as a line in columns changes it.
                    c.extend(format!("/F1 {} Tf\n", n(size)).bytes());
                    shaped.show_line(&mut c, &pieces(line)?, margin, y, size, "F1", win_ansi, |s| helvetica_width(s, size), &mut None);
                }
                Row::Columns { line, scale, wide } if !line.is_empty() => {
                    show_columns(&mut c, &pieces(line)?, &shaped, margin, y, size * scale, *wide);
                }
                _ => {}
            }
        }
        c.extend_from_slice(b"ET\n");
        tree.add(doc, w, h, resources.clone(), Some(c));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
