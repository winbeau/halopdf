//! The ribbon: a tab strip over a scrolling row of command groups.

pub(crate) mod gallery;
mod group;
mod plan;
#[cfg(feature = "suite")]
pub(crate) mod stories;

use std::borrow::Cow;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::Arc;

use craft_behavior::{CanvasTransform, EditEvent, IconId, Insets, Metrics, Mixed, SelectionChange, Sense, keyed};
use craft_keymap::CommandRef;
use craft_ui::buttons::IconButton;
use craft_ui::contract::overlay::Anchor;
use craft_ui::contract::{
    Access, Bind, BodyCx, CollectionEvent, Common, Component, Container, ContainerProps, Cx, MemoKey, MemoProps, MemoView, NoValue, Outbox, Outcome,
    Props as _, Role, Scroll, Show as _, ShowCollection as _, ShowContainer as _, Sizing, Trigger, clicked, scroll_step,
};
use craft_ui::layout_components::Row;
use craft_ui::menu::Menu;
use craft_ui::runtime::env::{Env, Label};
use craft_ui::runtime::inspect;
use craft_ui::runtime::memory::with_session;
use craft_ui::runtime::motion::{Animate as _, spec};
use craft_ui::style::{ComponentStyle, StyleCx};
use craft_ui::tabs::{StripEnd, Tab, TabKind, TabRole, TabStrip, TabStripOutput};
use egui::{Id, Pos2, Rect, Response, Ui, Vec2, vec2};

pub(in crate) use craft_ui::buttons::GroupLevel; /*G0*/
pub(in crate) use craft_ui::buttons::RibbonLook; /*G0*/
pub(in crate) use gallery::Gallery; /*G1*/
pub(in crate) use gallery::GalleryFace; /*G1*/
pub(in crate) use gallery::GalleryItem; /*G1*/
pub(in crate) use gallery::GalleryMore; /*G1*/
 /*G1*/
pub(in crate) use group::RibbonGroup; /*G2*/
pub(in crate) use group::SmallRows; /*G2*/
pub(in crate) use group::small_rows; /*G2*/
 /*G3*/
pub(in crate) use plan::plan; /*G3*/

type ContextMenuBody<'a> = &'a mut dyn FnMut(&mut Ui, &RibbonMenuRequest, &mut BodyCx<'_>);

craft_ui::words! {
    /// The words of the ribbon's own controls.
    struct RibbonWords {
        scroll_left: "ribbon.scrollLeft" = "Scroll left";
        scroll_right: "ribbon.scrollRight" = "Scroll right";
        context_menu: "ribbon.contextMenu" = "Ribbon menu";
    }
}

/// The ribbon: a [`TabKind::Ribbon`](craft_ui::tabs::TabKind) strip over a scrolling group row,
/// with minimise and a context menu. The strip and the row show inside one inspected region
/// (`inspect::record`), whose record ([`RibbonOutput::controls`]) gives each control's rect and
/// command, and [`RibbonOutput::tab_ids`] says which recorded element is which tab. On a tab change
/// the group row slides in from the side on which the new tab lies relative to the old one
/// (mirrored in right-to-left), through one `Tween`; with reduce motion the new content shows at
/// rest.
///
/// A context request (a secondary click, the Menu key or Shift+F10) on a tab, a control or the row's
/// background opens the ribbon's own menu, whose rows the app's [`context_menu`](Ribbon::context_menu)
/// body shows for that request. The ribbon holds the request while the menu is open, and focus goes back
/// where it was when the menu closes by key.
#[must_use = "show the ribbon with `show`"]
#[derive(craft_ui::contract::Pattern)]
#[pattern(probe(Ribbon<'static, usize>))]
pub(in crate) struct Ribbon<'a, T: Clone + Eq + Hash + Send + Sync + Debug + 'static> {
    label: Label,
    tabs: &'a [RibbonTab<T>],
    shown: Bind<'a, T>,
    trailing: &'a [StripEnd<'a>],
    minimised: Option<Bind<'a, bool>>,
    /// The body of the context menu: the rows for the request that opened it.
    context_menu: Option<ContextMenuBody<'a>>,
    /// The icon sides of the groups' buttons.
    icons: RibbonLook,
    /// The icon of every group's dialog launcher.
    launcher: IconId,
}

