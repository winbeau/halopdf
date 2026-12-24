//! `RibbonGroup`: a titled group of controls in the ribbon's row.

use std::hash::Hash;

use craft_behavior::IconId;
use craft_keymap::CommandRef;
use craft_ui::buttons::{Arrangement, Button, ControlPlace, IconButton};
use craft_ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _, Sizing, Trigger};
use craft_ui::display::{Divider, Shade, Text};
use craft_ui::layout::{RowAlign, levelled_unit};
use craft_ui::layout_components::{Row, Stack};
use craft_ui::popover::Popover;
use craft_ui::primitives::IconSpec;
use craft_ui::runtime::env::{Env, Label, with_env};
use craft_ui::runtime::measure;
use craft_ui::runtime::memory::{key_salt, with_session};
use craft_ui::style::TypeRole;
use egui::{Id, Pos2, Rect, Ui, Vec2};

use super::{GroupLevel, RibbonLook, RibbonRow};

craft_ui::words! {
    /// The words of a ribbon group.
    struct GroupWords {
        launcher: template "ribbon.launcher" = "{title} settings";
    }
}

/// The arrow of a collapsed group's button where the look sets menu arrows: the small filled triangle.
const COLLAPSED_ARROW: craft_ui::controls::disclosure::DisclosureGlyph = craft_ui::controls::disclosure::DisclosureGlyph::new(1.0);

/// The levels a group shows at, widest first: the order the row's levelled units report their widths in.
pub(super) const LEVELS: [GroupLevel; 3] = [GroupLevel::Full, GroupLevel::Compact, GroupLevel::Collapsed];

/// The levels the groups of a row step through together as it narrows. The groups that give way first
/// ([`RibbonGroup::first_to_shrink`]) reach their last level before any other group leaves its first.
const STEPS: [GroupLevel; 5] = [GroupLevel::Full, GroupLevel::Full, GroupLevel::Full, GroupLevel::Compact, GroupLevel::Collapsed];
const FIRST_STEPS: [GroupLevel; 5] = [GroupLevel::Full, GroupLevel::Compact, GroupLevel::Collapsed, GroupLevel::Collapsed, GroupLevel::Collapsed];

/// A group of the ribbon: a title, an icon for its collapsed form, and an optional launcher. Each
/// group sets its `GroupLevel` for its content; groups are access nodes (role group, named by
/// their title), and a collapsed group opens a popover.
pub(in crate) struct RibbonGroup<'a> {
    /// The group's identity: it keeps levels apart where titles repeat.
    key: u64,
    title: Label,
    icon: IconSpec<'a>,
    launcher: Option<CommandRef>,
    /// Whether the group gives way before the others.
    first: bool,
}

impl<'a> RibbonGroup<'a> {
    /// A group identified by `key`, titled `title`, with `icon` on its collapsed button.
    pub(in crate) fn new(key: impl Hash, title: impl Into<Label>, icon: IconSpec<'a>) -> Self {
        RibbonGroup { key: key_salt(&key), title: title.into(), icon, launcher: None, first: false }
    }

    /// The command of the group's dialog launcher.
    pub(in crate) fn launcher(mut self, command: impl Into<CommandRef>) -> Self {
        self.launcher = Some(command.into());
        self
    }

    /// Shrinks and collapses this group before any other group of the row gives way: a gallery, whose tiles are samples
    /// of what its drop-down holds.
    pub(in crate) fn first_to_shrink(mut self) -> Self {
        self.first = true;
        self
    }

