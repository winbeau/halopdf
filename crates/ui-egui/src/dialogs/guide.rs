//! Help ▸ User guide: the guide of `docs/guide`, which the program has in it. Its pages stand at the left, with a search over
//! all of them, and the page in front at the right.

mod markdown;

use std::sync::LazyLock;

use egui::Ui;
use halopdf_behavior::{ColumnWidth, DisplayOrder, ItemSource, Selection};
use halopdf_ui::buttons::Link;
use halopdf_ui::contract::{
    Bind, Gap, Lazy, LeastWidth, Pad, Props as _, Scroll, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing, clicked,
};
use halopdf_ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use halopdf_ui::display::{Divider, Shade, Text};
use halopdf_ui::layout::CellAlign;
use halopdf_ui::layout_components::{Grid, Row, Stack};
use halopdf_ui::list::{List, ListRow};
use halopdf_ui::primitives::Span;
use halopdf_ui::sections::{DialogRole, FooterButton};
use halopdf_ui::style::{SurfaceKind, TypeRole};
use halopdf_ui::text::TextField;

use self::markdown::{Block, Kind, Line, Page, Piece};
use crate::HaloPdfApp;

/// The files of `docs/guide`, in the order of the first one's table.
const FILES: &[(&str, &str)] = &[
    ("README.md", include_str!("../../../../docs/guide/README.md")),
    ("editing-text.md", include_str!("../../../../docs/guide/editing-text.md")),
    ("scans.md", include_str!("../../../../docs/guide/scans.md")),
    ("pictures-and-seals.md", include_str!("../../../../docs/guide/pictures-and-seals.md")),
    ("pages.md", include_str!("../../../../docs/guide/pages.md")),
    ("comments.md", include_str!("../../../../docs/guide/comments.md")),
    ("forms-and-signatures.md", include_str!("../../../../docs/guide/forms-and-signatures.md")),
    ("redaction-and-protection.md", include_str!("../../../../docs/guide/redaction-and-protection.md")),
    ("converting.md", include_str!("../../../../docs/guide/converting.md")),
    ("printing.md", include_str!("../../../../docs/guide/printing.md")),
    ("saving.md", include_str!("../../../../docs/guide/saving.md")),
];

static PAGES: LazyLock<Vec<Page>> = LazyLock::new(|| markdown::pages(FILES));

/// The size the window opens at, and the least it can be made.
const SIZE: egui::Vec2 = egui::vec2(880.0, 640.0);
const LEAST: egui::Vec2 = egui::vec2(560.0, 360.0);
/// The pages' names beside the page in front.
const PANES: &[ColumnWidth] = &[ColumnWidth::Fixed(200.0), ColumnWidth::fill(1.0)];
/// The mark of an item and its text.
const ITEM: &[ColumnWidth] = &[ColumnWidth::Fixed(18.0), ColumnWidth::fill(1.0)];
/// About how high the block is that a search comes to, until it was shown.
const FOUND: f32 = 24.0;
/// The columns of a table of two, the first of which has names or keys, and of any other.
const TWO: &[ColumnWidth] = &[ColumnWidth::fill(0.4), ColumnWidth::fill(0.6)];
const THREE: &[ColumnWidth] = &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)];

/// The window on the dialog host.
pub(crate) struct Guide {
    query: String,
    page: Selection<usize>,
    /// The search that the page in front was last chosen for.
    searched: String,
    /// The search and the page the body was last brought to what is found for.
    brought: Option<(String, usize)>,
}

/// The names of the pages found, by their numbers.
struct Found(Vec<usize>);

impl DisplayOrder<usize> for Found {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        self.0.get(at).copied().unwrap_or_default()
    }

    fn text(&self, at: usize) -> Option<std::borrow::Cow<'_, str>> {
        PAGES.get(self.key(at)).map(|page| page.title.as_str().into())
    }
}

impl ItemSource<usize> for Found {}

/// The words of a search, as they are compared.
fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_ascii_lowercase).collect()
}

