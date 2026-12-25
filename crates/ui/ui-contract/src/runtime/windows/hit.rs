//! Window hit testing: resize edges, caption regions and exclusive parts.

#[cfg(doc)]
use super::WindowHost;
use crate::runtime::egui::{pass, widgets};
use crate::runtime::frame::{PassStep, PerViewport, Stamped, Stored};
use crate::runtime::pointer;
use egui::{Context, Id, Pos2, Rect, ViewportId};
use halopdf_behavior::PartRef;
use halopdf_window::Button;

/// An edge or corner a window resize starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResizeEdge {
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
    /// The left edge.
    Left,
    /// The right edge.
    Right,
    /// The top left corner.
    TopLeft,
    /// The top right corner.
    TopRight,
    /// The bottom left corner.
    BottomLeft,
    /// The bottom right corner.
    BottomRight,
}

crate::stays!(WindowHit);

/// What a part of the window does for the operating system: a press on it moves the window, resizes it from an edge,
/// or is a caption button. A component tags a part with it through `PartBuilder::exclusive`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowHit {
    /// Drags the window.
    Move,
    /// Resizes the window from the edge or corner.
    Resize(ResizeEdge),
    /// A caption button.
    Caption(Button),
}

/// Where the exclusive parts of one window lie, in points of its viewport. Read it with [`WindowHost::caption_regions`].
#[derive(Clone, Debug, PartialEq, Default)]
#[non_exhaustive]
pub struct CaptionRegions {
    /// The caption buttons.
    pub buttons: Vec<(Button, Rect)>,
    /// The edge and corner zones.
    pub edges: Vec<(ResizeEdge, Rect)>,
    /// The areas that drag the window.
    pub moves: Vec<Rect>,
    /// For each drag area, at the same index in `moves`, the parts where an in-app hit lies over its band: an
    /// interactive widget shown above the band's component, such as a bar's button or menu. A press there goes to
    /// that widget under the press-target rule (8.3), so the window does not move from that area there. A cover
    /// belongs to its own area only: a drag area shown above another (a modal's strip over the title bar) covers
    /// the lower one and still answers itself.
    pub covers: Vec<Vec<Rect>>,
}

impl CaptionRegions {
    /// What lies at `point`: a button wins over an edge, and an edge over a drag area. A drag area answers only where
    /// none of its covers lies, so its band is the top in-app hit there.
    pub fn hit(&self, point: Pos2) -> Option<WindowHit> {
        let moves =
            || self.moves.iter().zip(&self.covers).any(|(rect, covers)| rect.contains(point) && !covers.iter().any(|cover| cover.contains(point)));
        self.buttons
            .iter()
            .find(|(_, rect)| rect.contains(point))
            .map(|(button, _)| WindowHit::Caption(*button))
            .or_else(|| self.edges.iter().find(|(_, rect)| rect.contains(point)).map(|(edge, _)| WindowHit::Resize(*edge)))
            .or_else(|| moves().then_some(WindowHit::Move))
    }
}

/// The regions the parts `parts` of the running pass declare; `None` for none. A drag area's covers are read from
/// the pass's widgets, so this runs at the end of the pass.
fn regions_of(ctx: &Context, viewport: ViewportId, parts: &[ExclusivePart]) -> Option<CaptionRegions> {
    if parts.is_empty() {
        return None;
    }
    let mut regions = CaptionRegions::default();
    for ExclusivePart { owner, part, hit, rect } in parts {
        match hit {
            WindowHit::Move => {
                regions.moves.push(*rect);
                regions.covers.push(covers_of(ctx, viewport, *owner, *part, *rect));
            }
            WindowHit::Resize(edge) => regions.edges.push((*edge, *rect)),
            WindowHit::Caption(button) => regions.buttons.push((*button, *rect)),
        }
    }
    Some(regions)
}

/// The parts of the drag area `band`, the part `part` of the component `owner`, where an in-app hit lies over it,
/// clipped to the band: each interactive egui widget of the running pass that egui's hit test puts above the
/// component's widgets, and each of the component's own shapes that a press there goes to instead of the band (a
/// member over it, a higher part). The component's widgets resolve as the component (8.3), so they are not hits
/// over the band themselves.
fn covers_of(ctx: &Context, viewport: ViewportId, owner: Id, part: PartRef, band: Rect) -> Vec<Rect> {
    let over = pointer::over_part(ctx, viewport, owner, part);
    widgets::above(ctx, owner, &over.widgets)
        .into_iter()
        .chain(over.above)
        .map(|cover| cover.intersect(band))
        .filter(|cover| cover.is_positive())
        .collect()
}

/// Keeps the regions of the running pass's exclusive parts for [`WindowHost::caption_regions`].
pub(super) fn publish_regions(ctx: &Context, viewport: ViewportId) {
    let parts = with_exclusive(ctx, viewport, |exclusive| exclusive.current.clone());
    let regions = regions_of(ctx, viewport, &parts);
    with_exclusive(ctx, viewport, |exclusive| exclusive.done = regions);
}

/// An exclusive part as its component declared it.
#[derive(Clone, Debug)]
struct ExclusivePart {
    owner: Id,
    part: PartRef,
    hit: WindowHit,
    rect: Rect,
}

/// A viewport's exclusive parts: those the running pass declared so far, and the regions of its last complete pass.
#[derive(Default)]
pub(super) struct Exclusive {
    current: Vec<ExclusivePart>,
    pub(super) done: Option<CaptionRegions>,
}

impl Stored for Exclusive {}

pub(super) fn with_exclusive<R>(ctx: &Context, viewport: ViewportId, f: impl FnOnce(&mut Exclusive) -> R) -> R {
    PerViewport::<Stamped<Exclusive>>::with_pass(
        ctx,
        viewport,
        pass::pass_nr(ctx, viewport),
        |exclusive, step| {
            exclusive.current.clear();
            if matches!(step, PassStep::Skipped) {
                exclusive.done = None;
            }
        },
        f,
    )
}

/// Records that `part` of the component `owner` is, over `rect`, what `hit` says for the running viewport's window. A
/// part declared again in the same pass replaces its entry. A settled memoized view that replays its last run declares
/// its parts again, so a settled title bar keeps its caption regions.
pub(crate) fn note_exclusive(ctx: &Context, owner: Id, part: PartRef, hit: WindowHit, rect: Rect) {
    crate::runtime::replay::journal(ctx, || (owner, part, hit, rect), |ctx, &(owner, part, hit, rect)| note_exclusive(ctx, owner, part, hit, rect));
    with_exclusive(ctx, pass::current_viewport(ctx), |exclusive| {
        let entry = ExclusivePart { owner, part, hit, rect };
        match exclusive.current.iter_mut().find(|held| held.owner == owner && held.part == part) {
            Some(held) => *held = entry,
            None => exclusive.current.push(entry),
        }
    });
}
