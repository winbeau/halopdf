//! `DockGroup`: a group of panels as a container: a header of the panels' tab strip, the drag band and the panel menu
//! button, over the body of the active panel. The band and the button are the group's own parts.

use super::commands::DockCommands;
use super::drop::{self, DragUnit, start_group_drag};
use super::targets::{DockSizes, DockSpot, DockTargets, ZoneRule};
use super::words::DockWords;
use super::{PanelDrag, PanelKey, PanelTitle, Titles};
use crate::buttons::{ControlPlace, IconButton, RibbonLook};
use crate::contract::overlay::Anchor;
use crate::contract::{
    Access, Bind, BindMut, BodyCx, Common, Component, Container, ContainerProps, ContextMenuRequest, Cx, FooterRegion, Gap, HeaderEdge, HeaderParts,
    HeaderRegion, ListDrag, MeasureCx, MemoProps, MemoView, Name, Outbox, Outcome, OverlayUi, Overlays as _, PadEdges, PaintUi, PartsCx,
    Pointer as _, PopupKind, Props as _, Role, Show as _, ShowCollection as _, ShowContainer as _, Sizing, Styled as _, WordSetCx as _,
};
use crate::display::{Shade, Text};
use crate::menu::{GroupItem, Menu, PanelMenu, PanelRow};
use crate::primitives::{IconSpec, PaintShape, TextRun};
use crate::runtime::commands::{self, CommandRef, CommandSet as _, CommandState, Commands as _};
use crate::runtime::env::{Env, EnvValue, Label, Overrides, with_env};
use crate::runtime::focus::{self, FocusTarget};
use crate::runtime::memory::sub;
use crate::sections::FooterBar;
use crate::style::{ComponentStyle, Corners, FocusLook, RuleKind, RuleLook, RuleWidth, StyleColor, StyleCx, SurfaceKind, TypeRole};
use crate::tabs::{Tab, TabKind, TabStrip, TornOff};
use craft_behavior::{
    CursorIcon, CursorPriority, DockSide, Flow, HitLevel, HitPriority, IconId, Metrics, PartKey, PressPhase, Proposal, Sense, keyed,
};
use craft_theme::{ControlSize, GripMark, GripShape, Stateful, States, Tokens};
use egui::{CornerRadius, Id, Pos2, Rect, Response, Ui, Vec2};
use std::borrow::Cow;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::Arc;

/// The style of a group grip: its size comes from the tokens.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct GroupGripStyle {
    #[style(metrics)]
    metrics: Metrics,
    /// The marks a grip with [`ticks`](GroupGrip::ticks) shows.
    marks: GripMarks,
}

/// The row of marks a dock grip shows, centred on the grip, in the theme's `line.grip` (photocraft#16406: the
/// references' 0.83 of the panel was almost invisible on our darker panels). Its shape is the theme's `shape.grip`
/// (photocraft#16426): ticks or dots, how many, how large and how far apart; by default eleven upright ticks, a thin
/// stroke wide, five points tall and a thin stroke apart. The marks keep their ink under the pointer. A toolbar's grip
/// under its column bar and the grip above each icon group of a collapsed column paint the same marks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GripMarks {
    ink: StyleColor,
    shape: GripShape,
}

impl GripMarks {
    /// The marks in the tokens of `cx`.
    pub(super) fn style(cx: &StyleCx<'_>) -> Self {
        GripMarks { ink: cx.color(cx.tokens.color.line.grip), shape: cx.tokens.shape.grip }
    }

    /// How tall the row is, in points: a tick's length, or a dot's side.
    pub(super) fn height(&self) -> f32 {
        let GripShape { mark, length, width, .. } = self.shape;
        match mark {
            GripMark::Ticks => length,
            GripMark::Dots => width,
        }
    }

    /// Paints the row in the grip strip `strip`: centred across it, and [`GRIP_ABOVE`] below its middle, so the strip
    /// keeps that much more room above the marks than below them.
    pub(super) fn paint_in(&self, ui: &PaintUi<'_>, strip: Rect) {
        self.paint(ui, strip.center() + Vec2::new(0.0, GRIP_ABOVE / 2.0));
    }

    /// Paints the row centred on `centre`.
    fn paint(&self, ui: &PaintUi<'_>, centre: Pos2) {
        let GripShape { count, width, gap, .. } = self.shape;
        let look = RuleLook { color: self.ink.egui(), width: RuleWidth::Points(width) };
        ui.draw().grip_ticks(&look, centre, count.max(1), gap, self.height());
    }
}

/// The room a grip strip keeps above its marks beyond `space.gap.tight`, in points, in every theme: the marks stand a
/// little below the strip's middle, clear of the column bar or icon group above (photocraft#16426).
pub(super) const GRIP_ABOVE: f32 = 2.0;

/// The height of a grip strip (above an icon group, under a tool rail's column bar): at least the least hit size, and
/// tall enough that the theme's marks keep `space.gap.tight` below them and that plus [`GRIP_ABOVE`] above them, so
/// they never touch the strip's edge (photocraft#16426).
pub(crate) fn grip_strip(tokens: &Tokens) -> f32 {
    let GripShape { mark, length, width, .. } = tokens.shape.grip;
    let marks = if mark == GripMark::Ticks { length } else { width };
    tokens.size.hit.target.max(marks + 2.0 * tokens.space.gap.tight) + GRIP_ABOVE
}

/// What a group grip reports: its response, the second press of a double click and whether it started a group
/// drag this pass.
#[derive(Debug)]
#[non_exhaustive]
pub struct GroupGripOutput {
    /// The grip's response.
    pub(in crate) response: Response,
    /// The second press of a double click went down on the grip this pass.
    pub(in crate) double_pressed: bool,
    /// A drag of the whole group started on the grip this pass.
    pub(in crate) drag_started: bool,
    /// Where the press that started that drag went down, in the grip's layer space; `None` without a drag start.
    pub drag_origin: Option<Pos2>,
}

impl Outcome for GroupGripOutput {
    type Value = crate::contract::NoValue;

    fn response(&self) -> &Response {
        &self.response
    }
}

/// The handle a group is dragged by: an unmarked band over the empty room of the group's header. A drag starts through [`start_group_drag`] with the grip's unit; a double
/// click is reported for the group to minimize. The drag starts with no extent: a caller whose unit has one sets it on
/// the drag (`GroupDrag::source`, or `strip` for a collapsed column's icons) with `drag::amend` in the pass the grip
/// reports `drag_started`. A grip in a memoized view so holds no size in its props, which a measuring run sees as zero.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(probe(GroupGrip<usize>))]
pub struct GroupGrip<P: Clone + Send + Sync + 'static> {
    #[common]
    common: Common,
    unit: DragUnit<P>,
    active: PanelKey,
    /// The name the unit's drop region shows.
    #[prop]
    ghost: Option<Label>,
    /// A drag on the grip drags the unit.
    #[prop]
    movable: bool,
    /// The grip shows the dock's row of grip marks in its middle; else it is an unmarked band.
    #[prop]
    ticks: bool,
    double: bool,
    started: Option<Pos2>,
}

