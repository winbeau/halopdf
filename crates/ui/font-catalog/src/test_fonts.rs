//! Small fonts for the tests: only the tables the catalog and the font service read, written by hand.

/// A record of a `name` table on the Windows platform, in Unicode.
pub struct NameRecord {
    pub language: u16,
    pub id: u16,
    pub text: String,
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// A value of a variation axis, in 16.16 fixed point.
fn fixed(value: f64) -> [u8; 4] {
    ((value * 65536.0).round() as i32).to_be_bytes()
}

pub fn name(mut records: Vec<NameRecord>) -> Vec<u8> {
    records.sort_by_key(|r| (r.language, r.id));
    let (mut table, mut strings) = (words(&[0, records.len() as u16, 6 + 12 * records.len() as u16]), Vec::new());
    for r in records {
        let text = words(&r.text.encode_utf16().collect::<Vec<_>>());
        table.extend(words(&[3, 1, r.language, r.id, text.len() as u16, strings.len() as u16]));
        strings.extend(text);
    }
    table.extend(strings);
    table
}

/// An `OS/2` table of version 1 for the Latin 1 code page.
pub fn os2(weight: u16, width: u16, embedding: u16, selection: u16) -> Vec<u8> {
    let mut table = vec![0; 86];
    for (at, value) in [(0, 1), (4, weight), (6, width), (8, embedding), (62, selection), (80, 1)] {
        table[at..at + 2].copy_from_slice(&u16::to_be_bytes(value));
    }
    table
}

/// An `fvar` table with a weight axis from 100 to 900, 400 by default, and named instances: name id and weight.
pub fn fvar(instances: &[(u16, f64)]) -> Vec<u8> {
    let mut table = words(&[1, 0, 16, 2, 1, 20, instances.len() as u16, 8]);
    table.extend(b"wght");
    table.extend([100.0, 400.0, 900.0].map(fixed).concat());
    table.extend(words(&[0, 255]));
    for (id, weight) in instances {
        table.extend(words(&[*id, 0]));
        table.extend(fixed(*weight));
    }
    table
}

/// A `cmap` table that gives one character of the Basic Multilingual Plane a glyph.
pub fn cmap(character: char, glyph: u16) -> Vec<u8> {
    let c = character as u16;
    let mut table = words(&[0, 1, 3, 1, 0, 12]);
    // Two segments: the character, and the end mark.
    table.extend(words(&[4, 32, 0, 4, 4, 1, 0, c, 0xffff, 0, c, 0xffff, glyph.wrapping_sub(c), 1, 0, 0]));
    table
}

pub fn font(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len() as u16;
    let power = count.ilog2() as u16;
    let mut out = words(&[1, 0, count, 16 << power, power, 16 * count - (16 << power)]);
    let (mut at, mut body) = (12 + 16 * tables.len(), Vec::new());
    for (tag, table) in tables {
        let length = table.len();
        let padded: Vec<u8> = table.into_iter().chain(std::iter::repeat_n(0, length.next_multiple_of(4) - length)).collect();
        let sum = padded.chunks_exact(4).fold(0u32, |sum, b| sum.wrapping_add(u32::from_be_bytes([b[0], b[1], b[2], b[3]])));
        out.extend(tag);
        out.extend([sum, at as u32, length as u32].iter().flat_map(|v| v.to_be_bytes()));
        at += padded.len();
        body.extend(padded);
    }
    out.extend(body);
    out
}
