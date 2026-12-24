//! `PathSetting`: a path setting of Preferences, typed or picked through the host's file service, kept in the draft.

use super::SettingsDraft;
use crate::runtime::env::Label;
use craft_host::PickRequest;

/// A path setting for a custom row or page of Preferences ([`CustomSettings`](super::CustomSettings)): the label, then a
/// text field with the path and a Browse… button, over the draft value at `key`. A part of the key may name a list
/// entry (`performance.scratchDisks[1].path`), so each entry of a list setting gets its own row. A typed path is
/// written into the draft when it is committed (Enter or focus loss); Browse asks the host's file service for
/// `request` ([`PathRow::pick`]) and the answer is written into the draft on the pass it arrives. Only `key` changes,
/// so Apply writes just that setting. Tab order: the field, then Browse.
#[must_use = "show the setting with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct PathSetting<'a> {
    label: Label,
    key: &'a str,
    draft: &'a mut SettingsDraft,
    request: PickRequest,
    /// Shown in the empty field.
    #[prop(into)]
    placeholder: Option<Label>,
}