impl<P: Clone + Send + Sync + 'static> GroupGrip<P> {
    /// The grip of `unit`, whose shown panel is `active`.
    pub fn new(unit: DragUnit<P>, active: PanelKey) -> Self {
        GroupGrip { common: Common::new(), unit, active, ghost: None, movable: true, ticks: false, double: false, started: None }
    }
}

impl<P: Clone + Send + Sync + 'static> Component for GroupGrip<P> {
    const ROLE: Role = Role::BUTTON;
    const PARTS: bool = false;
    const SHOWS_LABEL: bool = false;
    const OVERLAYS: bool = false;
    type Style = GroupGripStyle;
    type Output = GroupGripOutput;

    fn style(cx: &StyleCx<'_>, _: GroupGripStyleKey<P>) -> GroupGripStyle {
        GroupGripStyle { metrics: Metrics::new(), marks: GripMarks::style(cx) }
    }

    fn measure(&mut self, cx: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::new(grip_width(cx.tokens), cx.tokens.size.panel_header)
    }

    fn sense(&self) -> Sense {
        if self.movable { Sense::CLICK | Sense::DRAG | Sense::FOCUS } else { Sense::CLICK | Sense::FOCUS }
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        self.double = cx.press().double_pressed();
        let phase = cx.press().phase;
        if self.movable
            && let PressPhase::DragStart { start, .. } = phase
        {
            start_group_drag(cx, self.unit.clone(), self.active, None, self.ghost.clone());
            self.started = Some(start.origin);
        }
        // A marked grip is a handle: the grab cursor over it and grabbing while it is held or dragged, as the grips of
        // a collapsed column declare (photocraft#16467). A drop target's cursor during the drag still wins.
        if self.ticks && self.movable {
            if phase.button_down() {
                cx.cursor(CursorIcon::Grabbing, CursorPriority::Part);
            } else if cx.hit() {
                cx.cursor(CursorIcon::Grab, CursorPriority::Part);
            }
        }
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        if self.ticks {
            cx.style.marks.paint_in(ui, cx.rect);
        }
    }

    fn finish(self, cx: Cx<'_, Self>) -> GroupGripOutput {
        GroupGripOutput {
            response: cx.response.clone(),
            double_pressed: self.double,
            drag_started: self.started.is_some(),
            drag_origin: self.started,
        }
    }
}

/// The band at the header's end the group is dragged by.
const GRIP: PartKey = PartKey::new("grip");

/// The width of the band a group is dragged by: an icon's room with the panel padding on each side. The strip keeps it
/// free at its end, so long tab names shrink before the band narrows, as in the old dock headers.
fn grip_width(tokens: &Tokens) -> f32 {
    tokens.size.icon.lg + 2.0 * tokens.space.pad.regular
}
/// The panel menu button at the header's end edge.
pub(super) const MENU: PartKey = PartKey::new("panel_menu");
/// The button before a titled group's title ([`HeaderLead`]).
const LEAD: PartKey = PartKey::new("lead");
/// The close button at the end of a titled group's title row.
const CLOSE: PartKey = PartKey::new("close");
/// Where the group menu hangs while a context request on a tab holds it open: the request's point.
const MENU_AT: &str = "menu_at";
/// The point of a context request on a tab in the last pass, which opens the group menu.
const MENU_ASKED: &str = "menu_asked";

#[derive(Clone, Copy, Default)]
struct MenuAt(Option<Pos2>);

/// A context request of the last pass: at a tab's point, or on a title row, whose menu opens at the pointer.
#[derive(Clone, Copy, Default)]
enum MenuAsked {
    #[default]
    No,
    At(Pos2),
    AtPointer,
}

type HeaderHookFn<'a> = Box<dyn FnMut(&mut Ui, &mut BodyCx<'_>) + 'a>;
type MenuRowsFn<'a> = Box<dyn FnMut() -> Vec<PanelRow> + 'a>;

/// The rows of a group's menu, built while the menu is open: the panel menu button and a context request on a tab open
/// it.
pub struct MenuRows<'a>(MenuRowsFn<'a>);

impl<'a> MenuRows<'a> {
    /// Rows that `rows` builds each pass the menu shows.
    pub(in crate) fn new(rows: impl FnMut() -> Vec<PanelRow> + 'a) -> Self {
        MenuRows(Box::new(rows))
    }

    fn rows(&mut self) -> Vec<PanelRow> {
        (self.0)()
    }
}

/// The host's own items at the top of a group's menu, drawn while the menu is open: the ones no [`PanelRow`] can say,
/// such as a sort order with its mark.
pub(in crate) struct MenuItems<'a>(Box<dyn FnMut(&mut Ui) + 'a>);

impl<'a> MenuItems<'a> {
    /// Items that `add` draws in the menu's body each pass the menu shows.
    pub(in crate) fn new(add: impl FnMut(&mut Ui) + 'a) -> Self {
        MenuItems(Box::new(add))
    }

    fn show(&mut self, ui: &mut Ui) {
        (self.0)(ui);
    }
}

/// The button before the title of a titled group: the arrow back to where its panel was opened from. It runs its
/// command, and its name is its tooltip.
#[derive(Clone, Debug)]
pub struct HeaderLead {
    icon: IconSpec<'static>,
    command: CommandRef,
    label: Label,
}

impl HeaderLead {
    /// A button named `label` showing `icon` that runs `command`.
    pub(in crate) fn new(icon: impl Into<IconSpec<'static>>, command: impl Into<CommandRef>, label: impl Into<Label>) -> Self {
        HeaderLead { icon: icon.into(), command: command.into(), label: label.into() }
    }
}

/// How a dock draws the title rows of its titled groups ([`DockGroup::titled`]), in points; 0 keeps the framework's
/// size. An app whose panes have a taller title row with larger buttons sets it once at its root (`RootEnv::values`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, EnvValue, crate::contract::MemoProps)]
#[env(style)]
#[non_exhaustive]
pub(in crate) struct DockHeaderLook {
    /// The height of every group's header, a title row or a tab strip; 0 for the panel header's.
    pub(in crate) height: u8,
    /// The side of a title row's square buttons; 0 for a small control's height.
    pub(in crate) button: u8,
    /// The side of their icons; 0 for a small icon-only button's glyph.
    pub(in crate) glyph: u8,
}

impl DockHeaderLook {
    /// Headers `height` high whose title rows have buttons `button` square with icons of `glyph`.
    pub(in crate) const fn new(height: u8, button: u8, glyph: u8) -> Self {
        DockHeaderLook { height, button, glyph }
    }

    /// The header's height with `tokens`.
    pub(super) fn height(self, tokens: &Tokens) -> f32 {
        if self.height > 0 { f32::from(self.height) } else { tokens.size.panel_header }
    }

    /// The sides of a title row's buttons and of their icons.
    fn sides(self, tokens: &Tokens) -> (f32, f32) {
        let side = |set: u8, own: f32| if set > 0 { f32::from(set) } else { own };
        (side(self.button, tokens.size.control.sm), side(self.glyph, tokens.size.icon.glyph_sm))
    }

