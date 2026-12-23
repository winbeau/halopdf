//! Microsoft Office style bottom Status Bar with icon-first status cues.
//!
//! Displays compact page navigation (`<` `[page]` `/ total` `>`), page dimensions, icon-based
//! document indicators (unsaved, secured, form count) on the left, and quick navigation panes,
//! view toggles, and zoom controls on the right.

use craft::behavior::IconId;
use craft::behavior::kurbo::Size;
use craft::theme::TypeRole;
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::{IconButton, ToggleButton};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Divider, Icon, Shade, Text};
use craft::ui::runtime::{env::Env, focus};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;

use crate::{HaloPdfApp, RightPanel};

/// Quick side-panel toggles shown in the bottom status bar.
const STATUS_PANELS: &[(RightPanel, &str, &str)] = &[
    (RightPanel::Pages, "files", "Pages"),
    (RightPanel::Bookmarks, "bookmark", "Bookmarks"),
    (RightPanel::Comments, "message-square-text", "Comments"),
    (RightPanel::Layers, "layers", "Layers"),
    (RightPanel::Attachments, "paperclip", "Attachments"),
];

/// The narrowest the page box is, in points: the room of two digits.
const PAGE_FIELD_MIN_WIDTH: f32 = 42.0;

/// Render the bottom status bar inside `AppShell::status`.
pub(super) fn show(app: &mut HaloPdfApp, ui: &mut Ui) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let page_count = doc.info.pages.len();
    let labels: Vec<String> = doc.info.pages.iter().map(|p| p.label.clone()).collect();
    let dirty = app.has_unsaved_work(index);
    let secured = doc.security_summary().is_some();
    let form_fields = doc.form.len();
    let units = app.units;
    let open_panel = app.right();
    let Some(view) = app.views.get_mut(index) else { return };
    let current = view.current();
    let Some(page) = doc.info.pages.get(current) else { return };
    let page_size = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));
    let dims = units.size(f64::from(page.width), f64::from(page.height));
    let shown = if current < page_count { current + 1 } else { page_count };
    let of_tooltip = crate::i18n::fmt(crate::i18n::t("Page {p} of {n}"), &[("p", &shown.to_string()), ("n", &page_count.to_string())]);
    let label = labels.get(current).map_or("", String::as_str);
    let total_text = format!("/ {}", super::page_position(current, page_count, label));
    let mut canvas_view_edit = None;
    let mut panel_choice: Option<Option<RightPanel>> = None;
    let current_canvas = view.canvas_view();
    let field_height = Env::of(ui).tokens.size.control.sm.max(20.0);
    // The page box has the room of the widest number it shows (the page's label or the page count), so that a
    // four-digit page number is not cut off. It is never narrower than it was for a short document.
    let page_field_width = {
        let (body, gap) = {
            let env = Env::of(ui);
            (env.tokens.typography.body.size, env.tokens.space.gap.item)
        };
        let count = page_count.to_string();
        let widest = if label.chars().count() > count.chars().count() { label.to_owned() } else { count };
        let text = ui.fonts_mut(|fonts| fonts.layout_no_wrap(widest, egui::FontId::proportional(body), egui::Color32::PLACEHOLDER).size().x);
        (text + 2.0 * gap).max(PAGE_FIELD_MIN_WIDTH)
    };

    Bar::new(tl!("Status"), BarKind::Status)
        .trailing(|ui, _| {
            for &(panel, icon, title) in STATUS_PANELS {
                let active = open_panel == Some(panel);
                let toggle = ToggleButton::new(tl!(title), Bind::given(active)).icon(IconId::new(icon)).icon_only().show(ui);
                if let Some(&want_open) = toggle.events.committed() {
                    panel_choice = Some(want_open.then_some(panel));
                }
            }
            Divider::vertical().show(ui);
            ToggleButton::command("view.read_mode").label(tl!("Read mode")).icon(IconId::new("book-open")).icon_only().show(ui);
            ToggleButton::command("view.layout.single").label(tl!("Single page")).icon(IconId::new("file-text")).icon_only().show(ui);
            ToggleButton::command("view.layout.two_up").label(tl!("Two-page view")).icon(IconId::new("columns-2")).icon_only().show(ui);
            ToggleButton::command("view.full_screen").label(tl!("Maximize")).icon(IconId::new("maximize")).icon_only().show(ui);
            Divider::vertical().show(ui);
            IconButton::command(IconId::new("zoom_out"), "view.zoom.out").label(tl!("Zoom out")).show(ui);
            let (zoom_rect, _) = ui.allocate_exact_size(egui::vec2(78.0, field_height), egui::Sense::hover());
            let field =
                ZoomField::new(tl!("Zoom"), current_canvas, page_size).scale(ZoomScale::Points).tab_moves().stepper(true).show_at(ui, zoom_rect);
            if let Some(edited) = field.view.committed() {
                canvas_view_edit = Some(*edited);
            }
            IconButton::command(IconId::new("zoom_in"), "view.zoom.in").label(tl!("Zoom in")).show(ui);
            IconButton::command(IconId::new("maximize_2"), "view.fit_toggle").label(crate::commands::control_label("view.fit_toggle")).show(ui);
        })
        .show(ui, |ui, _| {
            IconButton::command(IconId::new("chevron_up"), "view.previous_page").label(crate::commands::control_label("view.previous_page")).show(ui);
            let reselect = std::mem::take(&mut view.page_input_reselect);
            let input_id = view.page_input_id();
            // On the row's line, as the buttons beside it: a plain allocation this early in the row sits at its top.
            let field_rect = craft::ui::layout::place_in_flow(ui, egui::vec2(page_field_width, field_height));
            let edit = TextField::new(tl!("Current page"), Bind::bound(&mut view.page_input))
                .id(input_id)
                .centred()
                .select_on_focus()
                .select_all(reselect)
                .submits()
                .show_at(ui, field_rect);
            if !edit.events.is_empty() {
                view.page_input_draft = true;
            }
            if edit.submitted {
                let typed = view.page_input.clone();
                view.go_to_typed(&typed, &labels);
                view.page_input_draft = false;
            }
            if edit.escaped {
                view.page_input_draft = false;
            }
            if !(view.page_input_draft && focus::is_focused(ui.ctx(), edit.response.id)) {
                view.page_input_draft = false;
                view.page_input = view.current_page_label(labels.get(view.current()).map(String::as_str));
            }
            Text::new(total_text.clone()).role(TypeRole::Caption).shade(Shade::Muted).tooltip(of_tooltip.clone()).show(ui);
            IconButton::command(IconId::new("chevron_down"), "view.next_page").label(crate::commands::control_label("view.next_page")).show(ui);
            Divider::vertical().show(ui);
            Text::new(dims.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
            if dirty {
                Divider::vertical().show(ui);
                IconButton::command(IconId::new("save"), "file.save").label(tl!("Unsaved changes")).show(ui);
            }
            if secured {
                Divider::vertical().show(ui);
                Icon::new(IconId::new("lock").into()).label(tl!("Security")).show(ui);
            }
            if form_fields > 0 {
                Divider::vertical().show(ui);
                Icon::new(IconId::new("text-cursor-input").into()).label(tl!("Form fields")).show(ui);
                Text::new(form_fields.to_string()).role(TypeRole::Caption).shade(Shade::Muted).tooltip(tl!("Form fields")).show(ui);
            }
        });

    if let Some(edited) = canvas_view_edit {
        view.apply_canvas_view(&edited);
    }
    if let Some(choice) = panel_choice {
        app.choose_right_panel(choice);
    }
}
