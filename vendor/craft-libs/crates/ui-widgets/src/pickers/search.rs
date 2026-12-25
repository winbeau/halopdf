//! The search field at the top of a picker's popup (Select, TreePicker): it takes the key focus once the popup is
//! open, hands the list keys to the popup's list, and starts empty each time the popup opens.

use super::words::PickerWords;
use crate::contract::overlay::Popup;
use crate::contract::{Bind, BodyCx, Component, Cx, PopupHandle, Props as _, Remember as _, Show as _, Sizing, WordSetCx as _};
use crate::runtime::env::Label;
use crate::runtime::focus::{self, FocusTarget};
use crate::text::TextField;
use egui::{Id, Ui};

/// The search text of an open popup, and whether its field has taken the key focus yet.
#[derive(Clone, Default)]
struct Query {
    text: String,
    focused: bool,
}

/// [`show`] with the field named `named` when given, filling the popup's width with `fill`.
pub(super) fn show_named<C: Component>(
    ui: &mut Ui,
    body: &mut BodyCx<'_>,
    popup: PopupHandle,
    cx: &Cx<'_, C>,
    owner: &Label,
    (named, fill): (Option<&Label>, bool),
    list: Id,
) -> String {
    let words = cx.words::<PickerWords>();
    let opening = Popup::opening(popup, cx);
    let typed = body.memory::<Query>();
    if opening {
        *typed = Query::default();
    }
    let label = named.cloned().unwrap_or_else(|| name(&words, owner));
    let field = TextField::search(label, Bind::bound(&mut typed.text)).drives(list);
    let field = if fill { field.sizing(Sizing::FillWidth) } else { field }.show(ui);
    let query = typed.text.clone();
    let taken = &mut body.memory::<Query>().focused;
    if field.response.has_focus() {
        *taken = true;
    } else if !*taken && !opening {
        focus::request(ui.ctx(), FocusTarget::Id(field.response.id));
    }
    query
}

/// The field's accessible name: the picker's own name leads, so the field reads as part of it.
fn name(words: &PickerWords, owner: &Label) -> Label {
    if owner.as_str().is_empty() { words.search.clone() } else { Label::from(format!("{} {}", owner.as_str(), words.search.as_str())) }
}