    /// The room a title row keeps at each end before its first and after its last button: the body's padding less what
    /// a button reaches past its icon, so that the icon, not the button's unseen edge, stands in line with the body.
    fn margin(self, tokens: &Tokens) -> f32 {
        let (button, glyph) = self.sides(tokens);
        (tokens.space.pad.regular - (button - glyph).max(0.0) / 2.0).max(0.0)
    }

    /// Runs `add` where the icon buttons it shows are a title row's: flat, square and a tight gap apart.
    fn buttons<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let set = |env: &mut Overrides| {
            env.size = Some(ControlSize::Sm);
            if self.button > 0 || self.glyph > 0 {
                env.values.set(ControlPlace::Ribbon);
                env.values.set(RibbonLook::new(0, self.glyph).row(self.button));
            }
        };
        with_env(ui, set, |ui| {
            ui.spacing_mut().item_spacing.x = Env::of(ui).tokens.space.gap.tight; // design: allow[style-mutation](a title row's buttons stand a tight gap apart, closer than the items of other headers)
            add(ui)
        })
    }
}

/// The style of a title row's button.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
struct TitleButtonStyle {
    #[style(metrics)]
    metrics: Metrics,
    #[style(focus)]
    focus: FocusLook,
    /// The side of its icon.
    glyph: f32,
    /// Its icon's ink, quieter at rest than under the pointer.
    ink: Stateful<StyleColor>,
    /// Its fill while the pointer is over it or presses it; clear at rest.
    fill: Stateful<StyleColor>,
    radius: CornerRadius,
}

/// The face of a button in a title row: an icon, on a fill only under the pointer.
#[derive(crate::contract::Component)]
#[component(unregistered)]
struct TitleButton<'a> {
    #[common]
    common: Common,
    icon: IconSpec<'a>,
    popup: Option<PopupKind>,
}

impl<'a> TitleButton<'a> {
    fn new(icon: IconSpec<'a>, name: Label) -> Self {
        TitleButton { common: Common::new(), icon, popup: None }.label(name)
    }
}

impl Component for TitleButton<'_> {
    const ROLE: Role = Role::BUTTON;
    const PARTS: bool = false;
    const SHOWS_LABEL: bool = false;
    const OVERLAYS: bool = false;
    type Style = TitleButtonStyle;
    type Output = Response;

    fn style(cx: &StyleCx<'_>, _: TitleButtonStyleKey) -> TitleButtonStyle {
        let (side, glyph) = cx.env::<DockHeaderLook>().sides(cx.tokens);
        let text = &cx.tokens.color.text;
        let (muted, normal) = (cx.color(text.muted), cx.color(text.normal));
        TitleButtonStyle {
            metrics: Metrics::new().min_size(Vec2::splat(side)),
            focus: cx.focus_look(),
            glyph,
            ink: Stateful::new(muted).off(States::new(muted, normal, normal, cx.color(text.disabled))),
            fill: cx.state_layer(),
            radius: crate::style::UiTokens::corner(cx.tokens.shape.radius.control),
        }
    }

    fn measure(&mut self, cx: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::splat(cx.style.glyph)
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let draw = ui.draw();
        draw.fill(&PaintShape::Rect(cx.rect, cx.style.radius), cx.resolve(&cx.style.fill));
        let icon = self.icon.clone();
        let icon = if icon.color.is_some() { icon } else { icon.color(cx.resolve(&cx.style.ink)) };
        draw.icon(Rect::from_center_size(cx.rect.center(), Vec2::splat(cx.style.glyph)), &icon);
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        if let Some(kind) = self.popup {
            access.has_popup(kind);
        }
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

/// The style of a text of a title row.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
struct TitleTextStyle {
    #[style(metrics)]
    metrics: Metrics,
    ink: StyleColor,
    faint: StyleColor,
}

/// A text of a title row, cut with an ellipsis where it does not fit: the panel's title, or a fainter note after it. Its
/// letters stand on the middle of its rect, level with the icons of the row's buttons.
#[derive(crate::contract::Component)]
#[component(unregistered)]
struct TitleText {
    #[common]
    common: Common,
    note: bool,
    /// The text is cut, so that it shows whole in its tooltip.
    cut: bool,
}

impl TitleText {
    fn new(text: Label, note: bool) -> Self {
        TitleText { common: Common::new(), note, cut: false }.label(text)
    }

    fn cut(mut self, text: Label) -> Self {
        self.cut = true;
        self.tooltip(text)
    }

    fn run<'t>(&self, text: &'t str) -> TextRun<'t> {
        TextRun::new(text).role(if self.note { TypeRole::Caption } else { TypeRole::BodyStrong }).elide()
    }
}

impl Component for TitleText {
    const ROLE: Role = Role::LABEL;
    const PARTS: bool = false;
    const OVERLAYS: bool = false;
    type Style = TitleTextStyle;
    type Output = Response;

    fn style(cx: &StyleCx<'_>, _: TitleTextStyleKey) -> TitleTextStyle {
        let text = &cx.tokens.color.text;
        TitleTextStyle { metrics: Metrics::new(), ink: cx.color(text.normal), faint: cx.color(text.faint) }
    }

    fn measure(&mut self, cx: &MeasureCx<'_, Self>) -> Vec2 {
        cx.layout(&self.run(cx.resolved.label)).size()
    }

    fn sense(&self) -> Sense {
        if self.cut { Sense::HOVER } else { Sense::empty() }
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let ink = if self.note { cx.style.faint } else { cx.style.ink };
        ui.draw().text_on_centre_line(cx.rect, &self.run(cx.resolved.label).color(ink));
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

/// The body of a group's menu: the host's own items over the rows. Returns the dock row that ran.
fn menu_body(ui: &mut Ui, items: Option<&mut MenuItems<'_>>, rows: &[PanelRow]) -> Option<GroupItem> {
    if let Some(items) = items {
        items.show(ui);
    }
    PanelMenu::new(Vec::new(), rows.to_vec()).show(ui).picked
}

/// A closure that adds the host's items to a group's header, before the tab strip.
pub(in crate) struct HeaderHook<'a>(HeaderHookFn<'a>);

impl<'a> HeaderHook<'a> {
    /// A hook that runs `add` in the header's row, with the group's `BodyCx`.
    pub(in crate) fn new(add: impl FnMut(&mut Ui, &mut BodyCx<'_>) + 'a) -> Self {
        HeaderHook(Box::new(add))
    }

    fn run(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        (self.0)(ui, cx);
    }
}

/// What a dock group reports.
#[derive(Debug)]
#[non_exhaustive]
pub struct DockGroupOutput {
    /// The group's response.
    pub response: Response,
    /// The panel whose tab was picked this pass (a click, or the overflow menu); the app makes it the group's active
    /// panel.
    pub picked: Option<PanelKey>,
    /// The panels whose close button or middle click closed their tab this pass.
    pub closed: Vec<PanelKey>,
    /// A context request on a tab (right click, the Menu key, Shift+F10): the group menu opened at the pointer.
    pub(in crate) menu: Option<ContextMenuRequest<PanelKey>>,
    /// The dock row of the group menu that ran this pass: a Move Panel To target. The menu's command rows fire their
    /// commands, which come back in `commands`.
    pub item: Option<GroupItem>,
    /// The panel commands that reached the group's scope this pass, from a menu row, a key or the palette.
    pub commands: Vec<DockCommands>,
    /// The collapse arrow, or a double click on the band or the strip's empty room, asked to minimize or expand the
    /// group.
    pub toggle_minimized: bool,
    /// A tab was dragged out of the dock's windows.
    pub torn_off: Option<TornOff<PanelKey>>,
    /// A drag started on the group this pass: of the whole group on its band or its strip's empty room, or of a tab.
    /// The host may add the size
    /// the dragged unit floats at with `drag::amend` in this pass.
    pub drag_started: bool,
}

impl Outcome for DockGroupOutput {
    type Value = crate::contract::NoValue;