/// The pages that have every one of `words`, all of them without any. Those that have them in their name come first.
fn found(words: &[String]) -> Vec<usize> {
    let has = |page: &Page| {
        let mut text = page.title.to_ascii_lowercase();
        for piece in page.blocks.iter().flat_map(Block::lines).flat_map(|line| line.iter().chain([&END])) {
            text.push_str(&piece.text.to_ascii_lowercase());
        }
        words.iter().all(|word| text.contains(word.as_str()))
    };
    let mut found: Vec<usize> = PAGES.iter().enumerate().filter(|(_, page)| has(page)).map(|(at, _)| at).collect();
    let named = |at: &usize| PAGES.get(*at).is_some_and(|page| words.iter().all(|word| page.title.to_ascii_lowercase().contains(word.as_str())));
    found.sort_by_key(|at| !named(at));
    found
}

/// Stands between two lines, so that no word is found across them.
static END: Piece = Piece { text: String::new(), kind: Kind::Plain };

/// `text` cut where one of `words` begins and ends, each part with whether it is one.
fn cut<'a>(text: &'a str, words: &[String]) -> Vec<(&'a str, bool)> {
    let lower = text.to_ascii_lowercase();
    let mut parts = Vec::new();
    let mut at = 0;
    while let Some((start, len)) = words.iter().filter_map(|word| Some((at + lower.get(at..)?.find(word.as_str())?, word.len()))).min() {
        parts.extend(text.get(at..start).filter(|before| !before.is_empty()).map(|before| (before, false)));
        parts.extend(text.get(start..start + len).map(|word| (word, true)));
        at = start + len;
    }
    parts.extend(text.get(at..).filter(|rest| !rest.is_empty()).map(|rest| (rest, false)));
    parts
}

/// `line` with what is searched for marked. Bold words among others are underlined instead: the interface's bold Chinese is
/// another face, which stands higher in the line than the letters beside it.
fn styled(line: &Line, words: &[String]) -> Text {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for piece in line {
        let quoted = matches!(piece.kind, Kind::Link(_));
        spans.extend(quoted.then(|| Span::new("“")));
        for (part, is_word) in cut(&piece.text, words) {
            let mut span = Span::new(part.to_owned());
            span.strong = piece.kind == Kind::Strong && line.len() == 1;
            span.underline = piece.kind == Kind::Strong && line.len() > 1;
            span.mono = piece.kind == Kind::Code;
            span.highlight = is_word;
            spans.push(span);
        }
        spans.extend(quoted.then(|| Span::new("”")));
    }
    Text::styled(spans)
}

/// A row of links to the pages that `line` names.
fn links(ui: &mut Ui, line: &Line, to: &mut Option<usize>) {
    let mut pages: Vec<usize> = line.iter().filter_map(|piece| if let Kind::Link(page) = piece.kind { Some(page) } else { None }).collect();
    pages.dedup();
    if pages.is_empty() {
        return;
    }
    Row::new().gap(Gap::Section).show(ui, |ui, _| {
        for page in &pages {
            let Some(title) = PAGES.get(*page).map(|page| page.title.clone()) else { continue };
            if clicked(&Link::new(title).id_salt(("guide-link", *page)).show(ui)) {
                *to = Some(*page);
            }
        }
    });
}

/// The cells of a table's row, `header` ones in strong letters. One that is only a link to a page goes there.
fn row(ui: &mut Ui, cells: &[Line], header: bool, words: &[String], to: &mut Option<usize>) {
    Grid::new(if cells.len() == 2 { TWO } else { THREE }).cells(CellAlign::Top).gap(Gap::Section).show(ui, |ui, _| {
        for (at, cell) in cells.iter().enumerate() {
            match cell.as_slice() {
                [Piece { text, kind: Kind::Link(page) }] => {
                    if clicked(&Link::new(text.clone()).id_salt(("guide-cell", at)).show(ui)) {
                        *to = Some(*page);
                    }
                }
                _ if header => {
                    styled(cell, words).role(TypeRole::BodyStrong).show(ui);
                }
                _ => {
                    styled(cell, words).show(ui);
                }
            }
        }
    });
}

