//! The focus service's fixture: egui widgets for stops, the egui focus, and the events the key and press
//! stages read.

use crate::runtime::egui::fixture;
use crate::runtime::focus::{self};
use crate::runtime::keys;
use craft_behavior::PartRef;
use craft_keymap::Chord;
use egui::{Context, Event, Id, Rect, Ui};

pub(in crate) use crate::runtime::focus::registration::Group; /*G121*/
pub(in crate) use crate::runtime::focus::registration::Stop; /*G121*/
pub(in crate) use crate::runtime::keys::Intents;

/// Shows a focusable egui widget of `id`, as a component root's sensing core does, and returns its rect.
pub(in crate) fn widget(ui: &mut Ui, id: Id) -> Rect {
    fixture::focusable_widget(ui, id)
}


/// An AccessKit `SetValue` request of `value` for the node of `target`.
pub(in crate) fn set_value(target: Id, value: f64) -> Event {
    fixture::access_set_value(target, value)
}

/// Whether the focus stop is the component `id`.
pub(in crate) fn is_focused(ctx: &Context, id: Id) -> bool {
    focus::is_focused(ctx, id)
}

/// `is_focused` with focus visible.
pub(in crate) fn focus_visible(ctx: &Context, id: Id) -> bool {
    focus::focus_visible(ctx, id)
}

/// The part of `id` that is the focus stop, when one is.
pub(in crate) fn active_part(ctx: &Context, id: Id) -> Option<PartRef> {
    focus::active_part(ctx, id)
}

/// The component the last focus request or Tab move asked the enclosing scroll owner to reveal.
pub(in crate) fn take_reveal(ctx: &Context) -> Option<(Id, Option<PartRef>)> {
    focus::take_reveal(ctx)
}

/// The intents routed to `id` this pass, with horizontal moves read in the component's direction.
pub fn intents_of(ctx: &Context, id: Option<Id>, rtl: bool) -> Intents {
    keys::intents_of(ctx, id, rtl)
}

/// Writes back what a component left untaken.
pub fn settle(ctx: &Context, id: Option<Id>, intents: &Intents) {
    keys::settle(ctx, id, intents);
}

/// Takes an untaken `Submit` for the innermost scope with a default action.
pub fn take_submit(ctx: &Context) -> bool {
    keys::take_submit(ctx)
}

/// Whether the claimed chord arrived this pass for `id`, consuming it.
pub fn take_claimed(ctx: &Context, id: Id, chord: Chord) -> bool {
    keys::take_claimed(ctx, id, chord)
}

/// A state-dependent claim of `owner`.
pub fn claim(ctx: &Context, owner: Id, chord: Chord) {
    keys::claim(ctx, owner, chord);
}

/// The member whose `Activate` the group `root` reads this pass.
pub(in crate) fn activated_member(ctx: &Context, root: Id) -> Option<Id> {
    keys::activated_member(ctx, root)
}

