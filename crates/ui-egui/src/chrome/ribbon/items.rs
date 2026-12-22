//! The buttons of the Home, Insert and View tabs, described as data: a group says which commands it has, and shows them
//! large, or small once the ribbon has taken room from it.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ribbon::{GroupLevel, SmallRows, small_rows};
use craft::ui::buttons::{Arrangement, Button, SplitButton, ToggleButton};
use craft::ui::contract::{BodyCx, Gap, Props as _, Show as _, ShowContainer as _, TooltipSpec, Trigger};
use craft::ui::controls::disclosure::DisclosureGlyph;
use craft::ui::layout_components::Row;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use egui::Ui;

/// A row of a button's menu: a command, and its name where the command has none of its own.
pub(super) struct Choice {
    command: CommandRef,
    label: Option<&'static str>,
}

/// A row for `command`, by its own name.
pub(super) fn choice(command: impl Into<CommandRef>) -> Choice {
    Choice { command: command.into(), label: None }
}

/// A row for `command` called `label`.
pub(super) fn named(command: impl Into<CommandRef>, label: &'static str) -> Choice {
    Choice { command: command.into(), label: Some(label) }
}

/// What a button does.
enum Does {
    /// Runs its command.
    Run(CommandRef),
    /// Runs its command and shows whether it is on.
    Toggle(CommandRef),
    /// Runs its command; `.1` says that its tool is the one in hand.
    Tool(CommandRef, bool),
    /// Runs its command; its arrow opens more of the kind.
    Split(CommandRef, Vec<Choice>),
    /// Opens its menu.
    Menu(Vec<Choice>),
}

/// A button of a group.
pub(super) struct Item {
    does: Does,
    label: &'static str,
    /// The full name, when the label is shorter.
    full: Option<&'static str>,
    /// The icon of the small button; a large one's is this name with `-24` where the set has it.
    icon: &'static str,
    large_icon: &'static str,
}

impl Item {
    fn new(does: Does, label: &'static str, (icon, large_icon): (&'static str, &'static str)) -> Self {
        Item { does, label, full: None, icon, large_icon }
    }

    /// A button that runs `command`.
    pub(super) fn run(command: impl Into<CommandRef>, label: &'static str, icons: (&'static str, &'static str)) -> Self {
        Self::new(Does::Run(command.into()), label, icons)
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
        Self::new(Does::Menu(choices), label, icons)
    }

    /// Says `full` in the tooltip, for a label cut to one line.
    pub(super) fn full(mut self, full: &'static str) -> Self {
        self.full = Some(full);
        self
    }

    fn show(&self, ui: &mut Ui, arrangement: Arrangement) {
        let icon = IconId::new(if arrangement == Arrangement::Stacked { self.large_icon } else { self.icon });
        let tip = || TooltipSpec::new(self.full.unwrap_or(self.label));
        match &self.does {
            Does::Run(command) => {
                Button::command(command.clone()).label(self.label).tooltip(tip()).icon(icon).arrangement(arrangement).show(ui);
            }
            Does::Toggle(command) => {
                ToggleButton::command(command.clone()).label(self.label).tooltip(tip()).icon(icon).arrangement(arrangement).show(ui);
            }
            Does::Tool(command, in_hand) => {
                let button = Button::command(command.clone()).label(self.label).tooltip(tip()).icon(icon).arrangement(arrangement);
                button.selected(*in_hand).show(ui);
            }
            Does::Split(command, more) => {
                let menu = |ui: &mut Ui, _: &mut BodyCx<'_>| rows(ui, more);
                SplitButton::<u8>::command(command.clone(), craft::ui::buttons::SplitMenu::Body(Box::new(menu)))
                    .label(self.label)
                    .tooltip(tip())
                    .arrow_label(crate::i18n::fmt(tl!("More of {name}"), &[("name", self.label)]))
                    .icon(icon)
                    .arrangement(arrangement)
                    .show(ui);
            }
            Does::Menu(choices) => {
                const ARROW: DisclosureGlyph = DisclosureGlyph::new(1.0);
                let button =
                    Button::new(self.label).tooltip(tip()).icon(icon).trailing_icon(IconSpec::glyph(&ARROW)).arrangement(arrangement).show(ui);
                Menu::new(self.label).opened_by(&button.response, Trigger::Press).show(ui, |ui, _| rows(ui, choices));
            }
        }
    }
}

fn rows(ui: &mut Ui, choices: &[Choice]) {
    for choice in choices {
        let row = MenuItem::command(choice.command.clone());
        match choice.label {
            Some(label) => row.label(label).show(ui),
            None => row.show(ui),
        };
    }
}

/// Whether the group being shown has given room away: its large buttons are small then.
fn compact(ui: &Ui) -> bool {
    Env::of(ui).get::<GroupLevel>() == GroupLevel::Compact
}

/// `items` as large buttons side by side, or, once the group has given way, as small ones in columns of three.
pub(super) fn large(ui: &mut Ui, items: &[Item]) {
    if !compact(ui) {
        for item in items {
            item.show(ui, Arrangement::Stacked);
        }
        return;
    }
    for column in items.chunks(3) {
        let pitch = if column.len() == 3 { SmallRows::Three } else { SmallRows::Two };
        small_rows(ui, pitch, |ui| column.iter().for_each(|item| item.show(ui, Arrangement::Inline)));
    }
}

/// `items` as small buttons in columns of two: icon and name, or the icon alone once the group has given way.
pub(super) fn small(ui: &mut Ui, items: &[Item]) {
    for column in items.chunks(2) {
        small_rows(ui, SmallRows::Two, |ui| column.iter().for_each(|item| item.show(ui, Arrangement::Inline)));
    }
}

/// `items` as small buttons side by side on one row.
pub(super) fn line(ui: &mut Ui, items: &[Item]) {
    Row::new().gap(Gap::Tight).show(ui, |ui, _| items.iter().for_each(|item| item.show(ui, Arrangement::Inline)));
}
