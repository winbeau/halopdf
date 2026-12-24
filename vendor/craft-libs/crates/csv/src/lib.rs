#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Writing delimited text (CSV, TSV and their relatives): [`push_field`] writes one field, quoted when it has to be.
//!
//! Fields are text. Deciding how a value is written, the delimiter between fields and the line ends belong to the caller.
//!
//! ```
//! let mut line = String::new();
//! craft_csv::push_field(&mut line, "a;b", ';');
//! assert_eq!(line, "\"a;b\"");
//! ```

/// Whether a field must be quoted when written with `delim`: it holds the delimiter, a double
/// quote or a line break.
fn needs_quotes(field: &str, delim: char) -> bool {
    field.contains(delim) || field.contains('"') || field.contains('\n') || field.contains('\r')
}

/// Appends one field to `out`: as it is, or in double quotes with its quotes doubled when it
/// holds the delimiter, a quote or a line break. Delimiters between fields and the line end
/// (CRLF in RFC 4180) are the caller's.
pub fn push_field(out: &mut String, field: &str, delim: char) {
    if !needs_quotes(field, delim) {
        out.push_str(field);
        return;
    }
    out.push('"');
    for ch in field.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_quotes_only_what_needs_it() {
        let line = |fields: &[&str], delim: char| {
            let mut out = String::new();
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(delim);
                }
                push_field(&mut out, f, delim);
            }
            out
        };
        assert_eq!(line(&["", "a,b", "q\"t", "0.1", "x\ny", "r\rs"], ','), ",\"a,b\",\"q\"\"t\",0.1,\"x\ny\",\"r\rs\"");
        assert_eq!(line(&["a,b", "c;d"], ';'), "a,b;\"c;d\"");
        assert_eq!(line(&["a,b", "say \"hi\"", "", "x\r\ny", "plain"], ','), "\"a,b\",\"say \"\"hi\"\"\",,\"x\r\ny\",plain");
    }
}