    fn response(&self) -> &Response {
        &self.response
    }
}

/// The style of a dock group: the header height and the sizes of the spots it registers.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct DockGroupStyle {
    #[style(metrics)]
    metrics: Metrics,
    header: f32,
    sizes: DockSizes,
    /// The side of a title row's buttons.
    button: f32,
}

#[derive(Default)]
struct Reported {
    picked: Option<PanelKey>,
    closed: Vec<PanelKey>,
    menu: Option<ContextMenuRequest<PanelKey>>,
    item: Option<GroupItem>,
    commands: Vec<DockCommands>,
    toggle_minimized: bool,
    torn_off: Option<TornOff<PanelKey>>,
    drag_started: bool,
    /// A drag started on the strip's empty room, which `finish` starts as a drag of the group.
    empty_drag: bool,
}

/// A group of panels: a header of tab strip and panel menu button, dragged by its empty part, over the active panel's
/// body. Show it with `show_at(group_rect)` in the body of a `SplitArea`, with an `IdSource::Id` made from the
/// group's anchor so its state survives a re-dock. Under a `dock` id it registers the spots a drop lands on: the
/// strip, and (while expanded) the sides and the middle of the body; in a floating window
/// ([`in_window`](DockGroup::in_window)) the top, the bottom and the middle only. The group is an instance of the
/// `dockGroup` command scope: it publishes the panel command states it is given and reports the commands that reach it.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(container, overlay, probe(DockGroup<'static, usize>))]
pub struct DockGroup<'a, P: Clone + Hash + Send + Sync + 'static> {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    anchor: P,
    panels: Titles,
    active: PanelKey,
    /// Only the header shows; the body and its drop spots are left out.
    #[prop(flag)]
    minimized: bool,
    /// The open state the body step reads: closed while minimized, so no body runs.
    open: Bind<'a, bool>,
    /// The grip drags the group.
    #[prop]
    movable: bool,
    /// What a drag of the header moves: the group unless set, such as the column the group makes up alone.
    #[prop]
    unit: Option<DragUnit<P>>,
    /// Tabs of panels that are closable show a close button and close on a middle click.
    #[prop(flag)]
    closable: bool,
    /// The wheel over the tabs shows the next or previous panel, one per wheel notch.
    #[prop(flag)]
    wheel_selects_tabs: bool,
    /// The header shows the shown panel's title (with its count) and a close button in place of the tab strip, as a
    /// single titled panel does: the panels are shown from a rail, not by tabs.
    titled: bool,
    /// The button before a titled group's title.
    #[prop]
    lead: Option<HeaderLead>,
    /// The dock whose drop registry the group's spots go to.
    #[prop]
    dock: Option<Id>,
    /// How the body's side zones are sized.
    #[prop]
    zones: ZoneRule,
    /// The group is in a floating window, which is one column with nothing beside it: the body's start and end
    /// sides take no drop, and its top, bottom and middle zones reach across them.
    #[prop(flag)]
    in_window: bool,
    /// The rows of the group menu, read while it is open: the panel menu button and a context request on a tab open
    /// it.
    #[prop(func = "FnMut() -> Vec<PanelRow>")]
    menu: Option<MenuRows<'a>>,
    /// Whether the panel menu button shows beside the tabs; a context request on a tab opens the menu either way.
    #[prop]
    panel_menu_shown: bool,
    /// The state of each panel command for the shown panel, published in the group's scope every pass.
    #[prop]
    command_states: Vec<(DockCommands, CommandState)>,
    /// The host's items at the top of the group menu.
    #[prop(func = "FnMut(&mut egui::Ui)")]
    menu_items: Option<MenuItems<'a>>,
    /// The host's items before the tab strip; in a titled group its buttons, before the panel menu button.
    #[prop(func = "FnMut(&mut egui::Ui, &mut BodyCx<'_>)")]
    extra: Option<HeaderHook<'a>>,
    /// The shown panel's footer, pinned under the body: [`footer`](DockGroup::footer).
    footer: Option<HeaderHookFn<'a>>,
    /// The size of the group this pass, where its drag starts.
    size: Vec2,
    reported: Reported,
}

impl<'a, P: Clone + Hash + Send + Sync + PartialEq + Debug + 'static> DockGroup<'a, P> {
    /// The group named by `anchor` (one of its panels) with its `panels`, `active` showing. The group is named by the
    /// active panel's title.
    pub fn new(anchor: P, panels: Titles, active: PanelKey) -> Self {
        let props =
            ContainerProps::new().sizing(Sizing::Fill).header(HeaderRegion::new().fill(SurfaceKind::Background)).command_scope(DockCommands::SCOPE);
        let title = panels.as_slice().iter().find(|panel| panel.key == active).map(|panel| panel.title.clone()).unwrap_or_default();
        DockGroup {
            common: Common::new(),
            props,
            anchor,
            panels,
            active,
            minimized: false,
            open: Bind::given(true),
            movable: true,
            unit: None,
            closable: false,
            wheel_selects_tabs: false,
            titled: false,
            lead: None,
            dock: None,
            zones: ZoneRule::Fraction,
            in_window: false,
            menu: None,
            panel_menu_shown: true,
            command_states: Vec::new(),
            menu_items: None,
            extra: None,
            footer: None,
            size: Vec2::ZERO,
            reported: Reported::default(),
        }
        .label(title)
    }

    /// A pane's title row in place of the tab strip, on the body's own surface with a rule under it: the shown panel's
    /// title in line with the body's start edge, and the buttons (the host's, the panel menu's, the close button) in line
    /// with its end edge. The row's free room drags the group, and a context request on it opens the group menu.
    /// [`DockHeaderLook`] sizes it.
    #[must_use]
    pub fn titled(mut self) -> Self {
        self.titled = true;
        // The body starts a little under the row's rule and runs down to the pane's end, as its lists scroll.
        self.props.header = Some(HeaderRegion::new().fill(SurfaceKind::Panel).trailing(true).gap(Gap::Item));
        self.props.pad_edges = PadEdges::Inline;
        self
    }

