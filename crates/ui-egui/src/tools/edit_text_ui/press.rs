//! A press on a closed paragraph: the parts that take it, and what it does.

use craft::behavior::hit::HitShape;
use craft::behavior::{CursorIcon, PressPhase};
use craft::pages::ui::{PageBody, PlacedPage};
use craft::ui::canvas_controls::SelectionOutline;
use craft::ui::contract::Show as _;
use egui::{Rect, Vec2};
use halopdf_engine::{Edit, ObjectKind, ObjectTarget};

use super::{EDGE_REACH, blocks_of, doc_rect, has_edges, open_by_click, open_editor, paragraph_box, rect_path, user_box};
use crate::canvas::page_parts::{Owner, PageLayer, PagePart, PagePress};
use crate::canvas::{PageGeometry, PageSession};
use crate::format_text_ui::painter;

/// Where a press at the closed paragraph `i` of `boxes` reaches: its box and, on an upright page, the
/// reach of its edges ([`EDGE_REACH`]). Where that reach runs toward a box above or below, it ends
/// halfway between them: of two boxes the pointer is level with the nearer one, and the arena's own
/// tie rule (the nearest centre) would not say that.
fn reach_of(boxes: &[Rect], i: usize, upright: bool) -> Rect {
    let Some(b) = boxes.get(i).copied() else { return Rect::NOTHING };
    if !upright {
        return b;
    }
    let mut reach = b.expand(EDGE_REACH);
    for (j, other) in boxes.iter().enumerate() {
        if j == i || other.right() + EDGE_REACH < reach.left() || other.left() - EDGE_REACH > reach.right() {
            continue;
        }
        if other.top() >= b.bottom() {
            reach.max.y = reach.max.y.min((b.bottom() + other.top()) / 2.0);
        } else if other.bottom() <= b.top() {
            reach.min.y = reach.min.y.max((other.bottom() + b.top()) / 2.0);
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

/// The parts of Edit text's closed paragraphs on `page`: one for each, over its box and its edges'
/// reach, taking a click (opens it) and a drag (moves it). The open paragraph has none: its editor
/// takes the pointer over its own rect.
// PLAN: A-4 gives `page_parts(view, page, placed)`, but a paragraph's box needs the page's crop and
// turn (`doc.info`), which the session has no way to reach; `doc` is a parameter, as in A-5's
// `picture_parts` (pdf-canvas-w9 passes it).
pub(crate) fn page_parts(
    session: &PageSession,
    doc: &halopdf_engine::Document,
    page: usize,
    placed: &PlacedPage,
    geo: PageGeometry<'_>,
    adding_text: bool,
) -> Vec<PagePart> {
    let Some(xf) = session.page_xform(page, geo) else { return Vec::new() };
    let info = &doc.info;
    let painting = session.brush.on;
    // The part a press of the brush began on stays there to the release, though its paragraph is open by then.
    let held = session.brush.stroke.filter(|stroke| stroke.page == page).map(|stroke| stroke.block);
    let open = session.line_editor.as_ref().filter(|e| e.page == page).map(|e| e.block).filter(|open| held != Some(*open));
    let blocks = blocks_of(session, doc, page);
    let boxes: Vec<Rect> = blocks.iter().map(|l| paragraph_box(&xf, info, page, l.rect)).collect();
    let upright = has_edges(info, page);
    let adding_text = adding_text || painting;
    let cursor = match open {
        _ if painting => CursorIcon::Crosshair,
        Some(_) => CursorIcon::Text,
        None => CursorIcon::Move,
    };
    let recognized = |block: usize| blocks.get(block).is_some_and(|b| b.invisible);
    boxes
        .iter()
        .enumerate()
        .filter(|(block, _)| Some(*block) != open)
        .filter_map(|(block, &bounds)| {
            let reach = if adding_text { bounds } else { reach_of(&boxes, block, upright) }.intersect(placed.rect);
            if !reach.is_positive() {
                return None;
            }
            let shape = if adding_text || !upright {
                HitShape::Rect(reach)
            } else {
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
            };
            let cursor = if cursor == CursorIcon::Move && recognized(block) { CursorIcon::Text } else { cursor };
            Some(PagePart::new(Owner::Paragraph { block }, page, shape, PageLayer::Text).cursor(cursor))
        })
        .collect()
}

/// Whether a drag may move a paragraph on `page`: not while a paragraph there is open for typing, nor
/// while text that can't be drawn where it is being typed (#125) keeps the box where it is.
fn movable(session: &PageSession, page: usize) -> bool {
    session.line_editor.as_ref().is_none_or(|e| e.page != page) && session.content.blocked().is_none()
}

/// A press on a paragraph's part. A click opens the paragraph (or, when another has changes, applies
/// that one and opens this next frame); a drag of the body moves it on release, and nothing moves
/// when the pointer is released where it began. Recognized text lies unseen over the picture of its
/// words: moved alone it would be found and copied where they are not, so a drag opens it too. The drag is the press's own phases: nothing is held
/// between passes, and [`paragraph_controls`] draws the preview from the same press.
pub(crate) fn paragraph_press(session: &mut PageSession, doc: &halopdf_engine::Document, press: &PagePress, geo: PageGeometry<'_>) -> Option<Edit> {
    let Owner::Paragraph { block } = press.owner else { return None };
    let page = press.page;
    if session.objects.input_blocked() {
        return None;
    }
    if session.brush.on {
        brush_press(session, doc, page, block, &press.phase, geo);
        return None;
    }
    let PressPhase::Release { start, pos, click, .. } = &press.phase else { return None };
    if *click {
        return open_by_click(session, doc, page, block, geo);
    }
    if !movable(session, page) {
        return None;
    }
    let delta = *pos - start.origin;
    // Translation must keep the selected source operators. Rewriting unchanged text
    // would also remove unrelated paragraphs that now overlap this one (#594).
    let xf = session.page_xform(page, geo)?;
    doc.info.pages.get(page)?;
    let blocks = blocks_of(session, doc, page);
    let b = paragraph_box(&xf, &doc.info, page, blocks.get(block)?.rect);
    // A paragraph index belongs to the document where the press began: after an edit it may name
    // another paragraph, which the press did not start on.
    if !b.expand(EDGE_REACH).contains(start.origin) {
        return None;
    }
    if blocks.get(block)?.invisible {
        return open_by_click(session, doc, page, block, geo);
    }
    let (from, to) = (user_box(&xf, &doc.info, page, b), user_box(&xf, &doc.info, page, b.translate(delta)));
    (delta != Vec2::ZERO).then(|| Edit::MoveObjects {
        page,
        objects: vec![ObjectTarget { kind: ObjectKind::Text, index: block }],
        offset: [to[0] - from[0], to[1] - from[1]],
    })
}

/// A press on closed paragraph `block` of `page` with Format painter's brush: it opens at once, and the brush goes over its
/// letters ([`editor_session`]).
fn brush_press(session: &mut PageSession, doc: &halopdf_engine::Document, page: usize, block: usize, phase: &PressPhase, geo: PageGeometry<'_>) {
    let open = |session: &PageSession| session.line_editor.as_ref().is_some_and(|ed| (ed.page, ed.block) == (page, block));
    if !painter::stroke_on(session, page, block, phase) || open(session) {
        return;
    }
    open_editor(session, doc, page, block, geo);
    if !open(session) {
        // Text that lies on its side says so instead.
        session.brush.stroke = None;
    }
}

/// The box of the paragraph being dragged, where the pass's press has taken it.
pub(super) fn draw_move(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &PageSession,
    page: usize,
    (blocks, boxes): (&[halopdf_engine::TextBlock], &[Rect]),
    press: Option<&PagePress>,
) {
    let Some(press) = press.filter(|p| p.page == page) else { return };
    let Owner::Paragraph { block } = press.owner else { return };
    let (PressPhase::DragStart { start, pos, .. } | PressPhase::Drag { start, pos, .. }) = &press.phase else { return };
    if !movable(session, page) || blocks.get(block).is_none_or(|b| b.invisible) {
        return;
    }
    let Some(b) = boxes.get(block) else { return };
    // The press began on this paragraph's box, as at its release.
    if !b.expand(EDGE_REACH).contains(start.origin) {
        return;
    }
    let path = [rect_path(doc_rect(&body.view, b.translate(*pos - start.origin)))];
    let _ = SelectionOutline::solid(tl!("Edit text & images").to_string(), &path).show_at(ui, body.rect);
}