impl<'a, T: Clone + Eq + Hash + Send + Sync + Debug + 'static> Ribbon<'a, T> {
    /// A ribbon named `label` over `tabs`, showing the tab `shown` binds.
    pub(in crate) fn new(label: impl Into<Label>, tabs: &'a [RibbonTab<T>], shown: Bind<'a, T>) -> Self {
        Ribbon {
            label: label.into(),
            tabs,
            shown,
            trailing: &[],
            minimised: None,
            context_menu: None,
            icons: RibbonLook::default(),
            launcher: IconId::new("maximize_2"),
        }
    }

    /// The rows of the ribbon's context menu. The ribbon opens its menu on a context request and runs `body` inside
    /// it on every pass the menu is open, with the request that opened it: the command of the control it was on, or
    /// none on a tab or the row's background. Without a body a context request opens nothing.
    pub(in crate) fn context_menu(mut self, body: &'a mut dyn FnMut(&mut Ui, &RibbonMenuRequest, &mut BodyCx<'_>)) -> Self {
        self.context_menu = Some(body);
        self
    }

    /// Items at the reading end of the tab strip, after the tabs.
    pub(in crate) fn trailing(mut self, items: &'a [StripEnd<'a>]) -> Self {
        self.trailing = items;
        self
    }

    /// Whether the group row is minimised, bound to the app's state. A double click on a tab toggles it through a
    /// write-through binding.
    pub(in crate) fn minimised(mut self, minimised: Bind<'a, bool>) -> Self {
        self.minimised = Some(minimised);
        self
    }

    /// The key of the tab shown: the binding's, else the first tab's.
    /// How the groups' controls look (`RibbonLook`): an app whose ribbon icons, menu arrows or small rows differ
    /// from its other controls sets them here. The framework's look by default.
    pub(in crate) fn look(mut self, look: RibbonLook) -> Self {
        self.icons = look;
        self
    }

    /// The icon of every group's dialog launcher: an app's own glyph in place of the framework's.
    pub(in crate) fn launcher_icon(mut self, icon: IconId) -> Self {
        self.launcher = icon;
        self
    }

    fn current(&mut self) -> Option<T> {
        let bound = self.shown.reborrow().get().and_then(|value| value.same().cloned());
        bound.or_else(|| self.tabs.first().map(|tab| tab.key.clone()))
    }

    /// Shows the strip and the group row of the shown tab; `body` fills the row for that tab.
    ///
    /// The tab a click picks comes back in [`RibbonOutput::shown`]; the app applies it to its own state. A request
    /// the pass's input made (a context request, a double click) is taken in the pass that received that input: the
    /// framework records it in that pass's real run only, so a second pass of the frame takes none. The context menu
    /// it opened stays open on later passes until it closes.
    pub fn show(self, ui: &mut Ui, mut body: impl FnMut(&mut RibbonRow<'_>, &T)) -> RibbonOutput<T> {
        self.show_with(ui, &mut |ui, room, key| Some(groups_row(ui, room, None, &mut |row| body(row, key))))
    }

    /// [`show`](Self::show) with a row the framework keeps: `body` runs only in a pass in which something it reads
    /// changed, and otherwise the row of its last run is added again (a [`MemoView`], whose rules hold here). So `body`
    /// is a `fn` whose only inputs are the tab and `state`, which holds everything it reads of the app, the interface
    /// language included where it translates its texts; the states of the commands it binds are the framework's to
    /// follow. What its controls report goes to the app through the outbox, into `events`.
    ///
    /// Where the body around the ribbon measures it, as a window's shell does in every pass its page scrolls, the row
    /// takes the height it last showed at with the same tab and `state`, without running `body`: the groups fill the
    /// row's line at every width. The run that shows follows in the same pass and corrects a height that changed.
    pub(in crate) fn show_kept<S: MemoProps, E: MemoProps>(
        self,
        ui: &mut Ui,
        state: &S,
        events: &mut Vec<E>,
        body: fn(&mut RibbonRow<'_>, &T, &S, &mut Outbox<'_, E>),
    ) -> RibbonOutput<T>
    where
        T: MemoProps,
    {
        self.show_with(ui, &mut |ui, room, tab| {
            let ctx = ui.ctx().clone();
            let (slot, of) = (room.base.with("row_height"), MemoKey::of(&(room, tab, state)));
            let measuring = ui.is_sizing_pass() || craft_ui::runtime::measure::active(&ctx);
            let last = with_session(&ctx, slot, |last: &mut RowHeight| last.clone());
            let width = ui.available_width();
            if measuring && width.is_finite() && last.of == Some(of) {
                craft_ui::layout::place_in_flow(ui, Vec2::new(width, last.height));
                return None;
            }
            let kept = KeptRow { room, tab, state, of, events: Outbox::new(events), body };
            let kept = MemoView::new("ribbon.row", kept, |kept: &mut KeptRow<'_, T, S, E>, ui: &mut Ui| {
                groups_row(ui, kept.room, Some(kept.of), &mut |row| (kept.body)(row, kept.tab, kept.state, &mut kept.events))
            });
            let shown = kept.show(ui);
            if let Some((_, row, _)) = shown.as_ref().filter(|_| !measuring) {
                with_session(&ctx, slot, |last: &mut RowHeight| *last = RowHeight { of: Some(of), height: row.height() });
            }
            shown
        })
    }

    /// The ribbon with the row of the shown tab that `groups` shows.
    fn show_with(mut self, ui: &mut Ui, groups: &mut GroupsFn<'_, T>) -> RibbonOutput<T> {
        let current = self.current();
        let minimised = self.minimised.as_mut().and_then(|bind| bind.reborrow().get()).and_then(|value| value.same().copied()).unwrap_or(false);
        let id = ui.scope_id().with(self.label.as_str());
        let tabs = self.tabs;
        let trailing = self.trailing;
        let icons = self.icons;
        let launcher = self.launcher.clone();
        let strip_label = self.label.clone();
        let label_of = |key: &T| tabs.iter().find(|tab| tab.key == *key).map_or(Label::Empty, |tab| tab.label.clone());
        let role_of = |key: &T| tabs.iter().find(|tab| tab.key == *key).map_or(TabRole::Standard, |tab| tab.role);

        let ((strip, region), controls) = inspect::record(ui, id, |ui| {
            let strip: Option<TabStripOutput<T>> = (!tabs.is_empty()).then(|| {
                let keys: Vec<T> = tabs.iter().map(|tab| tab.key.clone()).collect();
                let source = keyed(&keys, |key: &T| key.clone()).with_text(|key: &T| Cow::Owned(label_of(key).as_str().to_owned()));
                let strip: TabStrip<'_, T> = TabStrip::new(strip_label).kind(TabKind::Ribbon).roles(role_of);
                // PLAN: `TabStrip::trailing(&[StripEnd])` is rb.R3 (ribbon-w1) and is not in this tree yet; this call compiles once it lands.
                let mut strip = strip.trailing(trailing);
                if let Some(key) = current.clone() {
                    strip = strip.shown(key);
                }
                // The look reaches the strip too: its tabs' ink and underline (`RibbonLook::tabs`).
                craft_ui::runtime::env::with_env(
                    ui,
                    |overrides| {
                        overrides.values.set(icons);
                    },
                    |ui| strip.show_items(ui, &source, &mut |key: &T, _| Tab::new(label_of(key)).role(role_of(key))),
                )
            });
            let region = match (&current, minimised) {
                (Some(key), false) => Some(craft_ui::runtime::env::with_env(
                    ui,
                    |overrides| {
                        overrides.values.set(icons);
                    },
                    |ui| show_row(ui, id, tabs, key, (icons, &launcher), groups),
                )),
                _ => None,
            };
            (strip, region)
        });

        let mut chosen: Option<T> = None;
        let mut toggle = false;
        let mut picked: Option<T> = None;
        let mut pressed: Option<T> = None;
        let mut asked: Option<(RibbonMenuRequest, Asker)> = None;
        let mut strip_response: Option<Response> = None;
        let mut tab_ids: Vec<(T, Id)> = Vec::new();
        if let Some(strip) = strip {
            for event in &strip.response.events {
                match event {
                    CollectionEvent::Selection(SelectionChange::Set(keys)) => chosen = keys.last().cloned().or(chosen),
                    CollectionEvent::Activate(_) if strip.response.activation_clicks == 2 => toggle = true,
                    CollectionEvent::Activate(key) => pressed = Some(key.clone()),
                    _ => {}
                }
            }
            // Each tab the strip shows reports its access node in its row; a tab in the overflow menu has no row.
            tab_ids = strip.response.shown.iter().map(|row| (row.key.clone(), row.id)).collect();
            picked = strip.picked;
            // The second click of a double click has collapsed or shown the row already, on its press.
            let clicked = ui.input(|input| {
                let pointer = &input.pointer;
                let single = pointer.primary_clicked() && !pointer.button_double_clicked(egui::PointerButton::Primary);
                single.then(|| pointer.interact_pos()).flatten()
            });
            let under = clicked.and_then(|at| strip.response.shown.iter().find(|row| row.rect.contains(at)));
            pressed = pressed.or_else(|| picked.clone()).or_else(|| under.map(|row| row.key.clone()));
            asked = strip.menu.map(|request| (RibbonMenuRequest { command: None, at: request.at }, Asker::Strip));
            strip_response = Some(strip.response.response.clone());
        }
        if toggle && let Some(bind) = self.minimised.as_mut() {
            let _ = bind.reborrow().apply(&EditEvent::set(Mixed::Same(minimised), !minimised, Arc::from("ribbon.minimise"), None));
        }
        if let Some(request) = region.as_ref().and_then(|region| row_request(region, controls.as_deref())) {
            asked = Some((request, Asker::Row));
        }
        if let Some(body) = self.context_menu.take() {
            let openers = Openers { strip: strip_response.as_ref(), row: region.as_ref().map(|region| &region.response) };
            context_menu(ui, id, asked, openers, body);
        }
        let tabs_rect = strip_response.as_ref().map(|response| response.rect);
        RibbonOutput { shown: chosen.or(current), picked, pressed, tab_ids, controls, tabs: tabs_rect }
    }
}