    /// The shown panel's footer: the closure fills a footer bar pinned under the body, across the group, that stays in
    /// view while the body scrolls. A minimized group shows none.
    #[must_use]
    pub fn footer(mut self, content: impl FnMut(&mut Ui, &mut BodyCx<'_>) + 'a) -> Self {
        self.props = self.props.footer(FooterRegion::new());
        self.footer = Some(Box::new(content));
        self
    }

    /// Whether the panel menu button shows: it is asked for and the group has a menu.
    fn shows_menu_button(&self) -> bool {
        self.panel_menu_shown && self.menu.is_some()
    }

    /// The panel menu button's face.
    fn menu_face(name: Label) -> IconButton<'static> {
        IconButton::new(IconId::new("more")).size(ControlSize::Sm).popup(PopupKind::Menu).label(name)
    }

    /// The shown panel, when a titled group shows a button that closes it.
    fn closes(&self) -> Option<&PanelTitle> {
        self.shown().filter(|panel| self.titled && self.closable && panel.closable)
    }

    fn shown(&self) -> Option<&PanelTitle> {
        self.panels.as_slice().iter().find(|panel| panel.key == self.active)
    }

    /// Starts a drag of the whole group: its drop region shows the group's name.
    fn start_drag(&mut self, cx: &mut Cx<'_, Self>) {
        let unit = self.unit.clone().unwrap_or_else(|| DragUnit::Group(self.anchor.clone()));
        start_group_drag(cx, unit, self.active, Some(self.size), Some(cx.label()));
        self.reported.drag_started = true;
    }

    /// The parts of a title row: the row itself, which drags the group and lies under its title and its buttons, then
    /// the button before the title, the panel menu button and the close button at the row's end.
    fn title_parts(&self, rect: Rect, cx: &mut PartsCx<'_, Self>) {
        let words = cx.words::<DockWords>();
        let row = Rect::from_min_size(rect.min, Vec2::new(rect.width(), cx.style.header.min(rect.height())));
        let sense = if self.movable { Sense::CLICK | Sense::DRAG } else { Sense::CLICK };
        let _ = cx.part(GRIP, row).sense(sense).pointer_only("the panel menu moves the panel to the other side, floats it and docks it");
        let look = cx.env.get::<DockHeaderLook>();
        let (margin, gap) = (look.margin(cx.tokens), cx.tokens.space.gap.tight);
        let side = cx.style.button;
        // A part takes the row's middle, `side` square.
        let square = |across: Rect| Rect::from_center_size(Pos2::new(across.center().x, row.center().y), Vec2::splat(side));
        let above = HitPriority::new(HitLevel::Handle, 0);
        let mut flow = Flow::new(row, cx.flow.is_rtl());
        if let Some(lead) = &self.lead {
            let (_, rest) = flow.take_start(margin);
            let (at, _) = rest.take_start(side);
            let part = cx.header_part(HeaderEdge::Start, LEAD, square(at)).priority(above);
            let _ = part.sense(Sense::CLICK | Sense::FOCUS).focusable().tooltip(lead.label.clone());
        }
        flow = flow.take_end(margin).1;
        let close = self.closes().map(|panel| {
            let (at, rest) = flow.take_end(side);
            flow = rest.take_end(gap).1;
            (square(at), Label::from(words.close_panel.fill(&[("name", panel.title.as_str())])))
        });
        // Declared in reading order, which is their Tab order.
        if self.shows_menu_button() {
            let part = cx.header_part(HeaderEdge::End, MENU, square(flow.take_end(side).0)).priority(above);
            let part = part.sense(Sense::CLICK | Sense::FOCUS).focusable();
            let _ = part.toggles("panel_menu").tooltip(words.panel_menu.clone());
        }
        if let Some((at, name)) = close {
            let part = cx.header_part(HeaderEdge::End, CLOSE, at).priority(above);
            let _ = part.sense(Sense::CLICK | Sense::FOCUS).focusable().tooltip(name);
        }
    }

    /// The shown panel's title, which a narrow row cuts with an ellipsis, then its count and its caption.
    fn title_row(&mut self, ui: &mut Ui) {
        let env = Env::of(ui);
        ui.set_min_height(DockHeaderLook::height(env.get::<DockHeaderLook>(), &env.tokens));
        let Some(panel) = self.shown() else { return };
        let count = panel.count.map(|count| Label::from(env.format().integer(u64::try_from(count).unwrap_or(u64::MAX))));
        let gap = env.tokens.space.gap.inline;
        if !ui.max_rect().is_finite() {
            return;
        }
        // Each text stands on the row's middle at its own size; the title gives way to the count, and the caption to both.
        let mut flow = Flow::new(ui.max_rect(), env.direction.is_rtl());
        let after = count.as_ref().map_or(0.0, |count| gap + TitleText::new(count.clone(), true).measure_in(ui, Proposal::Ideal).x.ceil());
        let mut place = |ui: &mut Ui, text: Label, note: bool, keep: f32| {
            let mut shown = TitleText::new(text.clone(), note);
            let size = shown.measure_in(ui, Proposal::Ideal);
            let (whole, room) = (size.x.ceil(), (flow.rect().width() - keep).max(0.0));
            let width = whole.min(room);
            let (across, rest) = flow.take_start(width);
            if width > 0.0 {
                let shown = if room < whole { shown.cut(text) } else { shown };
                shown.show_at(ui, Rect::from_center_size(across.center(), Vec2::new(width, size.y)));
            }
            flow = rest.take_start(gap).1;
        };
        place(ui, panel.title.clone(), false, after);
        for text in count.into_iter().chain(panel.caption.clone()) {
            place(ui, text, true, 0.0);
        }
    }
}

impl<P: Clone + PartialEq + Debug + Hash + Send + Sync + 'static> Component for DockGroup<'_, P> {
    const ROLE: Role = Role::TAB_PANEL;
    type Style = DockGroupStyle;
    type Output = DockGroupOutput;

    fn style(cx: &StyleCx<'_>, _: DockGroupStyleKey<P>) -> DockGroupStyle {
        let sizes = DockSizes::style(cx);
        DockGroupStyle { metrics: Metrics::new(), header: sizes.strip, sizes, button: cx.env::<DockHeaderLook>().sides(cx.tokens).0 }
    }

    fn sense(&self) -> Sense {
        Sense::SURFACE
    }

