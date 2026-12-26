//! A scan that lies on its side as a whole. A line that runs up an upright page, or along a slant, is typed in as it lies; on such
//! a page the words were mostly recognized as if they ran across it, and rewritten that way they would run into each other. So a click
//! on one doesn't open it for typing: it asks to turn the page first, with the buttons that do. The words of a page are read again once it
//! is turned, since they were recognized on their side; then the text that was clicked opens. Text in columns of upright
//! characters, as Chinese and Japanese are also written, lies no way, so turning it wouldn't help: what was typed would be
//! set across the narrow column and could not be read. It says that this can't be edited yet.

use halopdf_engine::{BlockKey, Edit, ObjectKind, ObjectTarget, TextBlock, TextLine};
use halopdf_render::{DocInfo, PageInfo};
use halopdf_theme::variant::Tone;
use halopdf_ui::contract::{Politeness, Show as _};
use halopdf_ui::notices::{Notice, NoticeAction, NoticeLayout};

use super::{PageBody, PageGeometry, PageSession, beside, blocks_of, paragraph_box};

/// What a scan's page needs before its text can be typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Needs {
    /// It lies on its side: a turn, and its words read again.
    Turn,
    /// It was turned since its words were recognized: they are read again.
    Reading,
    /// Its characters stand upright in columns, which can't be edited.
    Vertical,
}

/// The clicked paragraph of a page that needs something first.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lying {
    page: usize,
    key: BlockKey,
    needs: Needs,
    /// The page was read earlier, and its characters could stand upright in columns, as vertical writing does: the question
    /// says that such text can't be edited.
    unsure: bool,
}

/// A page whose recognized words were taken away to be read again, and the box of the text that was clicked (user space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reread {
    pub(crate) page: usize,
    pub(crate) rect: [f64; 4],
}

impl Lying {
    /// What keeps paragraph `block` of `page` from being typed in, if anything does. `stacked` says whether the page is known
    /// to have its text in columns of upright characters.
    pub(super) fn of(
        info: &DocInfo,
        page: usize,
        blocks: &[TextBlock],
        lines: &[TextLine],
        block: &TextBlock,
        stacked: Option<bool>,
    ) -> Option<Self> {
        let shown = info.pages.get(page).filter(|_| block.invisible)?;
        let needs = if stacked == Some(true) {
            // A title across the page, over the columns, is edited as any other.
            if !in_column(block, lines) {
                return None;
            }
            Needs::Vertical
        } else if runs_down(shown, blocks, lines) {
            Needs::Turn
        } else if !reads_across(shown, block) && lies_otherwise(blocks, lines, block) {
            Needs::Reading
        } else {
            return None;
        };
        Some(Lying { page, key: BlockKey::of(block), needs, unsure: stacked.is_none() && squares(blocks) })
    }
}

/// Whether the recognized words of the page mostly run up or down it: a word of several letters is wider than it is high.
/// How the words were placed doesn't say, for the recognizer gives every box as if its text ran across.
fn runs_down(page: &PageInfo, blocks: &[TextBlock], lines: &[TextLine]) -> bool {
    let (mut across, mut down) = (0, 0);
    let turned = page.rotation % 180 == 90;
    for line in blocks.iter().filter(|block| block.invisible).flat_map(|block| &block.lines).filter_map(|line| lines.get(*line)) {
        let letters = line.text.chars().filter(|c| !c.is_whitespace()).count();
        let (width, height) = (line.rect[2] - line.rect[0], line.rect[3] - line.rect[1]);
        if letters >= 3 {
            *(if (height > width) == turned { &mut across } else { &mut down }) += letters;
        }
    }
    down > across
}

/// Whether the lines of `block` are higher than long, or single characters.
fn in_column(block: &TextBlock, lines: &[TextLine]) -> bool {
    let of_block = block.lines.iter().filter_map(|line| lines.get(*line)).map(|line| line.tilted().size);
    let (high, long): (Vec<_>, Vec<_>) = of_block.partition(|[long, high]| *long <= 1.2 * high);
    high.len() >= long.len()
}

/// Whether the words recognized with `block` can't run the way they were placed: most of their letters are in boxes that are
/// higher than long that way. The page was turned since they were recognized on their side.
fn lies_otherwise(blocks: &[TextBlock], lines: &[TextLine], block: &TextBlock) -> bool {
    let way = block.frame.along;
    let alike = |line: &&TextLine| line.tilted().along.iter().zip(way).map(|(a, b)| a * b).sum::<f64>() > 0.99;
    let (mut long, mut high) = (0, 0);
    for line in blocks.iter().filter(|block| block.invisible).flat_map(|block| &block.lines).filter_map(|line| lines.get(*line)).filter(alike) {
        let letters = line.text.chars().filter(|c| !c.is_whitespace()).count();
        if letters >= 3 {
            *(if line.tilted().size[1] > line.tilted().size[0] { &mut high } else { &mut long }) += letters;
        }
    }
    high > long
}