/// Which of the ribbon's regions asked for its context menu: the menu hangs from that region's response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asker {
    /// The tab strip, for a tab.
    Strip,
    /// The group row, for a control or its background.
    Row,
}

/// The responses of this pass the ribbon's context menu can hang from; `None` for a region not shown.
struct Openers<'r> {
    strip: Option<&'r Response>,
    row: Option<&'r Response>,
}

/// The context menu the ribbon holds open: the request that opened it and the region that asked, and the frame the
/// ribbon last showed in. It is the menu's open-popup state, kept in the ribbon's own slot.
#[derive(Clone, Default)]
struct HeldMenu {
    menu: Option<(RibbonMenuRequest, Asker)>,
    frame: u64,
}

/// Shows the ribbon `id`'s context menu while it is open: `asked`, this pass's request, opens it (or moves it to the
/// new request), and `body` shows its rows. The menu hangs from this pass's response of the region that asked, at the
/// request's point; the held request goes when the menu closes or that region is not shown.
fn context_menu(
    ui: &mut Ui,
    id: Id,
    asked: Option<(RibbonMenuRequest, Asker)>,
    openers: Openers<'_>,
    body: &mut dyn FnMut(&mut Ui, &RibbonMenuRequest, &mut BodyCx<'_>),
) {
    let slot = id.with("context_menu");
    let frame = ui.ctx().cumulative_frame_nr();
    let held = with_session(ui.ctx(), slot, |held: &mut HeldMenu| {
        // A frame without the ribbon closed its menu with it: the request must not open the menu again when the
        // ribbon shows again.
        if held.frame.saturating_add(1) < frame {
            held.menu = None;
        }
        if asked.is_some() {
            held.menu = asked;
        }
        held.frame = frame;
        held.menu.clone()
    });
    let Some((request, asker)) = held else { return };
    let opener = match asker {
        Asker::Strip => openers.strip,
        Asker::Row => openers.row,
    };
    let mut open = opener.is_some();
    if let Some(opener) = opener {
        let words = Env::of(ui).words::<RibbonWords>();
        let shown = Menu::new(words.context_menu.clone())
            .opened_by(opener, Trigger::Manual)
            .anchor(Anchor::Point(request.at))
            .open(Bind::bound(&mut open))
            .show(ui, |ui, cx| body(ui, &request, cx));
        if shown.output.closed.is_some() {
            open = false;
        }
    }
    if !open {
        with_session(ui.ctx(), slot, |held: &mut HeldMenu| held.menu = None);
    }
}

/// What a row of groups showed: the id of its scrolling body, its rect and the rect of each group.
type RowShown = (Id, Rect, Vec<Rect>);

/// Shows the groups of a tab in the row's room; `None` when nothing showed.
type GroupsFn<'a, T> = dyn FnMut(&mut Ui, &RowRoom, &T) -> Option<RowShown> + 'a;

/// What the ribbon gives a row of groups.
#[derive(Clone, Debug, MemoProps)]
struct RowRoom {
    /// The ribbon's id (`RibbonRow::base`).
    base: Id,
    /// The row's least height, a title line included.
    least: f32,
    /// The room before the first group.
    start: f32,
    /// The height of every group's title line.
    title_line: f32,
    icons: RibbonLook,
    launcher: IconId,
}

/// The inputs of a kept row (`Ribbon::show_kept`).
#[derive(MemoProps)]
struct KeptRow<'a, T, S, E> {
    room: &'a RowRoom,
    tab: &'a T,
    state: &'a S,
    /// The key of the three above.
    of: u128,
    events: Outbox<'a, E>,
    #[memo_props(hash = "a fn captures nothing: its address names what it shows")]
    body: fn(&mut RibbonRow<'_>, &T, &S, &mut Outbox<'_, E>),
}