    /// The band the group is dragged by and the panel menu button, at the end of the header: the band first. The
    /// button sits at the strip's top, level with the tab labels' caps, as the "…" of the old tab strips did. A titled
    /// group has the parts of its title row instead ([`title_parts`](Self::title_parts)).
    fn parts(&mut self, rect: Rect, cx: &mut PartsCx<'_, Self>) {
        if self.titled {
            self.title_parts(rect, cx);
            return;
        }
        let Some(slot) = cx.header_slot(HeaderEdge::End) else { return };
        let words = cx.words::<DockWords>();
        let flow = Flow::new(slot, cx.flow.is_rtl());
        let (band, rest) = flow.take_start(grip_width(cx.tokens));
        let sense = if self.movable { Sense::CLICK | Sense::DRAG | Sense::FOCUS } else { Sense::CLICK | Sense::FOCUS };
        let _ = cx.header_part(HeaderEdge::End, GRIP, band).sense(sense).focusable();
        if self.shows_menu_button() {
            // An icon button is square: its side is the slot's room past the band and the gap.
            let side = (slot.width() - grip_width(cx.tokens) - cx.tokens.space.gap.item).max(0.0);
            let end = rest.take_end(side).0;
            let button = Rect::from_min_size(egui::Pos2::new(end.left(), slot.top()), Vec2::new(end.width(), side.min(slot.height())));
            let _ = cx
                .header_part(HeaderEdge::End, MENU, button)
                .sense(Sense::CLICK | Sense::FOCUS)
                .focusable()
                .toggles("panel_menu")
                .tooltip(words.panel_menu.clone());
        }
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        // Painted here, not as the container's surface, which lies over what `paint` draws. The header's band paints
        // the strip over it.
        ui.draw().surface(cx.rect, SurfaceKind::Panel, Corners::All);
    }

    fn access(&self, access: &mut Access, cx: &Cx<'_, Self>) {
        let words = cx.words::<DockWords>();
        // A title row is no button: its moves are the panel menu's.
        if !self.titled && cx.part_if_declared(GRIP).is_some() {
            access.node(GRIP, Role::BUTTON).name = Name::Text(words.move_group.fill(&[]));
        }
        if let Some(lead) = self.lead.as_ref().filter(|_| cx.part_if_declared(LEAD).is_some()) {
            access.node(LEAD, Role::BUTTON).name = Name::Text(lead.label.as_str().to_owned());
        }
        if let Some(panel) = self.closes() {
            access.node(CLOSE, Role::BUTTON).name = Name::Text(words.close_panel.fill(&[("name", panel.title.as_str())]));
        }
        if cx.part_if_declared(MENU).is_some() {
            access.node(MENU, Role::BUTTON).name = Name::Text(words.panel_menu.as_str().to_owned());
        }
    }

    /// The group menu, opened by the panel menu button, under it, or by a context request on a tab, at the request's
    /// point. Its rows are built only while it is open.
    fn overlay(&mut self, ui: &mut OverlayUi<'_>, cx: &mut Cx<'_, Self>) {
        let Some(menu) = self.menu.as_mut() else { return };
        let popup = cx.popup("panel_menu");
        let at_id = sub(cx.core.id, MENU_AT);
        if !popup.is_open(cx) {
            cx.core.memory.shown::<MenuAt>(at_id).0 = None;
            return;
        }
        let at = cx.core.memory.shown::<MenuAt>(at_id).0;
        let anchor = match at {
            Some(at) => Anchor::Point(at),
            None if cx.part_if_declared(MENU).is_some() => ui.anchor_part(MENU),
            None => Anchor::Pointer,
        };
        let name = cx.words::<DockWords>().panel_menu.clone();
        let rows = menu.rows();
        let items = &mut self.menu_items;
        let layer = crate::menu::layer(false).anchor(anchor);
        if let Some(item) =
            ui.show(popup, layer, |ui, _| Menu::inline(name.clone()).show(ui, |ui, _| menu_body(ui, items.as_mut(), &rows)).inner.flatten())
        {
            self.reported.item = item.or(self.reported.item);
        }
    }

    /// The panel menu button, over the header's band, and the group's frame, over the tabs and the body so the strip's
    /// tabs meet it. A titled group shows its row's icons, and a rule under the row from side to side.
    fn paint_over(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        if self.titled {
            let words = cx.words::<DockWords>();
            if let Some(lead) = self.lead.as_ref().filter(|_| cx.part_if_declared(LEAD).is_some()) {
                ui.face(LEAD, TitleButton::new(lead.icon.clone(), lead.label.clone()));
            }
            if cx.part_if_declared(MENU).is_some() {
                let mut face = TitleButton::new(IconSpec::svg(IconId::new("more")), words.panel_menu.clone());
                face.popup = Some(PopupKind::Menu);
                ui.face(MENU, face);
            }
            if let Some(panel) = self.closes() {
                let name = Label::from(words.close_panel.fill(&[("name", panel.title.as_str())]));
                ui.face(CLOSE, TitleButton::new(IconSpec::svg(IconId::new("close")), name));
            }
            // No frame: the pane's own surface parts it from what is beside it.
            let draw = ui.draw();
            let y = cx.rect.top() + cx.style.header - draw.rule_width(RuleKind::Divider) / 2.0;
            draw.rule(RuleKind::Divider, Pos2::new(cx.rect.left(), y), Pos2::new(cx.rect.right(), y));
            return;
        }
        if cx.part_if_declared(MENU).is_some() {
            ui.face(MENU, Self::menu_face(cx.words::<DockWords>().panel_menu.clone()));
        }
        ui.draw().surface(cx.rect, SurfaceKind::Frame, Corners::None);
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        self.size = cx.rect.size();
        // A context request of the last pass opens the group menu: at a tab's point, or for a title row at the pointer.
        let asked = std::mem::take(cx.core.memory.shown::<MenuAsked>(sub(cx.core.id, MENU_ASKED)));
        if self.menu.is_some() {
            let popup = cx.popup("panel_menu");
            let at = match asked {
                MenuAsked::At(at) => Some(at),
                MenuAsked::AtPointer => cx.core.ctx.pointer_latest_pos(),
                MenuAsked::No => None,
            };
            if at.is_some() {
                cx.core.memory.shown::<MenuAt>(sub(cx.core.id, MENU_AT)).0 = at;
                popup.open(cx);
            }
        }
        if let Some((lead, source)) = self.lead.as_ref().zip(cx.part_activated(LEAD)) {
            cx.fire(lead.command.clone(), source);
        }
        if cx.part_activated(CLOSE).is_some() {
            let shown = self.closes().map(|panel| panel.key);
            self.reported.closed.extend(shown);
        }
        if let Some(grip) = cx.part_if_declared(GRIP).map(|grip| grip.press) {
            self.reported.toggle_minimized |= grip.double_pressed();
            if self.movable && matches!(grip.phase, PressPhase::DragStart { .. }) {
                self.start_drag(cx);
            }
        }
        let Some(dock) = self.dock else { return };
        let (rect, rtl, header) = (cx.rect, cx.flow.is_rtl(), cx.style.header);
        let strip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header));
        DockTargets::<P>::register(&cx.core.ctx, dock, DockSpot::tab(self.anchor.clone(), self.panels.as_slice().len()), strip);
        if self.minimized {
            return;
        }
        let body = Rect::from_min_max(Pos2::new(rect.left(), strip.bottom()), rect.max);
        for (side, zone) in self.zones.zones(body, &cx.style.sizes, rtl) {
            let zone = match side {
                DockSide::Start | DockSide::End if self.in_window => continue,
                _ if self.in_window => Rect::from_x_y_ranges(body.x_range(), zone.y_range()),
                _ => zone,
            };
            DockTargets::<P>::register_in(&cx.core.ctx, dock, DockSpot::group(self.anchor.clone(), side), zone, rect);
        }
    }

    /// A drag that started on the strip's empty room in the header starts here, and a context request on a tab is kept
    /// for the next pass's `update` to open the group menu: the header runs after `update`.
    fn finish(mut self, mut cx: Cx<'_, Self>) -> DockGroupOutput {
        if self.reported.empty_drag && self.movable {
            self.start_drag(&mut cx);
        }
        let asked = match &self.reported.menu {
            Some(request) => MenuAsked::At(request.at),
            None if self.titled && cx.context_part().is_some_and(|part| part.key == GRIP) => MenuAsked::AtPointer,
            None => MenuAsked::No,
        };
        if !matches!(asked, MenuAsked::No) {
            *cx.core.memory.shown::<MenuAsked>(sub(cx.core.id, MENU_ASKED)) = asked;
        }
        let Reported { picked, closed, menu, item, commands, toggle_minimized, torn_off, drag_started, .. } = self.reported;
        DockGroupOutput { response: cx.response.clone(), picked, closed, menu, item, commands, toggle_minimized, torn_off, drag_started }
    }
}