    /// The group's content over its title, with no gap between them. The content sits at the group's top and the title
    /// at its foot, on a line `line` high in every group, so the titles of groups with and without a launcher share one
    /// line; the room between them fills. A group fills the line of the ribbon's row (`unit`), so every group's title
    /// sits at the foot of the row.
    fn open(&self, ui: &mut Ui, add: &mut dyn FnMut(&mut Ui), room: &TitleRoom) {
        if room.icons.untitled {
            self.open_untitled(ui, add, room);
            return;
        }
        let line = if room.line.is_finite() { room.line.max(0.0) } else { 0.0 };
        let side = if self.launcher.is_some() { line } else { 0.0 };
        let mut title = Rect::NOTHING;
        let shown = Stack::new().gap(Gap::None).sizing(Sizing::FillHeight).show(ui, |ui, _| {
            // A look that sets the row height (`RibbonLook::row`) packs its columns as close as its rows: a tight gap
            // apart, as the old ribbon packed them.
            let columns = if room.icons.row > 0 { Gap::Tight } else { Gap::Row };
            Row::new().gap(columns).show(ui, |ui, _| add(ui));
            // The room between the content and the title.
            Stack::new().sizing(Sizing::FillHeight).show(ui, |_, _| {});
            // The title centred across the group's width as the old ribbon centred it, the launcher's square included:
            // the row keeps the launcher's room on both sides of the title, so a group as narrow as its title still
            // centres it clear of the launcher.
            title = Row::new()
                .gap(Gap::None)
                .fill_width()
                .align(RowAlign::Center)
                .show(ui, |ui, _| {
                    craft_ui::layout::place_in_flow(ui, Vec2::new(side, line));
                    Text::new(self.title.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
                    craft_ui::layout::place_in_flow(ui, Vec2::new(side, 0.0));
                })
                .output
                .rect;
        });
        let group = shown.output.rect;
        // The dialog launcher: a square as high as the title line, at the group's end edge on that line, as the old
        // ribbon placed it. It shows at its place, not in the flow, so it never makes its group's title line taller.
        if let Some(command) = &self.launcher
            && group.is_finite()
            && title.is_finite()
        {
            let rtl = Env::of(ui).direction.is_rtl();
            let x = if rtl { group.min.x } else { group.max.x - side };
            let at = Rect::from_min_size(Pos2::new(x, title.center().y - side / 2.0), Vec2::splat(side));
            let words = Env::of(ui).words::<GroupWords>();
            let name = words.launcher.fill(&[("title", self.title.as_str())]);
            // The launcher keeps the framework's glyph side: the ribbon's icon sides are its buttons', not this square's.
            let icon = room.launcher.clone();
            with_env(
                ui,
                |overrides| {
                    overrides.values.set(RibbonLook::default());
                },
                |ui| IconButton::command(icon, command.clone()).label(name).show_at(ui, at),
            );
        }
    }

    /// The group's content with no title (`RibbonLook::untitled`): the title is the group's accessible name alone. The
    /// dialog launcher, where the group has one, stands after the content at the foot of the group, a small icon button
    /// named by the title.
    fn open_untitled(&self, ui: &mut Ui, add: &mut dyn FnMut(&mut Ui), room: &TitleRoom) {
        let columns = if room.icons.row > 0 { Gap::Tight } else { Gap::Row };
        Row::new().gap(columns).sizing(Sizing::FillHeight).show(ui, |ui, _| {
            add(ui);
            if let Some(command) = &self.launcher {
                let words = Env::of(ui).words::<GroupWords>();
                let name = words.launcher.fill(&[("title", self.title.as_str())]);
                let icon = room.launcher.clone();
                Stack::new().gap(Gap::None).sizing(Sizing::FillHeight).show(ui, |ui, _| {
                    Stack::new().sizing(Sizing::FillHeight).show(ui, |_, _| {});
                    IconButton::command(icon.clone(), command.clone()).label(name.clone()).show(ui);
                });
            }
        });
    }

    /// One button with the group's icon and title; its popover holds the content at the full level, and the dialog launcher
    /// after it, where the group has one. A press in a popup the content opens does not close the popover: the overlay
    /// family keeps it open.
    fn collapsed(&self, ui: &mut Ui, add: &mut dyn FnMut(&mut Ui), (icons, launcher): (RibbonLook, &IconId)) {
        let face = Button::new(self.title.clone()).icon(self.icon.clone()).arrangement(Arrangement::Stacked);
        // A look that sets menu arrows (`RibbonLook::arrow`) marks the collapsed group's button as the menu it opens.
        let face = if icons.arrow > 0 { face.trailing_icon(IconSpec::glyph(&COLLAPSED_ARROW)) } else { face };
        let button = face.show(ui);
        Popover::new(self.title.clone(), Bind::kept()).overlay(|overlay| overlay.opened_by(&button.response, Trigger::Click)).show(ui, |ui, _| {
            with_env(
                ui,
                |overrides| {
                    overrides.values.set(GroupLevel::Full);
                    overrides.values.set(ControlPlace::Ribbon);
                    overrides.values.set(icons);
                },
                |ui| {
                    Row::new().show(ui, |ui, _| {
                        add(ui);
                        if let Some(command) = &self.launcher {
                            let name = Env::of(ui).words::<GroupWords>().launcher.fill(&[("title", self.title.as_str())]);
                            IconButton::command(launcher.clone(), command.clone()).label(name).show(ui);
                        }
                    });
                },
            );
        });
    }

    /// The group as the row shows it at `level`: one container `id`, a group node named by the title (a labelled
    /// `Stack` reports `Role::GROUP`), holding the body and, after another group, the separator before it. The group fills the height of the
    /// row's line: the tallest group's content and title, at least the row's least height (`Ribbon`'s row). The
    /// separator fills the group's height. The node is a stack around the row of body and separator, so a group never
    /// sets the line its neighbours sit on: an open group stands at the row's top, and a collapsed group's button sits
    /// in the middle of its height. Returns the rect it took.
    fn unit(&self, ui: &mut Ui, id: Id, add: &mut dyn FnMut(&mut Ui), (level, leads): (GroupLevel, bool), room: &TitleRoom) -> Rect {
        Stack::new()
            .id(id)
            .label(self.title.clone())
            .sizing(Sizing::FillHeight)
            .show(ui, |ui, _| {
                Row::new().sizing(Sizing::FillHeight).show(ui, |ui, _| {
                    // Between two groups, so none stands before the first or after the last. Untitled groups stand apart
                    // by short separators that clear the card's top and foot.
                    if !leads {
                        let inset = if room.icons.untitled { room.separator_inset } else { 0.0 };
                        Divider::vertical().inset(inset).show(ui);
                    }
                    if level == GroupLevel::Collapsed {
                        self.collapsed(ui, add, (room.icons, &room.launcher));
                    } else {
                        self.open(ui, add, room);
                    }
                });
            })
            .output
            .rect
    }
}

/// What a group took at each level it was measured at. A group's content does not know the row's room, so a window whose
/// width changes measures nothing again while the row shows the same.
#[derive(Clone, Debug, Default, PartialEq)]
struct Extents {
    /// What they are of: the row's content (`RibbonRow::of`), at this scale.
    of: Option<(u128, u32)>,
    full: Option<Vec2>,
    compact: Option<Vec2>,
    collapsed: Option<Vec2>,
}

impl Extents {
    fn at(&mut self, level: GroupLevel) -> &mut Option<Vec2> {
        match level {
            GroupLevel::Compact => &mut self.compact,
            GroupLevel::Collapsed => &mut self.collapsed,
            _ => &mut self.full,
        }
    }
}

/// Where a group's title goes: at its foot, on a line `line` high.
#[derive(Clone, Debug)]
struct TitleRoom {
    line: f32,
    /// The icon sides the group's buttons take.
    icons: RibbonLook,
    /// The dialog launcher's icon (`Ribbon::launcher_icon`).
    launcher: IconId,
    /// How far an untitled group's separator stops short of the row's top and foot.
    separator_inset: f32,
}

impl RibbonRow<'_> {
    /// Adds `group` to the row, at the level the row's fit gives it; `add` fills its content.
    ///
    /// The group is a levelled unit of the row (`layout::levelled_unit`): when the row measures (its room or its
    /// content changed), it runs `add` once at each level to measure the group, and gives each group its level by
    /// production's rule ([`plan`](super::plan)); a pass in which nothing the row measures changed shows each group
    /// once, at its kept level. In a kept row ([`Ribbon::show_kept`](super::Ribbon::show_kept)) a level is measured once
    /// for the row's tab and state, whatever its room. So `add` must be free of side effects in a measuring run, as every row body is: it
    /// reads the outputs of the controls it shows, and the framework reports those in the real run only.
    pub(in crate) fn group(&mut self, group: RibbonGroup<'_>, mut add: impl FnMut(&mut Ui)) -> &mut Self {
        let id = self.base.with(("ribbon.group", group.key));
        let mut shown = None;
        let separator_inset = craft_ui::contract::Gap::Stack.points(self.ui);
        let room = TitleRoom { line: self.title_line, icons: self.icons, launcher: self.launcher.clone(), separator_inset };
        let steps = if group.first { FIRST_STEPS } else { STEPS };
        let leads = std::mem::replace(&mut self.leads, false);
        let ctx = self.ui.ctx().clone();
        // What the levels took: a measuring sweep runs every step in order, and a step at a level that was measured takes
        // the same room without running the group again. A row that does not say what it shows forgets them.
        let of = self.of.map(|of| (of, ctx.pixels_per_point().to_bits()));
        let slot = id.with("extents");
        let kept = with_session(&ctx, slot, |kept: &mut Extents| kept.clone());
        let mut extents = if of.is_some() && kept.of == of { kept.clone() } else { Extents { of, ..Extents::default() } };
        levelled_unit(self.ui, id, steps.len(), |ui, at| {
            let level = steps.get(at).copied().unwrap_or(GroupLevel::Collapsed);
            let measuring = ui.is_sizing_pass() || measure::active(&ctx);
            if measuring && let Some(took) = *extents.at(level) {
                ui.allocate_space(took);
                return;
            }
            // A ribbon's controls take the ribbon's look: flat buttons, fields as long as the ribbon's.
            let rect = with_env(
                ui,
                |overrides| {
                    overrides.values.set(level);
                    overrides.values.set(ControlPlace::Ribbon);
                    overrides.values.set(room.icons);
                },
                |ui| group.unit(ui, id, &mut add, (level, leads), &room),
            );
            // What the sweep measures: all the step's region took.
            let took = ui.min_rect().size();
            if measuring {
                *extents.at(level) = Some(took);
            } else if extents.at(level).is_some_and(|measured| (measured.x - took.x).abs() > 1.0) {
                // The content changed in a way the row's state does not tell: the next sweep measures it anew.
                extents = Extents::default();
            }
            shown = Some(rect);
        });
        if of.is_some() && extents != kept {
            with_session(&ctx, slot, |kept: &mut Extents| *kept = extents);
        }
        if let Some(rect) = shown {
            self.groups.push(rect);
        }
        self
    }
}