/// The height a kept row showed at, and the inputs it showed (`Ribbon::show_kept`).
#[derive(Clone, Default)]
struct RowHeight {
    of: Option<u128>,
    height: f32,
}

/// Shows the row that `body` fills with groups, scrolling where they are wider than the room. The row's line is as high
/// as its tallest group, at least `room.least`: every group fills the line, so the titles at the groups' feet share one
/// line. `of` is the key of what the groups show, where the caller knows it (`RibbonRow::of`).
fn groups_row(ui: &mut Ui, room: &RowRoom, of: Option<u128>, body: &mut dyn FnMut(&mut RibbonRow<'_>)) -> RowShown {
    let row = Row::new().scroll(Scroll::horizontal()).fill_width().least_height(room.least).show(ui, |ui, _| {
        // The groups start a regular pad in from the row's start edge, as the old ribbon's did.
        craft_ui::layout::place_in_flow(ui, Vec2::new(room.start, 0.0));
        let (title_line, icons, launcher) = (room.title_line, room.icons, room.launcher.clone());
        let mut row = RibbonRow { ui, base: room.base, groups: Vec::new(), leads: true, title_line, icons, launcher, of };
        body(&mut row);
        row.groups
    });
    (row.output.id, row.output.rect, row.inner.unwrap_or_default())
}

/// Shows the group row of the tab `key` in the region that senses its context requests. The row slides in from the
/// side the tab lies on relative to the tab shown before, and a row wider than the room scrolls, with an edge chevron
/// on each side that has groups out of view.
fn show_row<T: Clone + Eq + Hash + Send + Sync + Debug + 'static>(
    ui: &mut Ui,
    base: Id,
    tabs: &[RibbonTab<T>],
    key: &T,
    (icons, launcher): (RibbonLook, &IconId),
    groups: &mut GroupsFn<'_, T>,
) -> RegionOutput {
    let place = tabs.iter().position(|tab| tab.key == *key).unwrap_or(0) as f32;
    Region::new()
        .show(ui, |ui, cx| {
            // The tab's place is the tween: it starts at the previous tab's place, which the motion's memory holds, and
            // the gap to the target is how far the row still has to travel, on the side the new tab lies on. Under
            // reduce motion the tween is at its target at once, so the row shows at rest.
            let gap = place - cx.anim("place", place, spec::MOVE);
            let side = if cx.env.direction().is_rtl() { -1.0 } else { 1.0 };
            let distance = cx.style::<Region>().map_or(0.0, |style| style.slide);
            let lead = gap.clamp(-1.0, 1.0) * side * distance;
            let chevron = cx.style::<Region>().map_or(0.0, |style| style.chevron);
            // Rows a look sets stand a tight gap apart: three of them are the body's least height. On a card they touch,
            // and the least height is a large button's, so the card is as high on a tab without one.
            let tight = craft_ui::contract::Gap::Tight.points(ui);
            let least = match icons.row {
                0 => cx.style::<Region>().map_or(0.0, |style| style.body),
                row if icons.card => {
                    let line = cx.style::<Region>().map_or(0.0, |style| style.title);
                    let large = f32::from(icons.large) + f32::from(icons.lines.max(1)) * line + 3.0 * tight;
                    large.max(3.0 * f32::from(row))
                }
                row => 3.0 * f32::from(row) + 2.0 * tight,
            };
            // Untitled groups (`RibbonLook::untitled`) keep no title line.
            let title_line = if icons.untitled { 0.0 } else { cx.style::<Region>().map_or(0.0, |style| style.title) };
            let start = cx.style::<Region>().map_or(0.0, |style| style.start);
            // The row moves through the slide container's own offset, which places its body on a layer of its own.
            let room = RowRoom { base, least: least + title_line, start, title_line, icons, launcher: launcher.clone() };
            let shown = Region::slide(lead).show(ui, |ui, _| groups(ui, &room, key)).inner.flatten();
            if let Some((owner, view, groups)) = shown {
                chevrons(ui, owner, view, &groups, chevron, lead);
            }
        })
        .output
}

