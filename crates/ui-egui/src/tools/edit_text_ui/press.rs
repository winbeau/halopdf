//! A press on a closed paragraph, as in Word: on its letters it opens the paragraph and selects what the pointer goes over up
//! to the release, and on its frame, above or below the letters, a drag moves the paragraph and a click selects its box.

use egui::{Pos2, Rect, Vec2};
use halopdf_behavior::hit::HitShape;
use halopdf_behavior::{CursorIcon, PressPhase};
use halopdf_engine::{Document, Edit, ObjectKind, ObjectTarget};
use halopdf_pages::ui::{PageBody, PlacedPage, TextSelection, TextSpan};
use halopdf_ui::canvas_controls::SelectionOutline;
use halopdf_ui::contract::Show as _;

use super::{EDGE_REACH, ROOM, blocks_of, doc_rect, has_edges, open_by_click, open_editor, paragraph_box, rect_path, user_box};
use crate::QuickTool;
use crate::canvas::page_parts::{Owner, PageLayer, PagePart, PagePress};
use crate::canvas::{PageGeometry, PageSession, PageXform};
use crate::format_text_ui::chosen;

/// A press on the letters of a closed paragraph. The paragraph opens with it, and the letters from where it began to where
/// the pointer is are the editor's selection until the release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stroke {
    pub(super) page: usize,
    /// The paragraph, which can get another number before it opens: the text typed in another one goes on the page first.
    pub(super) block: usize,
    /// Its number when it was pressed, by which the part goes that holds the press.
    part: Option<usize>,
    /// Where the press began and where the pointer is, in the page's view space: a scroll or a zoom leaves them on their
    /// letters.
    pub(super) from: (f32, f32),
    pub(super) to: (f32, f32),
    /// The button is up.
    pub(super) released: bool,
}

impl Stroke {
    /// A press that went from `from` to `to` on `page`, on text that has no paragraph yet.
    pub(super) fn before_its_paragraph(page: usize, from: (f32, f32), to: (f32, f32)) -> Self {
        Stroke { page, block: usize::MAX, part: None, from, to, released: true }
    }

    /// Where the selection in the paragraph's editor ends: nowhere, when the page shows what is selected of several (`over`).
    pub(super) fn end_in_editor(&self, over: bool) -> (f32, f32) {
        if over { self.from } else { self.to }
    }

    /// Takes the `phase` of the press, on `page` as `xf` places it. `None` when the press was taken away.
    fn follow(mut self, phase: &PressPhase, xf: &PageXform) -> Option<Self> {
        match phase {
            PressPhase::Held { pos, .. } | PressPhase::DragStart { pos, .. } | PressPhase::Drag { pos, .. } => self.to = xf.screen_to_view(*pos),
            PressPhase::Release { pos, .. } => (self.to, self.released) = (xf.screen_to_view(*pos), true),
            PressPhase::Cancel { .. } => return None,
            _ => {}
        }
        Some(self)
    }
}

/// Forgets a press whose paragraph neither is open nor will be: its edit was refused, it became part of another one, or it
/// lies on its side.
pub(super) fn settle(session: &mut PageSession) {
    let Some(stroke) = session.stroke else { return };
    let open = session.line_editor.as_ref().is_some_and(|ed| (ed.page, ed.block) == (stroke.page, stroke.block));
    if !open && session.pending_text_open.is_none() && session.grouped_text_click.is_none() {
        session.stroke = None;
    }
}

/// Where a press at the closed paragraph `i` of `boxes` reaches: its box and the reach of its edges
/// ([`EDGE_REACH`]). Where that reach runs toward another box, it ends
/// halfway between them: of two boxes the pointer is level with the nearer one, and the arena's own
/// tie rule (the nearest centre) would not say that.
fn reach_of(boxes: &[Rect], i: usize) -> Rect {
    let Some(b) = boxes.get(i).copied() else { return Rect::NOTHING };
    let mut reach = b.expand(EDGE_REACH);
    for (j, other) in boxes.iter().enumerate() {
        if j == i || other.right() + EDGE_REACH < reach.left() || other.left() - EDGE_REACH > reach.right() {
            continue;
        }
        if other.top() >= b.bottom() {
            reach.max.y = reach.max.y.min((b.bottom() + other.top()) / 2.0);
        } else if other.bottom() <= b.top() {
            reach.min.y = reach.min.y.max((other.bottom() + b.top()) / 2.0);
        } else if other.left() >= b.right() {
            reach.max.x = reach.max.x.min((b.right() + other.left()) / 2.0);
        } else if other.right() <= b.left() {
            reach.min.x = reach.min.x.max((other.right() + b.left()) / 2.0);
        } else {
            // An overlapping box owns points inside its height ahead of this box's extended reach.
            if other.top() < b.top() {
                reach.min.y = reach.min.y.max(b.top());
            }
            if other.bottom() > b.bottom() {
                reach.max.y = reach.max.y.min(b.bottom());
            }
        }
    }
    reach
}

