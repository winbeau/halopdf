//! The focus service's fixture: egui widgets for stops, the egui focus, and the events the key and press
//! stages read.

use crate::runtime::egui::{fixture, focus as egui_focus};
use crate::runtime::focus::{self, FocusPolicy};
use crate::runtime::keys;
use crate::runtime::pointer;
use craft_behavior::{DocKey, HitLevel, HitPriority, PartRef, Sense, Shape};
use craft_keymap::Chord;
use egui::{Context, Event, Id, Key, Modifiers, Pos2, Rect, Ui};
use std::sync::Arc;

pub(in crate) use crate::runtime::focus::registration::Group; /*G107*/
pub use crate::runtime::focus::registration::Stop; /*G107*/
pub(in crate) use crate::runtime::keys::Intents;

/// Shows a focusable egui widget of `id`, as a component root's sensing core does, and returns its rect.
pub fn widget(ui: &mut Ui, id: Id) -> Rect {
    fixture::focusable_widget(ui, id)
}

/// The widget egui holds key focus on.
pub fn egui_focused(ctx: &Context) -> Option<Id> {
    egui_focus::focused(ctx)
}

/// Registers a shape of `owner` at `rect` on the layer of `ui` that senses a press as `sense` says, as a
/// component's sensing core does; the next pass's presses resolve over it.
pub(in crate) fn press_shape(ui: &Ui, rect: Rect, sense: Sense, owner: Id) {
    let shape = Shape::new(rect.into(), sense, owner, None, HitPriority::new(HitLevel::Background, 0), 0);
    let layer = fixture::layer_of(ui);
    pointer::record_shapes(ui.ctx(), layer, owner, ui.clip_rect(), [shape]);
    pointer::record_widgets(ui.ctx(), layer, owner, &[owner], sense.contains(Sense::CLICK));
}

/// A primary button press or release at `pos`.
pub(in crate) fn primary_button(pos: Pos2, pressed: bool) -> Event {
    fixture::primary_button(pos, pressed)
}

/// A key release.
pub fn key_release(key: Key, modifiers: Modifiers) -> Event {
    fixture::key_release(key, modifiers)
}

pub use crate::runtime::egui::fixture::AccessActionKind;

/// An AccessKit action request for the node numbered by `target`.
pub fn access_request(kind: AccessActionKind, target: Id) -> Event {
    fixture::access_request(kind, target)
}

/// A globally unique id named by `name`.
pub fn named_id(name: &str) -> Id {
    fixture::named_id(name)
}

/// Registers `stop` in the innermost open scope of the running pass.
pub fn register_stop(ctx: &Context, stop: Stop) {
    focus::register_stop(ctx, stop);
}

/// Registers a roving group of the running pass.
pub(in crate) fn register_group(ctx: &Context, group: Group) {
    focus::register_group(ctx, group);
}

/// Opens the scope `id` for the stops registered until the matching [`pop_scope`].
pub(in crate) fn push_scope(ctx: &Context, id: Id, policy: FocusPolicy, label: Option<Arc<str>>) {
    focus::push_scope(ctx, id, policy, label);
}

/// Closes the innermost open scope.
pub(in crate) fn pop_scope(ctx: &Context) {
    focus::pop_scope(ctx);
}

/// Registers the component that `FocusTarget::Doc(key)` focuses.
pub(in crate) fn register_doc(ctx: &Context, key: DocKey, id: Id) {
    focus::register_doc(ctx, key, id);
}

/// Whether the focus stop is the component `id`.
pub fn is_focused(ctx: &Context, id: Id) -> bool {
    focus::is_focused(ctx, id)
}

/// The text part that commits its draft in this pass because a press moved focus away from it.
pub(in crate) fn commit_now(ctx: &Context) -> Option<Id> {
    focus::commit_now(ctx)
}

/// The intents routed to `id` this pass, with horizontal moves read in the component's direction.
pub fn intents_of(ctx: &Context, id: Option<Id>, rtl: bool) -> Intents {
    keys::intents_of(ctx, id, rtl)
}

/// Writes back what a component left untaken.
pub(in crate) fn settle(ctx: &Context, id: Option<Id>, intents: &Intents) {
    keys::settle(ctx, id, intents);
}

/// Takes an untaken `Submit` for the innermost scope with a default action.
pub(in crate) fn take_submit(ctx: &Context) -> bool {
    keys::take_submit(ctx)
}

/// Whether the claimed chord arrived this pass for `id`, consuming it.
pub fn take_claimed(ctx: &Context, id: Id, chord: Chord) -> bool {
    keys::take_claimed(ctx, id, chord)
}

/// A state-dependent claim of `owner`.
pub(in crate) fn claim(ctx: &Context, owner: Id, chord: Chord) {
    keys::claim(ctx, owner, chord);
}

/// The member whose `Activate` the group `root` reads this pass.
pub(in crate) fn activated_member(ctx: &Context, root: Id) -> Option<Id> {
    keys::activated_member(ctx, root)
}

/// Registers an AccessKit node so a request that targets it reaches `owner`.
pub(in crate) fn register_node(ctx: &Context, node: Id, owner: Id, part: Option<PartRef>, focusable: bool) {
    keys::register_node(ctx, node, owner, part, focusable);
}

/// The stops the running pass registered so far, in order: each stop's component and the roving group it is in.
pub fn pass_stop_groups(ctx: &Context) -> Vec<(Id, Option<Id>)> {
    focus::with(ctx, |state| state.stops.iter().map(|rec| (rec.stop.id, rec.stop.group)).collect())
}
