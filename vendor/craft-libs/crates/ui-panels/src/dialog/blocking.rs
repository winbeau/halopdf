//! `BlockingOverlay` (16.5): a modal layer with no title, for work the window must not interrupt.

use super::frame::{self, DialogOutput};
use crate::contract::{
    Bind, BindMut, BodyCx, Common, Component, Container, ContainerProps, Cx, Pointer as _, Props as _, Role, Show as _, ShowContainer as _,
};
use crate::display::{Spinner, Text};
use crate::layout_components::Row;
use crate::runtime::env::Label;
use crate::runtime::overlay::CloseReason;
use crate::sections::{DialogRole, FooterButton};
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::{CursorIcon, CursorPriority, Metrics, Sense};
use egui::Ui;

/// The style of a blocking overlay: the card's surface and padding come from the container.
#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct BlockingOverlayStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// A modal layer that takes the window's input while it is shown, with the wait cursor. Its label is the accessible
/// name. Without a card the layer has no look at all; with one, the body sits on the dialog surface, centred.
///
/// - Progress: [`message`](BlockingOverlay::message) shows a spinner and the message over the body, on the card.
/// - Open state: bound with [`opened`](BlockingOverlay::opened), else a session slot that starts open. Show it
///   every pass the work lasts, or bind the state to the work.
/// - Cancel: Escape closes it when [`cancellable`](BlockingOverlay::cancellable) says so, and a footer button
///   named by [`cancel`](BlockingOverlay::cancel) closes it as `CloseReason::Requested`; the open state then reads
///   `false`. A Cancel button also shows the card and lets Escape close it.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(container)]
pub struct BlockingOverlay<'a> {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The cursor while the overlay is shown, over the whole window.
    #[prop]
    cursor: CursorIcon,
    cancel: Option<Label>,
    message: Option<Label>,
    closed: Option<CloseReason>,
    picked: Option<usize>,
}

impl Component for BlockingOverlay<'_> {
    const ROLE: Role = Role::DIALOG;
    const PARTS: bool = false;
    const STOPS: bool = false;
    type Style = BlockingOverlayStyle;
    type Output = DialogOutput;

    fn style(_: &StyleCx<'_>, _: BlockingOverlayStyleKey) -> BlockingOverlayStyle {
        BlockingOverlayStyle::default()
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        // The overlay blocks every window it covers, so its cursor holds wherever the pointer is: it outranks the
        // hover cursors of what lies below.
        cx.cursor(self.cursor, CursorPriority::Part);
    }

    fn finish(self, cx: Cx<'_, Self>) -> DialogOutput {
        DialogOutput { response: cx.response.clone(), closed: self.closed, picked: self.picked }
    }
}

impl Container for BlockingOverlay<'_> {
    fn open(&mut self) -> Option<BindMut<'_, bool>> {
        self.open.as_mut().map(Bind::reborrow)
    }

    /// The spinner and the message.
    fn header(&mut self, ui: &mut Ui, _: &mut BodyCx<'_>) {
        let Some(message) = self.message.clone() else { return };
        Row::new().show(ui, |ui, _| {
            Spinner::new().show(ui);
            Text::new(message.clone()).show(ui);
        });
    }

    fn footer(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        let buttons: Vec<FooterButton> = self.cancel.iter().map(|label| FooterButton::new(label.clone(), DialogRole::Cancel)).collect();
        frame::footer(
            ui,
            cx,
            &mut None,
            &buttons,
            false,
            frame::FooterHost { picked: &mut self.picked, guard: &mut None, on_pick: &mut None, settle: &mut None },
        );
    }

    fn closed(&mut self, why: CloseReason) {
        self.closed.get_or_insert(why);
    }
}