/// `rect` with its sides for its top and bottom: the rows of a page that lies on its side run down the screen.
fn turned(rect: Rect) -> Rect {
    Rect { min: egui::pos2(rect.min.y, rect.min.x), max: egui::pos2(rect.max.y, rect.max.x) }
}

/// Where a paragraph's frame begins, from its box inward (screen pixels): at the line itself under Edit text, whose frame
/// reaches out from there, and at the letters under Add text, whose presses beside the box start a new text.
fn frame_inside(tool: QuickTool) -> Option<f32> {
    match tool {
        QuickTool::EditText => Some(0.5),
        QuickTool::AddText => Some(ROOM),
        _ => None,
    }
}

/// Whether `at` is on the frame of the paragraph box `b`, which begins `inside` it, rather than on its letters: above or below
/// them on an upright page, where the sides set the width, else anywhere around them.
fn on_frame(b: Rect, inside: f32, upright: bool, at: Pos2) -> bool {
    let letters = b.shrink(inside);
    if upright { !letters.y_range().contains(at.y) } else { !letters.contains(at) }
}

/// Whether `at` is at a side of the paragraph box `b`, which sets its width: beside its letters, the first and the last of which
/// are text to their very edge.
pub(super) fn at_side(b: Rect, at: Pos2) -> bool {
    let letters = b.shrink(ROOM.min(b.width() / 4.0) + 0.05);
    b.expand(EDGE_REACH).contains(at) && !letters.x_range().contains(at.x)
}

/// The parts of Edit text's closed paragraphs on `page`: one for each, over its box and its edges'
/// reach. The open paragraph has none: its editor takes the pointer over its own rect. A paragraph has a frame that moves it,
/// which the cursor says where `pointer` is on it: where a press that is held began, else the pointer.
// PLAN: A-4 gives `page_parts(view, page, placed)`, but a paragraph's box needs the page's crop and
// turn (`doc.info`), which the session has no way to reach; `doc` is a parameter, as in A-5's
// `picture_parts` (pdf-canvas-w9 passes it).
pub(crate) fn page_parts(
    session: &PageSession,
    doc: &Document,
    placed: &PlacedPage,
    geo: PageGeometry<'_>,
    tool: QuickTool,
    pointer: Option<Pos2>,
) -> Vec<PagePart> {
    let page = placed.page;
    let Some(xf) = session.page_xform(page, geo) else { return Vec::new() };
    let info = &doc.info;
    let painting = session.brush.on;
    // The part a press began on stays there to the release, though its paragraph is open by then.
    let held = session.stroke.filter(|stroke| stroke.page == page && !stroke.released).and_then(|stroke| stroke.part);
    let open = session.line_editor.as_ref().filter(|e| e.page == page).map(|e| e.block).filter(|open| held != Some(*open));
    let blocks = blocks_of(session, doc, page);
    let boxes: Vec<Rect> = blocks.iter().map(|l| paragraph_box(&xf, info, page, l.rect)).collect();
    let upright = has_edges(info, page);
    let sideways: Vec<Rect> = if upright { Vec::new() } else { boxes.iter().copied().map(turned).collect() };
    let tight = tool == QuickTool::AddText || painting;
    let frame = frame_inside(tool).filter(|_| !painting && movable(session, page));
    let mut parts: Vec<PagePart> = blocks
        .iter()
        .zip(&boxes)
        .enumerate()
        .filter(|(block, _)| Some(*block) != open)
        .filter_map(|(block, (text, &bounds))| {
            let frame = frame.filter(|_| !text.invisible);
            let reach = match (tight, upright) {
                (true, _) => bounds,
                (false, true) => reach_of(&boxes, block),
                (false, false) if frame.is_some() => turned(reach_of(&sideways, block)),
                (false, false) => bounds,
            };
            let reach = reach.intersect(placed.rect);
            if !reach.is_positive() {
                return None;
            }
            let shape = if frame.is_some() || tight || !upright { HitShape::Rect(reach) } else { beside_corners(bounds, reach) };
            let cursor = match pointer {
                _ if painting => CursorIcon::Crosshair,
                Some(at) if reach.contains(at) && frame.is_some_and(|inside| on_frame(bounds, inside, upright, at)) => CursorIcon::Move,
                _ => CursorIcon::Text,
            };
            Some(PagePart::new(Owner::Paragraph { block }, page, shape, PageLayer::Text).cursor(cursor))
        })
        .collect();
    // The paragraph pressed can be gone by its number: the edit it waits for made two others one.
    if let Some(block) = held.filter(|held| *held >= blocks.len()) {
        parts.push(PagePart::new(Owner::Paragraph { block }, page, HitShape::Rect(placed.rect), PageLayer::Text).cursor(CursorIcon::Text));
    }
    parts
}

