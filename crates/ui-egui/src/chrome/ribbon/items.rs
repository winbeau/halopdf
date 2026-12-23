//! The buttons of the ribbon's tabs, described as data: a group says which commands it has, and shows them large, or small
//! once the ribbon has taken room from it.

use std::borrow::Cow;

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ribbon::{GroupLevel, SmallRows, small_rows};
use craft::ui::buttons::{Arrangement, Button, SplitButton, ToggleButton};
use craft::ui::contract::{Bind, BodyCx, Props as _, Show as _, ShowContainer as _, TooltipSpec, Trigger};
use craft::ui::controls::disclosure::DisclosureGlyph;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use egui::Ui;

use super::RibbonAction;

/// What a row of a button's menu does.
enum Row {
    Run(CommandRef),
    Act(RibbonAction),
}

/// A row of a button's menu: what it does, and its name where its command has none of its own.
pub(super) struct Choice {
    row: Row,
    label: Option<Cow<'static, str>>,
    /// Whether it is the one in use, for a row that is one of several values.
    chosen: Option<bool>,
}

impl Choice {
    fn new(row: Row, label: Option<Cow<'static, str>>) -> Self {
        Choice { row, label, chosen: None }
    }

    /// One value of several, with a dot when it is the one in use.
    pub(super) fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = Some(chosen);
        self
    }
}

/// A row for `command`, by its own name.
pub(super) fn choice(command: impl Into<CommandRef>) -> Choice {
    Choice::new(Row::Run(command.into()), None)
}

/// A row for `command` called `label`.
pub(super) fn named(command: impl Into<CommandRef>, label: &'static str) -> Choice {
    Choice::new(Row::Run(command.into()), Some(label.into()))
}

/// A row called `label` that does `action`.
pub(super) fn act(action: RibbonAction, label: impl Into<Cow<'static, str>>) -> Choice {
    Choice::new(Row::Act(action), Some(label.into()))
}

/// What a button does.
enum Does {
    /// Runs its command.
    Run(CommandRef),
    /// Does something of the ribbon's own, unless it is off.
    Act(RibbonAction, bool),
    /// Runs its command and shows whether it is on.
    Toggle(CommandRef),
    /// Runs its command; `.1` says that its tool is the one in hand.
    Tool(CommandRef, bool),
    /// Runs its command; its arrow opens more of the kind.
    Split(CommandRef, Vec<Choice>),
    /// Opens its menu, unless it is off.
    Menu(Vec<Choice>, bool),
}

/// A button of a group.
pub(super) struct Item {
    does: Does,
    label: &'static str,
    /// The full name, when the label is shorter.
    full: Option<&'static str>,
    /// The name with the key that does the same, for one that runs no command: the framework adds a command's key itself.
    keyed: Option<String>,
    /// The icon of the small button; a large one's is this name with `-24` where the set has it.
    icon: &'static str,
    large_icon: &'static str,
    /// Whether what it does is on, for one that turns something of the ribbon's own on and off.
    on: Option<bool>,
    /// What it does, in a sentence, for one whose command doesn't say (`about`).
    about: Option<&'static str>,
    /// Why it is off, for one that runs no command: a command says it itself.
    off_because: Option<&'static str>,
}

impl Item {
    fn new(does: Does, label: &'static str, (icon, large_icon): (&'static str, &'static str)) -> Self {
        Item { does, label, full: None, keyed: None, icon, large_icon, on: None, about: None, off_because: None }
    }