impl<P: Clone + Hash + Send + Sync + PartialEq + Debug + 'static> Container for DockGroup<'_, P> {
    /// Closed while minimized: the body step runs the header alone, and the body leaves no node, shape or stop.
    fn open(&mut self) -> Option<BindMut<'_, bool>> {
        self.open = Bind::given(!self.minimized);
        Some(self.open.reborrow())
    }

    /// The drag band, then the panel menu button when it shows, at the header's end edge. A title row keeps its margins
    /// and its buttons' room here: the container adds a tight gap between them and the header's children.
    fn header_parts(&self, cx: &MeasureCx<'_, Self>) -> HeaderParts {
        if self.titled {
            let (margin, gap) = (cx.env.get::<DockHeaderLook>().margin(cx.tokens), cx.tokens.space.gap.tight);
            let buttons = [self.shows_menu_button(), self.closes().is_some()].into_iter().filter(|shown| *shown).count() as f32;
            let start = if self.lead.is_some() { margin + cx.style.button } else { cx.tokens.space.pad.regular - gap };
            return HeaderParts::NONE.start(start).end(margin + buttons * cx.style.button + (buttons - 1.0).max(0.0) * gap);
        }
        let band = grip_width(cx.tokens);
        let button = if self.shows_menu_button() {
            cx.tokens.space.gap.item + cx.face(Self::menu_face(cx.words::<DockWords>().panel_menu.clone())).x
        } else {
            0.0
        };
        HeaderParts::NONE.end(band + button)
    }

    fn footer(&mut self, ui: &mut Ui, _: &mut BodyCx<'_>) {
        if let Some(content) = self.footer.as_mut() {
            FooterBar::body().show(ui, |ui, bar| content(ui, bar));
        }
    }

    /// The host's buttons at the end of a title row, before the row's own.
    fn controls(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        if let Some(extra) = self.extra.as_mut().filter(|_| self.titled) {
            Env::of(ui).get::<DockHeaderLook>().buttons(ui, |ui| extra.run(ui, cx));
        }
    }

    /// The host's items, then the tab row, on one line; then the shown panel's caption. The tab row is a memoized view
    /// (`tab_row`): it runs when its tabs, its room or the input on it change, else it replays, and what the user did
    /// on it comes out of its outbox. A titled group shows its title row instead ([`title_row`](DockGroup::title_row)).
    fn header(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        for (command, state) in self.command_states.drain(..) {
            cx.publish(command, state);
        }
        while let Some((command, _)) = cx.take_command::<DockCommands>() {
            self.reported.commands.push(command);
        }
        if self.titled {
            self.title_row(ui);
            return;
        }
        let started = drop::started(&cx.env);
        let mut extra = self.extra.take();
        let env = crate::runtime::env::Env::of(ui);
        let rtl = env.direction.is_rtl();
        let (line, gap) = (env.get::<DockHeaderLook>().height(&env.tokens), env.tokens.space.gap.item);
        ui.set_min_height(line);
        let surface_pressed = cx.surface_pressed();
        // A raw egui layout: the host's items and the tab row sit side by side, and the header column's flow facts are
        // not theirs. The tab row takes the rest of the line, so the strip's empty room is its own, and nothing but the
        // memoized tab row runs in it, so a settled header replays.
        let layout = if rtl { egui::Layout::right_to_left(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Min) };
        let mut sent = Vec::new();
        let strip = ui
            .with_layout(layout, |ui| {
                ui.spacing_mut().item_spacing.x = gap; // design: allow[style-mutation](the header lays its title cells with an egui layout and sets that layout's gap)
                if let Some(hook) = extra.as_mut() {
                    hook.run(ui, cx);
                }
                // The panels' toggle commands resolve here, outside the memoized row, so the marks are part of its key
                // and a mark that comes or goes repaints the row.
                let marks = tab_marks(ui.ctx(), self.panels.as_slice());
                let row = TabRow {
                    anchor: self.anchor.clone(),
                    panels: self.panels.clone(),
                    marks,
                    active: self.active,
                    closable: self.closable,
                    wheel_selects: self.wheel_selects_tabs,
                    dock: self.dock,
                    sent: Outbox::new(&mut sent),
                };
                // The env around the tab row holds only values its key follows (the shell, the dock's arrangement, a
                // floating window's layer), no handle or context rebuilt each pass, so it replays at rest.
                MemoView::new(("tabs", cx.id), row, tab_row::<P>).show(ui)
            })
            .inner;
        self.extra = extra;
        // A press on the group's empty body focuses its panel, as in Photoshop.
        if surface_pressed && let Some(strip) = strip {
            focus::request(ui.ctx(), FocusTarget::Id(strip));
        }
        let size = self.size;
        let reported = &mut self.reported;
        for event in sent {
            match event {
                TabEvent::Picked(key) => reported.picked = Some(key),
                TabEvent::Closed(key) => reported.closed.push(key),
                TabEvent::Menu(request) => reported.menu = Some(request),
                TabEvent::TornOff(torn) => reported.torn_off = Some(torn),
                // The strip's empty room is a handle the group is dragged by; a double click on it minimizes the group.
                TabEvent::EmptyDrag => reported.empty_drag = true,
                TabEvent::EmptyDouble => reported.toggle_minimized = true,
                // The tab's drag records the arrangement it started on and the group's size, which only the group reads:
                // the tab row's measuring runs see no size.
                TabEvent::DragStarted => {
                    reported.drag_started = true;
                    crate::runtime::drag::amend::<PanelDrag>(ui.ctx(), |drag| {
                        drag.started = started;
                        drag.source = Some(size);
                    });
                }
            }
        }
        if let Some(caption) = self.panels.as_slice().iter().find(|panel| panel.key == self.active).and_then(|panel| panel.caption.clone()) {
            Text::new(caption).role(TypeRole::Caption).shade(Shade::Faint).show(ui);
        }
    }
}

