//! `FullWindowDialog` (16.5): a dialog over the whole window, on the panel surface, with the dialog focus trap.

use super::full_window_parts::SideFooter;
use crate::canvas::ViewCommands;
use crate::contract::{
    Bind, BindMut, BodyCx, Common, Component, Container, ContainerProps, Cx, EndRegion, FooterPlace, FooterRegion, Mount, Overlay, Pad, Props as _,
    Role,
};
use crate::dialog::frame::{self, DialogOutput, FOOTER, FooterFn, FooterHooks};
use crate::edit::outer::{self, OuterEnd};
use crate::runtime::commands::{self, CommandSet as _};
use crate::runtime::focus::{EnterRule, FocusPolicy};
use crate::runtime::overlay::CloseReason;
use crate::runtime::windows::WindowSpec;
use crate::sections::FooterButton;
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::{Metrics, Sense};
use egui::Ui;

/// The style of a full-window dialog: the surface comes from the container.
#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub(in crate) struct FullWindowDialogStyle {
    #[style(metrics)]
    metrics: Metrics,
}

type GuardFn<'a> = Box<dyn FnMut(&FooterButton, &mut BodyCx<'_>) -> bool + 'a>;

type OnPickFn<'a> = Box<dyn FnMut(&FooterButton, &mut BodyCx<'_>) + 'a>;

type SettleFn<'a> = Box<dyn FnMut(&mut BodyCx<'_>, &mut [FooterButton]) + 'a>;

/// A dialog that fills the window: a title row, a body that takes the room between the header and the footer, and an
/// optional footer. The areas the body shows inside it are panels at rects.
///
/// - Side columns: [`sides`](FullWindowDialog::sides) fills a region at the end edge, as high as the dialog under the
///   title row and as wide as its content; the body (the canvas) takes the rest of the width. With side columns the
///   footer sits among them, at their bottom unless [`side_footer`](FullWindowDialog::side_footer) says otherwise.
/// - Buttons: the dialog's own, wherever the footer sits: Cancel and Escape close it as `CloseReason::Requested`,
///   Enter activates the first enabled `Accept` button while the dialog's Enter rule is `EnterRule::Submit`, and
///   `close_guard` and `settle_buttons` see every pick.
/// - Open state: bound with [`opened`](FullWindowDialog::opened), else a session slot that starts open.
/// - Hosting: a workspace the app's `DialogHost` owns implements [`FullWindowWorkspace`] and opens as a
///   [`HostedWorkspace`], which binds the open state to its own field.
/// - View commands: the dialog is an instance of the [`ViewCommands`] scope, so the zoom chords act on the view the
///   dialog's zoom bar is bound to, not on a canvas behind it.
/// - Focus: the dialog trap, with nothing focused at first unless [`initial_focus`](FullWindowDialog::initial_focus)
///   says otherwise.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(container)]
pub(in crate) struct FullWindowDialog<'a> {
    #[common]
    common: Common,
    #[container(surface, live, end, position, collection_body)]
    props: ContainerProps,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    footer: Option<FooterFn<'a>>,
    /// Lets the host act on a picked button and refuse its close: `allows` gets every picked button but `Cancel`
    /// and the dialog's body context, so a host reads and writes its kept state, and returns whether a button that
    /// closes the dialog may. On `false` the dialog stays open, with `DialogOutput::picked` still
    /// reporting the pick; the host shows why. A button marked `stays_open` never closes, whatever it returns.
    #[prop(boxed = "FnMut(&FooterButton, &mut BodyCx<'_>) -> bool + 'a", name = "close_guard")]
    guard: Option<GuardFn<'a>>,
    /// Sets the buttons' state each pass; see `Dialog::settle_buttons`.
    #[prop(boxed = "FnMut(&mut BodyCx<'_>, &mut [FooterButton]) + 'a", name = "settle_buttons")]
    settle: Option<SettleFn<'a>>,
    /// Acts on a picked footer button in the footer step, before the close is decided: `act` gets the button and the
    /// dialog's body context. `ResetFooter::install` sets it.
    #[prop(boxed = "FnMut(&FooterButton, &mut BodyCx<'_>) + 'a", name = "on_pick")]
    on_pick: Option<OnPickFn<'a>>,
    buttons: Vec<FooterButton>,
    sides: Option<SidesFn<'a>>,
    side_footer: SideFooter<'a>,
    /// Whether the title row has a close action.
    #[prop]
    closable: bool,
    closed: Option<CloseReason>,
    picked: Option<usize>,
    /// The body ran in this pass: the header region marks it.
    body_shown: bool,
}

impl<'a> FullWindowDialog<'a> {
    /// Shows the dialog in its own OS window described by `spec`, resizable, opening at the saved placement; where
    /// viewports are unavailable it fills the main window. The dialog's focus policy moves into the fallback overlay.
    #[must_use]
    pub(in crate) fn own_window(mut self, spec: WindowSpec) -> Self {
        // A viewport mount takes its scope from the fallback overlay and holds `props.focus` at none.
        let focus = std::mem::replace(self.focus_mut(), FocusPolicy::NONE);
        self.props.mount = Mount::viewport_with(Overlay::full_window(focus), spec);
        self
    }

    /// Who gets Enter: the dialog's submit, or the body.
    #[must_use]
    pub(in crate) fn enter(mut self, rule: EnterRule) -> Self {
        let focus = self.focus_mut();
        *focus = FocusPolicy { enter: rule, ..*focus };
        self
    }