    /// A button that runs `command`.
    pub(super) fn run(command: impl Into<CommandRef>, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Run(command.into()), label, icons)
    }

    /// A button that does `action`.
    pub(super) fn act(action: RibbonAction, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Act(action, true), label, icons)
    }

    /// Off unless `enabled`; for a button that runs no command.
    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        if let Does::Act(_, on) | Does::Menu(_, on) = &mut self.does {
            *on = enabled;
        }
        self
    }

    /// Turns something of the ribbon's own on and off, which is `on` now.
    pub(super) fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }

    /// A button that turns `command` on and off.
    pub(super) fn toggle(command: impl Into<CommandRef>, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Toggle(command.into()), label, icons)
    }

    /// A button that takes the tool of `command`, which `in_hand` says is the current one.
    pub(super) fn tool(command: impl Into<CommandRef>, in_hand: bool, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Tool(command.into(), in_hand), label, icons)
    }

    /// A button that runs `command`, with `more` under its arrow.
    pub(super) fn split(command: impl Into<CommandRef>, more: Vec<Choice>, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Split(command.into(), more), label, icons)
    }

    /// A button that opens a menu of `choices`.
    pub(super) fn menu(choices: Vec<Choice>, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Menu(choices, true), label, icons)
    }

    /// Says in the tooltip what it does.
    pub(super) fn about(mut self, about: &'static str) -> Self {
        self.about = Some(about);
        self
    }

    /// Calls it `keyed` in the tooltip, its name with a key: "Format painter (⇧⌘C)"; for a button that runs no command.
    pub(super) fn keyed(mut self, keyed: String) -> Self {
        self.keyed = Some(keyed);
        self
    }

    /// Off when `reason` says why; for a button that runs no command.
    pub(super) fn unless(self, reason: Option<&'static str>) -> Self {
        let mut item = self.enabled(reason.is_none());
        item.off_because = reason;
        item
    }

    /// The tooltip: the full name, to which the framework adds the shortcut, and what the button does; for one that is
    /// off, why. A command that is off says so below that.
    fn tip(&self) -> TooltipSpec {
        let name = self.keyed.clone().unwrap_or_else(|| self.full.unwrap_or(self.label).replace('\n', " "));
        let command = match &self.does {
            Does::Run(command) | Does::Toggle(command) | Does::Tool(command, _) | Does::Split(command, _) => Some(command),
            Does::Act(..) | Does::Menu(..) => None,
        };
        let about = self.about.or_else(|| command.and_then(|command| super::about::about(&command.id)));
        let said = |more: Option<&str>| more.map_or_else(|| name.clone(), |more| format!("{name}\n{more}"));
        let tip = TooltipSpec::new(said(about));
        if self.off_because.is_some() { tip.disabled_text(said(self.off_because)) } else { tip }
    }

    /// Says `full` in the tooltip, for a label cut to one line.
    pub(super) fn full(mut self, full: &'static str) -> Self {
        self.full = Some(full);
        self
    }

    /// Shows the button; what it, or a row of its menu, does of the ribbon's own.
    fn show(&self, ui: &mut Ui, arrangement: Arrangement) -> Option<RibbonAction> {
        let icon = IconId::new(if arrangement == Arrangement::Stacked { self.large_icon } else { self.icon });
        #[cfg(test)]
        if let Does::Split(_, choices) | Does::Menu(choices, _) = &self.does {
            let commands = choices.iter().filter_map(|choice| if let Row::Run(command) = &choice.row { Some(command.key()) } else { None });
            crate::chrome::reach_tests::keep_menu(ui.ctx(), commands);
        }
        let mut done = None;
        match &self.does {
            Does::Act(action, enabled) => {
                let clicked = if let Some(on) = self.on {
                    let toggle = ToggleButton::new(self.label, Bind::given(on)).tooltip(self.tip()).icon(icon).arrangement(arrangement);
                    toggle.enabled(*enabled).show(ui).response.clicked()
                } else {
                    Button::new(self.label).tooltip(self.tip()).icon(icon).arrangement(arrangement).enabled(*enabled).show(ui).clicked()
                };
                done = clicked.then(|| action.clone());
            }
            Does::Run(command) => {
                Button::command(command.clone()).label(self.label).tooltip(self.tip()).icon(icon).arrangement(arrangement).show(ui);
            }
            Does::Toggle(command) => {
                ToggleButton::command(command.clone()).label(self.label).tooltip(self.tip()).icon(icon).arrangement(arrangement).show(ui);
            }
            Does::Tool(command, in_hand) => {
                let button = Button::command(command.clone()).label(self.label).tooltip(self.tip()).icon(icon).arrangement(arrangement);
                button.selected(*in_hand).show(ui);
            }
            Does::Split(command, more) => {
                let menu = |ui: &mut Ui, _: &mut BodyCx<'_>| done = rows(ui, more).or(done.take());
                SplitButton::<u8>::command(command.clone(), craft::ui::buttons::SplitMenu::Body(Box::new(menu)))
                    .label(self.label)
                    .tooltip(self.tip())
                    .arrow_label(crate::i18n::fmt(tl!("More of {name}"), &[("name", self.label)]))
                    .icon(icon)
                    .arrangement(arrangement)
                    .show(ui);
            }
            Does::Menu(choices, enabled) => {
                const ARROW: DisclosureGlyph = DisclosureGlyph::new(1.0);
                let button = Button::new(self.label).tooltip(self.tip()).icon(icon).trailing_icon(IconSpec::glyph(&ARROW)).arrangement(arrangement);
                let button = button.enabled(*enabled).show(ui);
                Menu::new(self.label).opened_by(&button.response, Trigger::Press).show(ui, |ui, _| done = rows(ui, choices).or(done.take()));
            }
        }
        done
    }
}

/// Shows `choices`; what the one picked does of the ribbon's own.
fn rows(ui: &mut Ui, choices: &[Choice]) -> Option<RibbonAction> {
    let mut done = None;
    for choice in choices {
        match &choice.row {
            Row::Run(command) => {
                let label = choice.label.as_ref().map_or_else(|| crate::commands::control_label(&command.id), |label| label.clone().into_owned());
                let mut item = MenuItem::command(command.clone()).label(label);
                if let Some(icon) = super::about::icon(command) {
                    item = item.icon(IconId::new(icon));
                }
                item.show(ui);
            }
            Row::Act(action) => {
                let mut item = MenuItem::new(choice.label.clone().unwrap_or_default().into_owned());
                if let Some(chosen) = choice.chosen {
                    item = item.radio_mark(chosen);
                }
                if item.show(ui).ran {
                    done = Some(action.clone());
                }
            }
        }
    }
    done
}

/// Whether the group being shown has given room away: its large buttons are small then.
fn compact(ui: &Ui) -> bool {
    Env::of(ui).get::<GroupLevel>() == GroupLevel::Compact
}

/// `items` as large buttons side by side, or, once the group has given way, as small ones in columns of three; what the
/// one pressed does of the ribbon's own.
pub(super) fn large(ui: &mut Ui, items: &[Item]) -> Option<RibbonAction> {
    if compact(ui) {
        return columns(ui, items, 3);
    }
    items.iter().fold(None, |done, item| item.show(ui, Arrangement::Stacked).or(done))
}

/// `items` as small buttons in columns `high` high.
pub(super) fn columns(ui: &mut Ui, items: &[Item], high: usize) -> Option<RibbonAction> {
    let mut done = None;
    for column in items.chunks(high) {
        let pitch = if column.len() == 3 { SmallRows::Three } else { SmallRows::Two };
        small_rows(ui, pitch, |ui| {
            for item in column {
                done = item.show(ui, Arrangement::Inline).or(done.take());
            }
        });
    }
    done
}

/// `items` as small buttons in columns of two: icon and name, or the icon alone once the group has given way; what the
/// one pressed does of the ribbon's own.
pub(super) fn small(ui: &mut Ui, items: &[Item]) -> Option<RibbonAction> {
    columns(ui, items, 2)
}