/// The edge chevrons of a row `view` whose `groups` do not all show: one at each edge that has a group past it, each
/// stepping the scrolling body `owner` by one group toward its side (`contract::scroll_step`). `view` and `groups` are
/// in the points of the row's layer, which the slide offsets by `lead`; the chevrons sit at the edges as they show.
/// `width` is a chevron's width.
fn chevrons(ui: &mut Ui, owner: Id, view: Rect, groups: &[Rect], width: f32, lead: f32) {
    // Half a point past the edge counts as inside: less than a pixel shows at any scale.
    let left = groups.iter().any(|group| group.min.x < view.min.x - 0.5);
    let right = groups.iter().any(|group| group.max.x > view.max.x + 0.5);
    let words = Env::of(ui).words::<RibbonWords>();
    let edges = view.translate(vec2(lead, 0.0));
    let size = Vec2::new(width, view.height());
    for (on, right_side, icon, name) in
        [(left, false, "chevron_left", words.scroll_left.clone()), (right, true, "chevron_right", words.scroll_right.clone())]
    {
        if !on {
            continue;
        }
        let at =
            if right_side { Rect::from_min_size(Pos2::new(edges.max.x - width, edges.min.y), size) } else { Rect::from_min_size(edges.min, size) };
        let button = IconButton::new(IconId::new(icon)).label(name).focusable(false).show_at(ui, at);
        if clicked(&button.response) {
            scroll_step(ui.ctx(), owner, view, groups, right_side);
        }
    }
}

