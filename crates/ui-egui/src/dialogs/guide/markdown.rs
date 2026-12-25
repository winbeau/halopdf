//! What the guide's files are written in, as much of Markdown as they use: headings, paragraphs, lists, tables, **bold**,
//! `code` and links from page to page.

/// How a piece of a line is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    Strong,
    Code,
    /// The name of the page with this number.
    Link(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub(super) text: String,
    pub(super) kind: Kind,
}

pub(super) type Line = Vec<Piece>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Block {
    /// A heading under the page's own.
    Heading(Line),
    Text(Line),
    Item {
        /// Inside another item.
        inner: bool,
        /// Its number, or a dot.
        mark: String,
        text: Line,
    },
    /// Rows of cells, the first one the header.
    Table(Vec<Vec<Line>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Page {
    pub(super) title: String,
    pub(super) blocks: Vec<Block>,
}

impl Block {
    /// Its lines.
    pub(super) fn lines(&self) -> Vec<&Line> {
        match self {
            Self::Heading(line) | Self::Text(line) | Self::Item { text: line, .. } => vec![line],
            Self::Table(rows) => rows.iter().flatten().collect(),
        }
    }
}

/// The pages of `files`, each a name and what is in it. A link to one of the names is to its page.
pub(super) fn pages(files: &[(&str, &str)]) -> Vec<Page> {
    let titles: Vec<(&str, &str)> = files.iter().map(|(name, text)| (*name, title(text))).collect();
    files.iter().map(|(_, text)| Page { title: title(text).to_owned(), blocks: blocks(text, &titles) }).collect()
}

fn title(text: &str) -> &str {
    text.lines().find_map(|line| line.strip_prefix("# ")).unwrap_or_default().trim()
}

fn blocks(text: &str, titles: &[(&str, &str)]) -> Vec<Block> {
    // Lines first, each with those that go on from it.
    let mut whole: Vec<String> = Vec::new();
    let mut goes_on = false;
    for line in text.lines() {
        let starts = line.starts_with(['#', '|']) || item(line).is_some();
        match whole.last_mut() {
            Some(last) if goes_on && !starts && !line.trim().is_empty() => join(last, line.trim()),
            _ if line.trim().is_empty() => {}
            _ => whole.push(line.trim_end().to_owned()),
        }
        goes_on = !line.trim().is_empty() && !line.starts_with(['#', '|']);
        // An empty line ends a table, too.
        if line.trim().is_empty() {
            whole.push(String::new());
        }
    }
    let mut blocks = Vec::new();
    let mut in_table = false;
    for line in &whole {
        let inline = |text: &str| pieces(text, titles);
        let row = line.strip_prefix('|').map(|row| row.trim_end().trim_end_matches('|'));
        match (row, blocks.last_mut()) {
            // The line between the header and the rows.
            (Some(row), _) if row.chars().all(|c| matches!(c, '-' | ':' | '|' | ' ')) => {}
            (Some(row), Some(Block::Table(rows))) if in_table => rows.push(row.split('|').map(|cell| inline(cell.trim())).collect()),
            (Some(row), _) => blocks.push(Block::Table(vec![row.split('|').map(|cell| inline(cell.trim())).collect()])),
            (None, _) if line.is_empty() || line.starts_with("# ") => {}
            (None, _) => blocks.push(match (line.strip_prefix('#'), item(line)) {
                (Some(heading), _) => Block::Heading(inline(heading.trim_start_matches('#').trim())),
                (_, Some((inner, mark, text))) => Block::Item { inner, mark: mark.to_owned(), text: inline(text) },
                _ => Block::Text(inline(line.trim())),
            }),
        }
        in_table = row.is_some();
    }
    blocks
}

/// Whether the item that `line` starts, if it does, is inside another, its mark and its text.
fn item(line: &str) -> Option<(bool, &str, &str)> {
    let text = line.trim_start();
    let inner = text.len() < line.len();
    if let Some(text) = text.strip_prefix("- ") {
        return Some((inner, "•", text));
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let (number, rest) = text.split_at_checked(digits + 1)?;
    (digits > 0 && number.ends_with('.')).then(|| Some((inner, number, rest.strip_prefix(' ')?)))?
}

/// Goes on in `line` with `more`. Chinese has no spaces between words, so none stands for the end of a line.
fn join(line: &mut String, more: &str) {
    let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii());
    if ascii(line.chars().next_back()) && ascii(more.chars().next()) {
        line.push(' ');
    }
    line.push_str(more);
}

/// `text` in its pieces.
fn pieces(text: &str, titles: &[(&str, &str)]) -> Line {
    let mut line = Line::new();
    let mut add = |text: &str, kind| {
        if !text.is_empty() {
            line.push(Piece { text: text.to_owned(), kind });
        }
    };
    let (mut rest, mut plain) = (text, 0);
    while let Some(next) = rest.get(plain..).and_then(|from| from.find(['*', '`', '['])) {
        let at = plain + next;
        let (before, from) = rest.split_at(at);
        let found = if let Some(inside) = from.strip_prefix("**") {
            inside.split_once("**").map(|(text, after)| (text, Kind::Strong, after))
        } else if let Some(inside) = from.strip_prefix('`') {
            inside.split_once('`').map(|(text, after)| (text, Kind::Code, after))
        } else {
            link(from, titles)
        };
        match found {
            Some((text, kind, after)) => {
                add(before, Kind::Plain);
                add(text, kind);
                (rest, plain) = (after, 0);
            }
            None => plain = at + 1,
        }
    }
    add(rest, Kind::Plain);
    line
}

/// The link at the start of `text`: what it says, the page it is to, and what comes after it. One named by its file says the
/// page's title.
fn link<'a>(text: &'a str, titles: &[(&str, &'a str)]) -> Option<(&'a str, Kind, &'a str)> {
    let (label, rest) = text.strip_prefix('[')?.split_once("](")?;
    let (to, after) = rest.split_once(')')?;
    let page = titles.iter().position(|(name, _)| *name == to)?;
    let label = if label == to { titles.get(page)?.1 } else { label };
    Some((label, Kind::Link(page), after))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Line {
        vec![Piece { text: text.into(), kind: Kind::Plain }]
    }

    #[test]
    fn a_page_is_read_into_its_blocks() {
        let text = "# Title\n\n第一行，\n第二行 and\nmore.\n\n## Part\n\n- one\n  goes on\n- **two** `x|y`\n1. first\n   - inner\n\n\
                    | A | B |\n|---|---|\n| a | ⌘\\ |\n\n| C |\n|---|\n\nSee [b.md](b.md), [there](b.md) and [no](c.md) * [.";
        let pages = pages(&[("a.md", text), ("b.md", "# Other\n")]);
        assert_eq!((pages[0].title.as_str(), pages[1].title.as_str(), pages[1].blocks.len()), ("Title", "Other", 0));
        let piece = |text: &str, kind| Piece { text: text.into(), kind };
        let item = |inner, mark: &str, text| Block::Item { inner, mark: mark.into(), text };
        let expected = [
            Block::Text(plain("第一行，第二行 and more.")),
            Block::Heading(plain("Part")),
            item(false, "•", plain("one goes on")),
            item(false, "•", vec![piece("two", Kind::Strong), piece(" ", Kind::Plain), piece("x|y", Kind::Code)]),
            item(false, "1.", plain("first")),
            item(true, "•", plain("inner")),
            Block::Table(vec![vec![plain("A"), plain("B")], vec![plain("a"), plain("⌘\\")]]),
            Block::Table(vec![vec![plain("C")]]),
            Block::Text(vec![
                piece("See ", Kind::Plain),
                piece("Other", Kind::Link(1)),
                piece(", ", Kind::Plain),
                piece("there", Kind::Link(1)),
                piece(" and [no](c.md) * [.", Kind::Plain),
            ]),
        ];
        assert_eq!(pages[0].blocks, expected);
    }
}