/// The shape of a paragraph that has no frame: its box `bounds`, and at its sides all of `reach`, but none of it above and
/// below the rest.
fn beside_corners(bounds: Rect, reach: Rect) -> HitShape {
    let inner = (bounds.width() / 4.0).min(EDGE_REACH);
    let left = (bounds.left() + inner).clamp(reach.left(), reach.right());
    let right = (bounds.right() - inner).clamp(reach.left(), reach.right());
    let top = bounds.top().clamp(reach.top(), reach.bottom());
    let bottom = bounds.bottom().clamp(reach.top(), reach.bottom());
    HitShape::Polygon(vec![
        egui::pos2(reach.left(), reach.top()),
        egui::pos2(left, reach.top()),
        egui::pos2(left, top),
        egui::pos2(right, top),
        egui::pos2(right, reach.top()),
        egui::pos2(reach.right(), reach.top()),
        egui::pos2(reach.right(), reach.bottom()),
        egui::pos2(right, reach.bottom()),
        egui::pos2(right, bottom),
        egui::pos2(left, bottom),
        egui::pos2(left, reach.bottom()),
        egui::pos2(reach.left(), reach.bottom()),
    ])
}

/// Whether a drag may move a paragraph on `page`: not while a paragraph there is open for typing, nor
/// while text that can't be drawn where it is being typed (#125) keeps the box where it is.
fn movable(session: &PageSession, page: usize) -> bool {
    session.line_editor.as_ref().is_none_or(|e| e.page != page) && session.content.blocked().is_none()
}

/// The box on screen of the paragraph `block` when a press that began at `start` is on its frame, which begins `inside` it. A
/// paragraph's number belongs to the document where the press began: after an edit it may name another one, which the press
/// isn't on. Recognized text has no frame: it lies unseen over the picture of its words, and moved alone it would be found and
/// copied elsewhere.
fn frame_at(doc: &Document, xf: &PageXform, page: usize, block: Option<&halopdf_engine::TextBlock>, (inside, start): (f32, Pos2)) -> Option<Rect> {
    let b = paragraph_box(xf, &doc.info, page, block.filter(|block| !block.invisible)?.rect);
    (b.expand(EDGE_REACH).contains(start) && on_frame(b, inside, has_edges(&doc.info, page), start)).then_some(b)
}

/// A press on a paragraph's part. On its letters it opens the paragraph (or, when another has changes, applies that one and
/// opens this next frame) and selects what it goes over ([`Stroke`]). On the frame it has under `tool`, a drag moves it on
/// release, which [`draw_move`] shows from the same press, and a click under Edit text selects its box.
pub(crate) fn paragraph_press(session: &mut PageSession, doc: &Document, press: &PagePress, geo: PageGeometry<'_>, tool: QuickTool) -> Option<Edit> {
    let Owner::Paragraph { block } = press.owner else { return None };
    if session.objects.input_blocked() {
        session.stroke = None;
        return None;
    }
    let page = press.page;
    let xf = session.page_xform(page, geo)?;
    let begins = matches!(press.phase, PressPhase::Down { .. }) || session.stroke.is_none() && press.phase.is_click();
    if session.brush.on {
        if begins {
            session.stroke = stroke_at(page, block, &press.phase, &xf);
            open_editor(session, doc, page, block, geo);
        }
    } else {
        if let Some(inside) = frame_inside(tool).filter(|_| session.stroke.is_none() && movable(session, page)) {
            let start = press.phase.start()?;
            let blocks = blocks_of(session, doc, page);
            if let Some(b) = frame_at(doc, &xf, page, blocks.get(block), (inside, start.origin)) {
                // Boxes are selected under Edit text only.
                if press.phase.is_click() && tool != QuickTool::EditText {
                    return open_by_click(session, doc, page, block, geo);
                }
                return frame_press(session, doc, (page, block, b), &press.phase, &xf);
            }
        }
        if begins {
            session.objects.clear();
            session.stroke = stroke_at(page, block, &press.phase, &xf);
            let edit = open_by_click(session, doc, page, block, geo);
            session.stroke = session.stroke.and_then(|stroke| stroke.follow(&press.phase, &xf));
            settle(session);
            return edit;
        }
    }
    session.stroke = session.stroke.and_then(|stroke| stroke.follow(&press.phase, &xf));
    if let Some(stroke) = session.stroke.filter(|_| tool == QuickTool::EditText && !session.brush.on && !press.phase.is_click()) {
        go_over(session, doc, page, (stroke.from, stroke.to), stroke.released);
    }
    settle(session);
    None
}