/// Whether most of the recognized text is Chinese characters and kana, which are also written in columns.
fn squares(blocks: &[TextBlock]) -> bool {
    let (mut squares, mut all) = (0, 0);
    for c in blocks.iter().filter(|block| block.invisible).flat_map(|block| block.text.chars()).filter(|c| !c.is_whitespace()) {
        all += 1;
        squares += usize::from(matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'));
    }
    squares * 2 > all
}

/// Whether the letters of `block` stand along the page as it is shown, or nearly.
fn reads_across(page: &PageInfo, block: &TextBlock) -> bool {
    let (up, across) = block.rotation.to_radians().sin_cos();
    let ([x0, y0], [x1, y1]) = (page.user_to_view_f64(0.0, 0.0), page.user_to_view_f64(across, up));
    x1 - x0 > (y1 - y0).abs()
}

/// The height of the question with its buttons, where they stand one under the other, in points.
const QUESTION: f32 = 130.0;

/// Asks to turn the page of the clicked paragraph, beside it, while Edit text is in hand; the turn that was chosen, or the
/// words taken away to be read again when that is all it needs.
pub(super) fn ask(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &mut PageSession,
    doc: &halopdf_engine::Document,
    geo: PageGeometry<'_>,
) -> Option<Edit> {
    let Lying { page, key, needs, unsure } = session.lying.clone()?;
    let placed = body.pages.iter().find(|placed| placed.page == page)?;
    let blocks = blocks_of(session, doc, page);
    let Some(clicked) = blocks.iter().find(|block| BlockKey::of(block) == key) else {
        // The page is not what it was.
        session.lying = None;
        return None;
    };
    let near = paragraph_box(&geo.xform_of(placed), &doc.info, page, clicked).bounds();
    if needs == Needs::Vertical {
        let out = beside(ui, near, geo.viewport, QUESTION, |ui| {
            Notice::new(Tone::Info, tl!("Vertical text on a scan can't be edited yet. A text box can put new text over it."))
                .layout(NoticeLayout::Card)
                .announce(Politeness::Polite)
                .dismiss()
                .show(ui)
        });
        if out.dismissed {
            session.lying = None;
        }
        return None;
    }
    let turn = if needs == Needs::Turn {
        let out = beside(ui, near, geo.viewport, QUESTION, |ui| {
            let turn = tl!("Turn the page upright first, then edit its text.");
            let unless = tl!("Turn the page upright first, then edit its text. If the text is written from top to bottom, it can't be edited yet.");
            Notice::new(Tone::Info, if unsure { unless } else { turn })
                .layout(NoticeLayout::Card)
                .action(NoticeAction::new(tl!("Rotate page left")))
                .action(NoticeAction::new(tl!("Rotate page right")))
                .announce(Politeness::Polite)
                .dismiss()
                .show(ui)
        });
        if out.dismissed {
            session.lying = None;
        }
        Some(Edit::RotatePages { pages: vec![page], degrees: if out.action? == 0 { -90 } else { 90 } })
    } else {
        None
    };
    let words = blocks.iter().enumerate().filter(|(_, block)| block.invisible);
    let objects = words.map(|(index, _)| ObjectTarget { kind: ObjectKind::Text, index }).collect();
    session.lying = None;
    session.reread = Some(Reread { page, rect: clicked.rect });
    let label = if turn.is_some() { "Rotate page" } else { "Recognize text" };
    let edits = std::iter::once(Edit::DeleteObjects { page, objects }).chain(turn).collect();
    Some(Edit::Batch { label: label.into(), edits })
}

/// The paragraph of `blocks` where the text clicked before `page` was read again is, once it has been: words read on their
/// side may have been boxed apart, so it is the one nearest to the middle of theirs.
pub(super) fn read_again(session: &mut PageSession, page: usize, blocks: &[TextBlock]) -> Option<usize> {
    let [left, bottom, right, top] = session.open_reread.filter(|reread| reread.page == page)?.rect;
    let (x, y) = (0.5 * (left + right), 0.5 * (bottom + top));
    let away = |[x0, y0, x1, y1]: [f64; 4]| (x0 - x).max(x - x1).max(0.0).hypot((y0 - y).max(y - y1).max(0.0));
    let read = blocks.iter().enumerate().filter(|(_, block)| block.invisible);
    let (index, _) = read.min_by(|(_, a), (_, b)| away(a.rect).total_cmp(&away(b.rect)))?;
    session.open_reread = None;
    Some(index)
}