/// Shows `block`.
fn show_block(ui: &mut Ui, block: &Block, words: &[String], to: &mut Option<usize>) {
    match block {
        Block::Heading(line) => {
            styled(line, words).role(TypeRole::Title).show(ui);
        }
        Block::Text(line) => {
            styled(line, words).show(ui);
            links(ui, line, to);
        }
        Block::Item { inner, mark, text } => {
            Grid::new(ITEM).cells(CellAlign::Top).gap(Gap::Tight).indent(u8::from(*inner)).show(ui, |ui, _| {
                Text::new(mark.clone()).shade(Shade::Muted).show(ui);
                Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                    styled(text, words).show(ui);
                    links(ui, text, to);
                });
            });
        }
        Block::Table(rows) => {
            Stack::new().fill_width().surface(SurfaceKind::Card).pad(Pad::Control).show(ui, |ui, _| {
                for (at, cells) in rows.iter().enumerate() {
                    if at > 0 {
                        Divider::horizontal().show(ui);
                    }
                    Stack::new().id_salt(("row", at)).fill_width().show(ui, |ui, _| row(ui, cells, at == 0, words, to));
                }
            });
        }
    }
}

impl Guide {
    fn new() -> Self {
        Self { query: String::new(), page: Selection::single(0), searched: String::new(), brought: None }
    }

    /// The page in front: the one chosen, or the first found when that one isn't.
    fn shown(&self, found: &[usize]) -> Option<usize> {
        let chosen = self.page.lead.or_else(|| self.page.items.first().copied());
        chosen.filter(|page| found.contains(page)).or_else(|| found.first().copied())
    }

    /// The search and the names of the pages.
    fn contents(&mut self, ui: &mut Ui) -> Option<usize> {
        TextField::search(tl!("Search the guide"), Bind::bound(&mut self.query)).placeholder(tl!("Search the guide")).show(ui);
        let found = found(&words(&self.query));
        if self.searched != self.query {
            self.searched.clone_from(&self.query);
            // Another search shows what it finds first.
            if let Some(first) = found.first().filter(|_| !self.query.trim().is_empty()) {
                self.page = Selection::single(*first);
            }
        }
        let shown = self.shown(&found);
        if let Some(shown) = shown.filter(|shown| self.page.lead != Some(*shown)) {
            self.page = Selection::single(shown);
        }
        List::<usize>::new(tl_ctx!("guide", "Contents"))
            .select(SelectMode::Single)
            .selection(Bind::bound(&mut self.page))
            .sizing(Sizing::Fill)
            .empty(tl_ctx!("guide", "Nothing found"))
            .show_items(ui, &Found(found), &mut |key, _| ListRow::new(PAGES.get(*key).map(|page| page.title.clone()).unwrap_or_default()));
        shown
    }

    /// The page `shown`.
    fn body(&mut self, ui: &mut Ui, shown: usize) {
        let Some(page) = PAGES.get(shown) else { return };
        let words = words(&self.query);
        let mut to = None;
        let has = |line: &&Line| line.iter().any(|piece| cut(&piece.text, &words).iter().any(|(_, is_word)| *is_word));
        let found = page.blocks.iter().position(|block| block.lines().iter().any(has));
        // Each page keeps its own place. It comes to the first thing found once for every search.
        let bring = found.is_some() && self.brought.as_ref().is_none_or(|(query, page)| *query != self.query || *page != shown);
        let mut one = |ui: &mut Ui, at: usize, block: &Block| {
            let mut add = |ui: &mut Ui| {
                Stack::new().id_salt(("block", at)).fill_width().show(ui, |ui, _| show_block(ui, block, &words, &mut to));
            };
            if found == Some(at) {
                Lazy::new("guide-found", FOUND).reveal(bring).show(ui, add);
            } else {
                add(ui);
            }
        };
        Stack::new().id_salt(("guide-page", shown)).label(page.title.clone()).fill().gap(Gap::Section).scroll(Scroll::vertical()).show(
            ui,
            |ui, _| {
                Text::new(page.title.clone()).role(TypeRole::Heading).show(ui);
                // The items of a list stand closer together than the rest.
                let item = |(_, block): &(usize, &Block)| matches!(block, Block::Item { .. });
                let blocks: Vec<(usize, &Block)> = page.blocks.iter().enumerate().collect();
                for together in blocks.chunk_by(|a, b| item(a) && item(b)) {
                    Stack::new().id_salt(("blocks", together.first().map(|(at, _)| *at))).fill_width().gap(Gap::Stack).show(ui, |ui, _| {
                        together.iter().for_each(|(at, block)| one(ui, *at, block));
                    });
                }
            },
        );
        // The window's body runs to be measured, too, and only what it asks for when it is shown is done.
        if bring && !ui.is_sizing_pass() && !halopdf_ui::runtime::measure::active(ui.ctx()) {
            self.brought = Some((self.query.clone(), shown));
        }
        if let Some(to) = to {
            // The page may not be among those found.
            self.query.clear();
            self.page = Selection::single(to);
        }
    }
}