/// Follows a drag over text under Edit text, from `from` to `to` in the view space of `page`. One that goes on into another
/// paragraph selects on the page what lies between, as does one on a page that lies on its side, whose rows the open paragraph's
/// editor doesn't follow; once `released`, that is the Select tool's selection. Whether it is one. Text that was typed stays in its
/// paragraph, and so does the selection then.
pub(super) fn go_over(session: &mut PageSession, doc: &Document, page: usize, (from, to): ((f32, f32), (f32, f32)), released: bool) -> bool {
    let typed = session.line_editor.as_ref().is_none_or(|ed| ed.page != page || ed.has_changes());
    let turned = !has_edges(&doc.info, page);
    let mut over = || {
        let text = session.texts.get(&page)?.clone();
        let (first, last) = (text.nearest(from.0, from.1)?, text.nearest(to.0, to.1)?);
        let letters = chosen::letters_on(session, doc, page)?;
        // A space belongs to no paragraph: the letter beside it tells.
        let block = |glyph: usize| (glyph..text.glyphs.len()).chain((0..glyph).rev()).find_map(|glyph| letters.block_of(glyph));
        let (own, other) = (block(first)?, block(last)?);
        let kept = doc.text_blocks(page).get(own).is_some_and(|own| own.invisible);
        ((own != other || turned) && first != last && !kept).then(|| TextSelection::new(page, TextSpan::run(first, page, last)))
    };
    session.text.selection = if typed { None } else { over() };
    let is_one = session.text.selection.is_some();
    if is_one && released {
        (session.line_editor, session.stroke, session.wants_select) = (None, None, true);
    }
    is_one
}

/// The press in its first `phase`, on paragraph `block` of `page`.
fn stroke_at(page: usize, block: usize, phase: &PressPhase, xf: &PageXform) -> Option<Stroke> {
    let from = xf.screen_to_view(phase.start()?.origin);
    Some(Stroke { page, block, part: Some(block), from, to: from, released: false })
}

/// A press on the frame of paragraph `block` of `page`, whose box is `b`. Nothing moves when the pointer is released where it
/// began.
fn frame_press(
    session: &mut PageSession,
    doc: &Document,
    (page, block, b): (usize, usize, Rect),
    phase: &PressPhase,
    xf: &PageXform,
) -> Option<Edit> {
    let PressPhase::Release { start, pos, click, .. } = phase else { return None };
    if *click {
        crate::object_ui::select_box(session, doc, page, block);
        return None;
    }
    let delta = *pos - start.origin;
    doc.info.pages.get(page)?;
    // Translation must keep the selected source operators. Rewriting unchanged text
    // would also remove unrelated paragraphs that now overlap this one (#594).
    let (from, to) = (user_box(xf, &doc.info, page, b), user_box(xf, &doc.info, page, b.translate(delta)));
    (delta != Vec2::ZERO).then(|| Edit::MoveObjects {
        page,
        objects: vec![ObjectTarget { kind: ObjectKind::Text, index: block }],
        offset: [to[0] - from[0], to[1] - from[1]],
    })
}

/// The box of the paragraph being moved, where the pass's press has taken it.
pub(super) fn draw_move(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &PageSession,
    doc: &Document,
    (page, blocks): (usize, &[halopdf_engine::TextBlock]),
    (press, geo): (Option<&PagePress>, PageGeometry<'_>),
    tool: QuickTool,
) {
    let Some(press) = press.filter(|p| p.page == page && session.stroke.is_none()) else { return };
    let Owner::Paragraph { block } = press.owner else { return };
    let (PressPhase::DragStart { start, pos, .. } | PressPhase::Drag { start, pos, .. }) = &press.phase else { return };
    let Some(xf) = session.page_xform(page, geo).filter(|_| movable(session, page)) else { return };
    let Some(inside) = frame_inside(tool) else { return };
    let Some(b) = frame_at(doc, &xf, page, blocks.get(block), (inside, start.origin)) else { return };
    let path = [rect_path(doc_rect(&body.view, b.translate(*pos - start.origin)))];
    let _ = SelectionOutline::solid(tl!("Edit text & images").to_string(), &path).show_at(ui, body.rect);
}