/// The context request of the group row, from the framework's requests of this pass: the deepest control of the
/// ribbon's record with a bound command that asked (a secondary click on it, or the Menu key or Shift+F10 while it
/// held focus), else the region itself when its background asked. A request on a tab is the strip's.
fn row_request(region: &RegionOutput, recorded: Option<&inspect::Recorded>) -> Option<RibbonMenuRequest> {
    let control = recorded.and_then(|recorded| {
        region
            .requests
            .iter()
            .filter_map(|(asked, rect)| {
                recorded
                    .elements
                    .iter()
                    .find(|element| element.id == *asked && element.part.is_none() && element.command.is_some())
                    .map(|element| (element, *rect))
            })
            .max_by_key(|(element, _)| element.depth)
    });
    match control {
        Some((element, rect)) => Some(RibbonMenuRequest { command: element.command.clone(), at: rect.left_bottom() }),
        None => region.own.map(|rect| RibbonMenuRequest { command: None, at: rect.left_bottom() }),
    }
}

/// One tab of the ribbon.
pub(in crate) struct RibbonTab<T> {
    key: T,
    label: Label,
    role: TabRole,
}

impl<T> RibbonTab<T> {
    /// A plain tab named `label` that `key` identifies.
    pub(in crate) fn new(key: T, label: impl Into<Label>) -> Self {
        RibbonTab { key, label: label.into(), role: TabRole::Standard }
    }

    /// Makes the tab a contextual one: it shows only while its context is on.
    pub(in crate) fn contextual(mut self) -> Self {
        self.role = TabRole::Contextual;
        self
    }
}

/// The row of groups the ribbon's body fills for the shown tab.
pub(in crate) struct RibbonRow<'a> {
    ui: &'a mut Ui,
    /// The ribbon's id: each group's id is made under it, so it stays the same in every sweep of the row.
    base: Id,
    /// The rect of each group this run of the row showed, in order: the units the edge chevrons step by.
    groups: Vec<Rect>,
    /// Whether the next group is the first of the row, which no separator stands before.
    leads: bool,
    /// The height of every group's title line, the launcher's side: one line of the caption role.
    title_line: f32,
    /// The icon sides of the groups' buttons (`Ribbon::icons`).
    icons: RibbonLook,
    /// The icon of every group's dialog launcher (`Ribbon::launcher_icon`).
    launcher: IconId,
    /// The key of what the row shows, in a kept row: while it is the same, so is what its groups take.
    of: Option<u128>,
}

