//! `FullWindowSide`: a side column of a full-window dialog, with its title row and scrolling body; and `SideFooter`,
//! where the dialog's footer sits among the side columns.

use crate::contract::{FooterPlace, RowAlign, Show as _, ShowContainer as _};
use crate::layout_components::Row;
use egui::Ui;

type LeadingFn<'a> = Box<dyn FnMut(&mut Ui) + 'a>;

/// Where the footer of a [`FullWindowDialog`](crate::dialog::FullWindowDialog) with side columns sits: at the bottom
/// of the side columns' region (Liquify, Select and Mask, Content-Aware Fill, Wide Angle, Vanishing Point) or at its
/// top (Filter Gallery), with an optional leading slot (a Reset icon button) at the reading start of the footer row.
/// The buttons are the dialog's own (`FullWindowDialog::buttons`).
#[must_use = "pass the footer to `FullWindowDialog::side_footer`"]
pub(in crate) struct SideFooter<'a> {
    top: bool,
    leading: Option<LeadingFn<'a>>,
}

impl<'a> SideFooter<'a> {
    /// The footer at the bottom of the side columns, under their content.
    pub(in crate) fn bottom() -> Self {
        SideFooter { top: false, leading: None }
    }

    /// Where the footer region sits.
    pub(crate) fn place(&self) -> FooterPlace {
        if self.top { FooterPlace::EndTop } else { FooterPlace::EndBottom }
    }

    /// Shows the footer row across the footer region: the leading slot at the reading start and `rest` (the dialog's
    /// footer content and buttons) at the end.
    pub(crate) fn show(&mut self, ui: &mut Ui, mut rest: impl FnMut(&mut Ui)) {
        let align = if self.leading.is_some() { RowAlign::SpaceBetween } else { RowAlign::End };
        let leading = &mut self.leading;
        Row::new().fill_width().align(align).show(ui, |ui, _| {
            if let Some(add) = leading.as_mut() {
                add(ui);
            }
            rest(ui);
        });
    }
}

impl Default for SideFooter<'_> {
    fn default() -> Self {
        SideFooter::bottom()
    }
}
