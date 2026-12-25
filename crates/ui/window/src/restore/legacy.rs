//! Readers for window geometry that apps stored before the `window.json` store.
//!
//! eframe keeps a RON map of strings in `app.ron` (`ui.ron`); its `"window"` entry is the RON of
//! egui-winit's `WindowSettings`, and `"egui"` holds the interface zoom. No RON crate is
//! involved: the readers look up the few named fields they need, in both layouts eframe has
//! used (a flat struct, and one with a nested `normal_geometry`). Nothing is written back; old
//! builds keep working from the old file.
//!
//! An old layout has no scale factor, so imports assume 1; [`place`](halopdf_behavior::placement::place) takes the
//! real one from the monitor the window lands on.

// ---- RON scanning --------------------------------------------------------------------------

/// The string value for `key` in a RON map of strings (`{"key": "value", …}`), unescaped.
pub fn eframe_app_ron_entry(text: &str, key: &str) -> Option<String> {
    let mut literals = string_literals(text).into_iter();
    while let Some(k) = literals.next() {
        let v = literals.next()?;
        if k == key {
            return Some(v);
        }
    }
    None
}

/// Every string literal of `text` in order: `"…"` with escapes, and raw `r#"…"#`.
fn string_literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'r' && matches!(b.get(i + 1), Some(b'"' | b'#')) {
            let hashes = b[i + 1..].iter().take_while(|c| **c == b'#').count();
            if b.get(i + 1 + hashes) == Some(&b'"') {
                let body = i + 2 + hashes;
                let close = format!("\"{}", "#".repeat(hashes));
                let Some(len) = text[body..].find(&close) else { break };
                out.push(text[body..body + len].to_owned());
                i = body + len + close.len();
                continue;
            }
        }
        if b[i] == b'"' {
            let (s, next) = escaped(text, i + 1);
            out.push(s);
            i = next;
            continue;
        }
        i += 1;
    }
    out
}

/// Reads an escaped literal body starting at byte `from`; returns it and the index after the closing quote.
fn escaped(text: &str, from: usize) -> (String, usize) {
    let mut s = String::new();
    let mut chars = text[from..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (s, from + i + 1),
            '\\' => match chars.next().map(|(_, e)| e) {
                Some('n') => s.push('\n'),
                Some('t') => s.push('\t'),
                Some('r') => s.push('\r'),
                Some('u') => {
                    let mut hex = String::new();
                    for (_, h) in chars.by_ref() {
                        if h == '}' {
                            break;
                        }
                        if h != '{' {
                            hex.push(h);
                        }
                    }
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        s.push(ch);
                    }
                }
                Some(other) => s.push(other),
                None => break,
            },
            c => s.push(c),
        }
    }
    (s, text.len())
}