/// What the ribbon reports for a pass.
pub(in crate) struct RibbonOutput<T> {
    /// The tab shown after this pass.
    pub(in crate) shown: Option<T>,
    /// The tab the user picked this pass.
    pub(in crate) picked: Option<T>,
    /// The tab clicked this pass, the one shown included, or activated from the keyboard: an app whose ribbon is
    /// collapsed opens it then.
    pub(in crate) pressed: Option<T>,
    /// Each tab shown this pass with the id of its access node, which its element in
    /// [`controls`](RibbonOutput::controls) stands for (`Element::node`; a keytip's place); a tab in the overflow menu
    /// has none.
    pub(in crate) tab_ids: Vec<(T, Id)>,
    /// The inspected record of the strip and the row: each control's rect and command.
    pub(in crate) controls: Option<Arc<inspect::Recorded>>,
    /// The tab row's rect this pass; `None` while no strip shows.
    pub(in crate) tabs: Option<Rect>,
}

/// A request for the ribbon's context menu, on a control, a tab or the row's background.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub(in crate) struct RibbonMenuRequest {
    /// The command of the control the request is for, when it has one; none on a tab or the row's background.
    pub(in crate) command: Option<CommandRef>,
    /// Where the menu opens.
    pub(in crate) at: Pos2,
}

impl RibbonMenuRequest {
    /// A request for the menu of the control of `command`, if any, opening at `at`.
    pub(in crate) const fn new(command: Option<CommandRef>, at: Pos2) -> Self {
        RibbonMenuRequest { command, at }
    }
}

/// The style of the row's regions: the slide distance and the edge chevrons' width.
/// How opaque the raised surface lies over the chrome in a looks body fill: 60 %, the old ribbons band (249 over the
/// 240 bars of the light theme).
const BODY_LIFT: u8 = 153;

#[derive(Clone, Debug, PartialEq, ComponentStyle)]
struct RegionStyle {
    #[style(metrics)]
    metrics: Metrics,
    /// How far the row travels as a tab change slides it in (`motion.slide`).
    slide: f32,
    /// The width of an edge chevron: a hit target's.
    chevron: f32,
    /// The least height of the group row's body, under which each group's title sits: three controls stacked with the
    /// row gap between them, the ribbon's three rows of small buttons. Taller content lowers every title with it.
    body: f32,
    /// The height of a group's title line, directly under its body: one line of the caption role
    /// (`typography.caption.line_height`), which the dialog launcher's square also takes.
    title: f32,
    /// The room before the first group (`space.pad.regular`), as the old ribbon kept it.
    start: f32,
    /// The body's own fill where the look asks for one (`RibbonLook::body`): the raised surface laid thinly
    /// over the chrome (`BODY_LIFT`), a band lighter than the bars around it.
    fill: Option<craft_ui::style::StyleColor>,
    /// The body's card where the look asks for one (`RibbonLook::card`).
    card: Option<CardLook>,
}

/// The ribbon body's card (`RibbonLook::card`): the raised surface with the surface round and a light shadow in the
/// theme's shadow colour, `margin` in from the region's sides and foot and `top` from its top.
#[derive(Clone, Debug, PartialEq)]
struct CardLook {
    fill: craft_ui::style::StyleColor,
    shadow: craft_ui::style::StyleColor,
    radius: f32,
    margin: f32,
    top: f32,
    /// The shadow's offset down and its blur: a hairline under the card.
    drop: f32,
}

/// What a row region reports.
struct RegionOutput {
    response: Response,
    /// The region's own context request of this pass (a secondary click on its background), at this rect.
    own: Option<Rect>,
    /// Every context request of this pass made by the time the region finished, those of its controls among them.
    requests: Vec<(Id, Rect)>,
}

impl Outcome for RegionOutput {
    type Value = NoValue;

    fn response(&self) -> &Response {
        &self.response
    }

    fn unshown(response: Response) -> Option<Self> {
        Some(RegionOutput { response, own: None, requests: Vec::new() })
    }
}

/// A region of the group row: the outer one takes the ribbon's width, senses secondary presses on its surface and
/// reports the context requests of its controls (`Cx::context_requests`); the inner one (`slide`) shows the row
/// through its offset while a tab change slides it in.
#[derive(craft_ui::contract::Component, craft_ui::contract::Props)]
#[component(container, unregistered)]
struct Region {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    /// Whether the region is the outer one, which senses context presses on its surface and paints the body's ground.
    #[style_key]
    senses: bool,
}

impl Region {
    /// The outer region.
    fn new() -> Self {
        Region { common: Common::new(), props: ContainerProps::new().sizing(Sizing::FillWidth), senses: true }
    }