    /// The dialog's focus policy, wherever its mount keeps it: the fallback overlay's in its own window, else the
    /// container's. Every builder and the footer go through it, so the order of `own_window` and the others does not
    /// matter.
    fn focus_mut(&mut self) -> &mut FocusPolicy {
        match &mut self.props.mount {
            Mount::Viewport { fallback, .. } => &mut fallback.focus,
            _ => &mut self.props.focus,
        }
    }

    /// The dialog buttons in the footer, in the platform's order for their roles. A click closes the dialog: `Cancel`
    /// as `CloseReason::Requested`, every other role as `CloseReason::Activated` unless the button `stays_open`;
    /// `DialogOutput::picked` says which.
    #[must_use]
    pub fn buttons(mut self, buttons: impl IntoIterator<Item = FooterButton>) -> Self {
        let region = self.footer_region();
        self.props = self.props.footer(region);
        self.buttons = buttons.into_iter().collect();
        self
    }

    /// The side columns: `content` fills the region at the end edge, as high as the dialog under the title row and
    /// as wide as what it shows, before the body takes the rest of the width. It shows the columns
    /// ([`FullWindowSide`](crate::dialog::FullWindowSide)) side by side in reading order, and the dialog's footer
    /// sits among them.
    #[must_use]
    pub fn sides(mut self, content: impl FnMut(&mut Ui, &mut BodyCx<'_>) + 'a) -> Self {
        self.props = self.props.end(EndRegion::new().full_height(true).rule(true));
        self.sides = Some(Box::new(content));
        self.place_footer()
    }

    /// The footer region: among the side columns when there are any, else across the dialog's foot.
    fn footer_region(&self) -> FooterRegion {
        FOOTER.inset(Pad::Regular).place(if self.sides.is_some() { self.side_footer.place() } else { FooterPlace::Across })
    }

    fn place_footer(mut self) -> Self {
        if self.props.footer.is_some() {
            let region = self.footer_region();
            self.props = self.props.footer(region);
        }
        self
    }
}

/// Fills the side columns' region.
type SidesFn<'a> = Box<dyn FnMut(&mut Ui, &mut BodyCx<'_>) + 'a>;

impl Component for FullWindowDialog<'_> {
    const ROLE: Role = Role::DIALOG;
    const PARTS: bool = false;
    const STOPS: bool = false;
    type Style = FullWindowDialogStyle;
    type Output = DialogOutput;

    fn style(_: &StyleCx<'_>, _: FullWindowDialogStyleKey) -> FullWindowDialogStyle {
        FullWindowDialogStyle::default()
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn finish(self, mut cx: Cx<'_, Self>) -> DialogOutput {
        let output = DialogOutput { response: cx.response.clone(), closed: self.closed, picked: self.picked };
        if self.props.outer_edit {
            // The dialog's answer decides the end: an OK commits, every other close cancels.
            let end = output.result(|| OuterEnd::Commit).map(|answer| answer.ok().unwrap_or(OuterEnd::Cancel));
            let core = &mut cx.core;
            outer::settle(&core.ctx, core.memory, core.id, self.body_shown, end);
        }
        output
    }
}

impl Container for FullWindowDialog<'_> {
    fn open(&mut self) -> Option<BindMut<'_, bool>> {
        self.open.as_mut().map(Bind::reborrow)
    }

    fn header(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        self.body_shown = true;
        if let Some(scope) = self.props.command_scope.filter(|scope| *scope != ViewCommands::SCOPE) {
            commands::declare_child(ui.ctx(), scope, ViewCommands::SCOPE);
        }
        if self.props.outer_edit {
            outer::keep(ui.ctx(), cx);
        }
        frame::header(ui, cx, frame::close_action(self.closable), None, None);
    }

    fn end(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        if let Some(sides) = self.sides.as_mut() {
            sides(ui, cx);
        }
    }

    fn footer(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        let enter = self.focus_mut().enter == EnterRule::Submit;
        let (content, buttons) = (&mut self.footer, &self.buttons);
        let (picked, guard, on_pick, settle) = (&mut self.picked, &mut self.guard, &mut self.on_pick, &mut self.settle);
        if self.sides.is_some() {
            self.side_footer.show(ui, |ui| {
                let host = frame::FooterHost { picked: &mut *picked, guard: &mut *guard, on_pick: &mut *on_pick, settle: &mut *settle };
                frame::footer(ui, cx, content, buttons, enter, host);
            });
        } else {
            frame::footer(ui, cx, content, buttons, enter, frame::FooterHost { picked, guard, on_pick, settle });
        }
    }

    fn closed(&mut self, why: CloseReason) {
        self.closed.get_or_insert(why);
    }
}

impl<'a> FooterHooks<'a> for FullWindowDialog<'a> {
    fn buttons(self, buttons: impl IntoIterator<Item = FooterButton>) -> Self {
        FullWindowDialog::buttons(self, buttons)
    }

    fn settle_buttons<T: FnMut(&mut BodyCx<'_>, &mut [FooterButton]) + 'a>(self, settle: T) -> Self {
        FullWindowDialog::settle_buttons(self, settle)
    }

    fn on_pick<T: FnMut(&FooterButton, &mut BodyCx<'_>) + 'a>(self, act: T) -> Self {
        FullWindowDialog::on_pick(self, act)
    }

    fn close_guard<T: FnMut(&FooterButton, &mut BodyCx<'_>) -> bool + 'a>(self, allows: T) -> Self {
        FullWindowDialog::close_guard(self, allows)
    }
}