impl StackDialog for Guide {
    type Result = ();

    fn id(&self) -> DialogId {
        dialog_id("help.guide")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let out = Dialog::new(tl!("User guide"))
            .buttons([FooterButton::new(tl!("Close"), DialogRole::Cancel)])
            .resizable(true)
            .overlay(|overlay| overlay.size(SIZE).min_size(LEAST))
            .collection_body()
            .show(ui, |ui, _| {
                let mut shown = None;
                Grid::new(PANES).fill().gap(Gap::Section).show(ui, |ui, _| {
                    Stack::new().fill().least_width(LeastWidth::SideMenu).show(ui, |ui, _| shown = self.contents(ui));
                    Stack::new().fill().show(ui, |ui, _| {
                        if let Some(shown) = shown {
                            self.body(ui, shown);
                        }
                    });
                });
            })
            .output;
        out.closed.map(|_| DialogResult::Cancel)
    }
}

impl HaloPdfApp {
    /// Opens the guide (Help ▸ User guide, `help.guide`).
    pub(crate) fn open_guide(&mut self) {
        crate::dialogs::host::open(self, Guide::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file of the guide is a page of it, and what they link to is one of them: nothing leads out of the program.
    #[test]
    fn the_program_has_the_whole_guide() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide");
        let mut there: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".md"))
            .collect();
        there.sort();
        let mut pages: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
        pages.sort_unstable();
        assert_eq!(there, pages);
        for (page, (name, _)) in PAGES.iter().zip(FILES) {
            assert!(!page.title.is_empty() && page.blocks.len() > 3, "{name}");
            for line in page.blocks.iter().flat_map(Block::lines) {
                let text: String = line.iter().map(|piece| piece.text.as_str()).collect();
                assert!(!text.is_empty(), "{name}: an empty line or cell");
                for mark in ["](", "**", "`", "|", ".md"] {
                    assert!(!text.contains(mark), "{name}: {mark} is left in {text}");
                }
            }
            for block in &page.blocks {
                let Block::Table(rows) = block else { continue };
                assert!((2..=3).contains(&rows[0].len()) && rows.iter().all(|row| row.len() == rows[0].len()), "{name}: {rows:?}");
            }
        }
        // The first page names all the others in its table, in their order.
        let named: Vec<usize> = PAGES[0].blocks.iter().find_map(|block| if let Block::Table(rows) = block { Some(rows) } else { None }).unwrap()[1..]
            .iter()
            .map(|row| if let Kind::Link(page) = row[1][0].kind { page } else { panic!("{row:?}") })
            .collect();
        assert_eq!(named, (1..PAGES.len()).collect::<Vec<_>>());
    }

    #[test]
    fn a_search_finds_pages_by_all_its_words() {
        assert_eq!(found(&[]).len(), PAGES.len());
        assert_eq!(found(&words("骑马钉")), [9]);
        assert_eq!(found(&words("涂黑"))[..2], [7, 0], "the page of that name before one that mentions it");
        assert_eq!(found(&words("aes-256  权限")), [7], "in small letters too");
        assert!(found(&words("没有这个词")).is_empty());
        let marked = |text, query| {
            cut(text, &words(query)).into_iter().map(|(part, is_word)| format!("{part}{}", if is_word { "!" } else { "" })).collect::<Vec<_>>()
        };
        assert_eq!(marked("按 ⌘S 保存 PDF", "pdf ⌘"), ["按 ", "⌘!", "S 保存 ", "PDF!"]);
        assert_eq!(marked("PDF", ""), ["PDF"]);
    }
}