    /// The inner region, its body offset by `lead` along x.
    fn slide(lead: f32) -> Self {
        let props = ContainerProps::new().sizing(Sizing::FillWidth).transform(CanvasTransform::new(1.0, vec2(lead, 0.0)));
        Region { common: Common::new(), props, senses: false }
    }
}

impl Component for Region {
    const ROLE: Role = Role::GROUP;
    const ALT_ROLES: &'static [Role] = &[Role::None];
    type Style = RegionStyle;
    type Output = RegionOutput;

    fn style(cx: &StyleCx<'_>, key: RegionStyleKey) -> RegionStyle {
        // Three rows of small buttons, at the look's row height where it sets one (`RibbonLook::row`): a stacked
        // button is about that tall, so the titles sit right under the controls instead of below a band of room.
        let look = cx.env::<RibbonLook>();
        let row = if look.row > 0 { f32::from(look.row) } else { cx.control().height };
        let body = 3.0 * row + 2.0 * cx.tokens.space.gap.row;
        let title = cx.tokens.typography.caption.line_height;
        let (space, colors) = (&cx.tokens.space, &cx.tokens.color);
        let card = look.card.then(|| CardLook {
            fill: cx.color(colors.surface.raised),
            shadow: cx.color(colors.surface.shadow),
            radius: cx.tokens.shape.radius.surface,
            margin: space.gap.inline,
            top: space.gap.tight,
            drop: cx.tokens.stroke.thin,
        });
        // The groups stand inside the card, a tight gap clear of its top and foot, so a large button's focus ring does.
        let padding = card.as_ref().filter(|_| key.senses).map(|card| {
            let (side, clear) = (space.pad.control, space.gap.tight);
            Insets::new(side, side, card.top + clear, card.margin + clear)
        });
        RegionStyle {
            metrics: Metrics::new().padding(padding.unwrap_or_default()),
            slide: cx.tokens.motion.slide as f32,
            chevron: cx.tokens.size.hit.target,
            body,
            title,
            // In a card the first group starts a control's padding in from the card's edge.
            start: if look.card { space.gap.inline } else { space.pad.regular },
            fill: (look.body && !look.card).then(|| cx.color(colors.surface.raised.with_alpha(BODY_LIFT))),
            card,
        }
    }

    fn sense(&self) -> Sense {
        if self.senses { Sense::SURFACE | Sense::CONTEXT_CLICK } else { Sense::empty() }
    }

    /// The outer region paints the body's card, or its fill and its top and bottom rules, where the look asks for them.
    fn paint(&mut self, ui: &mut craft_ui::contract::PaintUi<'_>, cx: &Cx<'_, Self>) {
        if let Some(card) = cx.style.card.as_ref().filter(|_| self.senses) {
            let rect = Rect::from_min_max(
                Pos2::new(cx.rect.left() + card.margin, cx.rect.top() + card.top),
                Pos2::new(cx.rect.right() - card.margin, cx.rect.bottom() - card.margin),
            );
            let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
            let style = craft_ui::style::SurfaceStyle {
                fill: card.fill.egui(),
                radius: egui::CornerRadius::same(byte(card.radius)),
                edge: craft_ui::style::SurfaceEdge::None,
                shadow: Some(egui::Shadow {
                    offset: [0, byte(card.drop).min(127) as i8],
                    blur: byte(card.drop * 3.0),
                    spread: 0,
                    color: card.shadow.egui(),
                }),
            };
            ui.draw().surface_styled(rect, &style);
            return;
        }
        let Some(fill) = cx.style.fill.filter(|_| self.senses) else { return };
        let draw = ui.draw();
        draw.fill(&craft_ui::primitives::PaintShape::Rect(cx.rect, egui::CornerRadius::ZERO), fill);
        for side in [craft_ui::primitives::RectSide::Top, craft_ui::primitives::RectSide::Bottom] {
            draw.edge_rule(craft_ui::style::RuleKind::Divider, cx.rect, side);
        }
    }

    /// The region only lays out the groups: it is no node of its own.
    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.role(Role::None);
    }

    fn finish(self, cx: Cx<'_, Self>) -> RegionOutput {
        let requests = if self.senses { cx.context_requests() } else { Vec::new() };
        let own = requests.iter().find(|(asked, _)| *asked == cx.id).map(|(_, rect)| *rect);
        RegionOutput { response: cx.response.clone(), own, requests }
    }
}

impl Container for Region {}