/// What the user did on a group's tab row, in the order the row reported it.
enum TabEvent {
    /// A tab was picked (a click, the wheel, the overflow menu); the last pick wins.
    Picked(PanelKey),
    /// A tab's close button or a middle click closed it.
    Closed(PanelKey),
    /// A context request on a tab: the group menu opens at its point.
    Menu(ContextMenuRequest<PanelKey>),
    /// A tab was dragged out of the dock's windows.
    TornOff(TornOff<PanelKey>),
    /// A drag started on the strip's empty room: the group's drag.
    EmptyDrag,
    /// A double click on the strip's empty room.
    EmptyDouble,
    /// A tab's drag started.
    DragStarted,
}

/// The props of a group's tab row: the tabs and how they show, the group's size where a tab's drag starts, and the
/// outbox for what the user did.
#[derive(MemoProps)]
struct TabRow<'a, P> {
    /// The group's anchor panel, which names its drop spots.
    #[memo_props(hash = "a dock's panels are plain values it keys by their hash")]
    anchor: P,
    #[memo_props(hash = "its Hash is the content key taken when the titles were made")]
    panels: Titles,
    /// The marked tabs, each with the hint that says why: resolved outside the row, so the row's key follows them.
    #[memo_props(hash = "panel keys and hint texts are plain values")]
    marks: Vec<(PanelKey, Option<Arc<str>>)>,
    active: PanelKey,
    closable: bool,
    wheel_selects: bool,
    dock: Option<Id>,
    sent: Outbox<'a, TabEvent>,
}

/// The tabs of `panels` whose toggle command marks them, as it marks the panel's rail button, with the command's hint.
fn tab_marks(ctx: &egui::Context, panels: &[PanelTitle]) -> Vec<(PanelKey, Option<Arc<str>>)> {
    panels
        .iter()
        .filter_map(|panel| {
            let resolved = commands::resolve(ctx, panel.command.clone()?);
            IconButton::shows_marker(&resolved).then(|| (panel.key, resolved.hint.clone()))
        })
        .collect()
}

/// A group's tab strip with its tab insertion spots. Returns the strip's id.
fn tab_row<P: Clone + PartialEq + Debug + Hash + Send + Sync + 'static>(row: &mut TabRow<'_, P>, ui: &mut Ui) -> Id {
    let env = crate::runtime::env::Env::of(ui);
    let name = Label::from(env.words::<DockWords>().panels.as_str().to_owned());
    let rtl = env.direction.is_rtl();
    let (panels, active, closable) = (row.panels.as_slice(), row.active, row.closable);
    let from = PanelKey::of(&row.anchor);
    let drags = crate::runtime::drag::started(ui.ctx());
    let source = keyed(panels, |panel: &PanelTitle| panel.key).with_text(|panel| Cow::Borrowed(panel.title.as_str()));
    let closes = |panel: &PanelTitle| closable && panel.closable;
    let kind = if panels.iter().any(closes) { TabKind::Document } else { TabKind::Panel };
    let mut strip = TabStrip::new(name)
        .kind(kind)
        .shown(active)
        .tear_off()
        .natural_height(true)
        .can_close(move |key: &PanelKey| panels.iter().any(|panel| &panel.key == key && closes(panel)))
        .drag_payload(move |drag: &ListDrag<PanelKey>| Some(PanelDrag { panel: drag.grabbed, from, source: None, started: None }));
    if row.wheel_selects {
        strip = strip.wheel_selects();
    }
    let marks = &row.marks;
    let strip = strip.show_items(ui, &source, &mut |key, _| {
        let panel = panels.iter().find(|panel| &panel.key == key);
        let title = panel.map_or_else(Label::default, |panel| panel.title.clone());
        // The panel's toggle command marks its tab as it marks the panel's rail button, with the hint to say why.
        let mark = marks.iter().find(|(marked, _)| marked == key);
        let mut tab = Tab::new(title).closable(panel.is_some_and(closes)).marked(mark.is_some());
        if let Some(count) = panel.and_then(|panel| panel.count) {
            tab = tab.detail(env.format().integer(u64::try_from(count).unwrap_or(u64::MAX)));
        }
        match mark.and_then(|(_, hint)| hint.clone()) {
            Some(hint) => tab.tooltip(hint),
            None => tab,
        }
    });
    for event in strip.response.events {
        if let crate::contract::CollectionEvent::Selection(craft_behavior::SelectionChange::Set(keys)) = event
            && let Some(key) = keys.last()
        {
            row.sent.send(TabEvent::Picked(*key));
        }
    }
    if let Some(dock) = row.dock {
        register_insertions(ui.ctx(), dock, &row.anchor, panels, &strip.tab_rects, rtl);
    }
    if crate::runtime::drag::started(ui.ctx()) != drags && crate::runtime::drag::active::<PanelDrag>(ui.ctx()).is_some_and(|drag| drag.from == from) {
        row.sent.send(TabEvent::DragStarted);
    }
    if let Some(key) = strip.picked {
        row.sent.send(TabEvent::Picked(key));
    }
    for key in strip.closed {
        row.sent.send(TabEvent::Closed(key));
    }
    if let Some(request) = strip.menu {
        row.sent.send(TabEvent::Menu(request));
    }
    if let Some(torn) = strip.torn_off {
        row.sent.send(TabEvent::TornOff(torn));
    }
    if strip.empty_drag {
        row.sent.send(TabEvent::EmptyDrag);
    }
    if strip.empty_double {
        row.sent.send(TabEvent::EmptyDouble);
    }
    strip.response.response.id
}

/// Registers the tab insertion spots of a group: the half of each shown tab nearer the start edge inserts before
/// it, the other half after it, and each spot's mark is the line at the boundary it inserts at.
fn register_insertions<P: Clone + PartialEq + Debug + Hash + Send + Sync + 'static>(
    ctx: &egui::Context,
    dock: Id,
    anchor: &P,
    panels: &[PanelTitle],
    tab_rects: &[(PanelKey, Rect)],
    rtl: bool,
) {
    for (key, tab) in tab_rects {
        let Some(at) = panels.iter().position(|panel| panel.key == *key) else { continue };
        let middle = tab.center().x;
        let (near, far) = if rtl {
            (Rect::from_min_max(Pos2::new(middle, tab.top()), tab.max), Rect::from_min_max(tab.min, Pos2::new(middle, tab.bottom())))
        } else {
            (Rect::from_min_max(tab.min, Pos2::new(middle, tab.bottom())), Rect::from_min_max(Pos2::new(middle, tab.top()), tab.max))
        };
        let (start, end) = if rtl { (tab.right(), tab.left()) } else { (tab.left(), tab.right()) };
        let boundary = |x: f32| Rect::from_min_max(Pos2::new(x, tab.top()), Pos2::new(x, tab.bottom()));
        DockTargets::<P>::register_in(ctx, dock, DockSpot::tab(anchor.clone(), at), near, boundary(start));
        DockTargets::<P>::register_in(ctx, dock, DockSpot::tab(anchor.clone(), at + 1), far, boundary(end));
    }
}
