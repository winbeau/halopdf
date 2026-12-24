//! The layout services the trials check: bodies, measured blocks, the label column, `measure_slot` and
//! `arrange`, with placeholder children that take a given size.

use egui::Ui;

/// Runs `body` in a child `Ui` whose region is `rect`.
pub fn in_region<R>(ui: &mut Ui, rect: egui::Rect, body: impl FnOnce(&mut Ui) -> R) -> R {
    crate::runtime::egui::child::block(ui, Some(rect), egui::Layout::top_down(egui::Align::Min), body).0
}