/// How many small buttons a column of a ribbon group stacks: two on the row pitch of a document app's font and
/// paragraph groups (a small button's height and a stack gap between them, about 28 points), or three on the small
/// buttons' own pitch (about 20 points), icon and label each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub(in crate) enum SmallRows {
    /// Two rows, a stack gap apart.
    Two,
    /// Three rows, touching.
    Three,
}

/// Shows `add`'s small buttons as one column of a ribbon group, `rows` of them, in the middle of the row's height: the
/// gap between them gives the row pitch (`SmallRows`). The column holds no node of its own. `add` may run twice in a
/// pass (measuring, then showing), as a stack's body does.
pub(in crate) fn small_rows(ui: &mut Ui, rows: SmallRows, mut add: impl FnMut(&mut Ui)) {
    let gap = match rows {
        SmallRows::Two => Gap::Stack,
        SmallRows::Three => Gap::None,
    };
    // The room the column leaves in the row's height stands above and below it in equal parts.
    let spare = |ui: &mut Ui| {
        Stack::new().sizing(Sizing::FillHeight).show(ui, |_, _| {});
    };
    Stack::new().gap(Gap::None).sizing(Sizing::FillHeight).show(ui, |ui, _| {
        spare(ui);
        Stack::new().gap(gap).show(ui, |ui, _| add(ui));
        spare(ui);
    });
}
