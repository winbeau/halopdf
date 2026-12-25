//! The status bar, as Word for Mac's: what the document is on the left (the page, which is where another is typed, its words,
//! the size of the page and what stands out about the file), and how it is shown on the right (the views and the zoom).

use std::cell::Cell;

use egui::Ui;
use halopdf_behavior::IconId;
use halopdf_behavior::kurbo::Size;
use halopdf_behavior::{EditEvent, canvas::zoom};
use halopdf_render::DocInfo;
use halopdf_theme::{TypeRole, Variant};
use halopdf_ui::bars::{Bar, BarKind};
use halopdf_ui::buttons::{Button, IconButton, ToggleButton};
use halopdf_ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use halopdf_ui::display::{Divider, Shade, Text};
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::runtime::env::Env;
use halopdf_ui::runtime::focus::{self, FocusTarget};
use halopdf_ui::text::TextField;
use halopdf_ui::value_drag::{Slider, SliderScale};

use crate::units::Unit;
use crate::{DocView, HaloPdfApp, RightPanel};

mod count;
mod zoom_dialog;

pub(crate) use count::StatusFacts;

/// The slider's ends, in percent of the page's real size: that is in its middle.
const ZOOM_ENDS: (f64, f64) = (10.0, 1000.0);
/// Below this width of the bar the size of the page gives way, and below the next one the words do too.
const ROOM_FOR_SIZE: f32 = 860.0;
const ROOM_FOR_WORDS: f32 = 700.0;

/// The ways to show the pages, with their buttons' names and icons.
const VIEWS: [(&str, &str, &str); 4] = [
    ("view.read_mode", "Read mode", "fluent-book-open"),
    ("view.layout.single", "Single page", "fluent-document-one-page"),
    ("view.layout.two_up", "Two-page view", "fluent-document-one-page-multiple"),
    ("view.full_screen", "Full screen", "fluent-full-screen-maximize"),
];

/// What a click in the bar asks for.
enum Asked {
    Run(&'static str),
    Security,
    Signatures,
    Repairs,
    Zoom,
}

/// A page's size in `unit`, as the user reads it: "210 × 297 mm".
fn page_size(unit: Unit, width: f32, height: f32) -> String {
    let number = |points: f32| {
        let text = format!("{:.*}", unit.decimals(), f64::from(points) * unit.per_point());
        if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
    };
    let template = match unit {
        Unit::Millimetres => tl!("{w} × {h} mm"),
        Unit::Centimetres => tl!("{w} × {h} cm"),
        Unit::Inches => tl!("{w} × {h} in"),
        Unit::Points => tl!("{w} × {h} pt"),
    };
    crate::i18n::fmt(template, &[("w", &number(width)), ("h", &number(height))])
}

/// What is written before and after the page's number: its label stands in the text itself, where another is typed.
fn page_words(current: usize, count: usize, label: &str) -> (String, String) {
    let (shown, count) = (current.saturating_add(1).min(count).to_string(), count.to_string());
    let template = if label.is_empty() || label == shown { tl!("Page {p} of {n}") } else { tl!("Page {p} ({i} of {n})") };
    let (before, after) = template.split_once("{p}").unwrap_or((template, ""));
    let fill = |part: &str| crate::i18n::fmt(part, &[("i", &shown), ("n", &count)]);
    (fill(before), fill(after))
}

/// Shows the status bar inside `AppShell::status`.
pub(super) fn show(app: &mut HaloPdfApp, ui: &mut Ui) {
    zoom_dialog::take(app);
    let Some((index, id)) = app.active_ids() else { return };
    let words = count::words(app, ui.ctx());
    let repaired = count::repaired(app);
    let Some(doc) = app.session.get(id) else { return };
    let (secured, signed, marks) = (doc.security_summary().is_some(), doc.is_signed(), doc.redaction_marks());
    let units = app.units;
    let pane = app.right().is_some();
    let Some(view) = app.views.get_mut(index) else { return };
    let current = view.current();
    let Some(page) = doc.info.pages.get(current) else { return };
    let paper = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));
    let size = page_size(units, page.width, page.height);
    let (before, after) = page_words(current, doc.info.pages.len(), &page.label);
    let shown = view.canvas_view();
    let percent = shown.as_ref().map(|shown| zoom::device(shown, 1.0) * 100.0);
    let room = ui.available_width();
    let (asked, mut zoomed) = (Cell::new(None), None);

    let status = |ui: &mut Ui, label: String, icon: &'static str, tip: String| {
        let button = Button::new(label).icon(IconSpec::svg(IconId::new(icon)));
        button.variant(Variant::GHOST).tooltip(tip).show(ui).clicked()
    };
    Bar::new(tl!("Status"), BarKind::Status)
        .trailing(|ui, _| {
            let toggle = ToggleButton::new(tl!("Navigation pane"), Bind::given(pane)).icon(IconId::new("fluent-panel-left")).icon_only().show(ui);
            if toggle.events.committed().is_some() {
                asked.set(Some(Asked::Run("view.side_panel")));
            }
            Divider::vertical().show(ui);
            for (command, name, icon) in VIEWS {
                ToggleButton::command(command).label(tl!(name)).icon(IconId::new(icon)).icon_only().show(ui);
            }
            Divider::vertical().show(ui);
            IconButton::command(IconId::new("minus"), "view.zoom.out").label(tl!("Zoom out")).show(ui);
            if let (Some(mut at), Some(shown)) = (percent, shown) {
                at = at.clamp(ZOOM_ENDS.0, ZOOM_ENDS.1);
                let slider = Slider::new(Bind::bound(&mut at), ZOOM_ENDS.0..=ZOOM_ENDS.1)
                    .scale(SliderScale::Log)
                    .fill(false)
                    .short(true)
                    .label(tl!("Zoom"))
                    .value_text(percent_text(percent))
                    .show(ui);
                let at = slider.events.iter().filter_map(EditEvent::value).next_back();
                zoomed = at.map(|at| zoom::with_device(&shown, near_whole(*at) / 100.0, paper, 1.0));
            }
            IconButton::command(IconId::new("plus"), "view.zoom.in").label(tl!("Zoom in")).show(ui);
            let button = Button::new(percent_text(percent)).variant(Variant::GHOST).room_for("6400%");
            if button.tooltip(tl!("Zoom…")).show(ui).clicked() {
                asked.set(Some(Asked::Zoom));
            }
        })
        .show(ui, |ui, _| {
            page_part(ui, view, &before, &after, &doc.info);
            if let Some(words) = words.as_ref().filter(|_| room > ROOM_FOR_WORDS) {
                let button = Button::new(words.clone()).variant(Variant::GHOST);
                if button.tooltip(tl!("Word count")).show(ui).clicked() {
                    asked.set(Some(Asked::Run("file.word_count")));
                }
            }
            if room > ROOM_FOR_SIZE {
                Text::new(size.clone()).role(TypeRole::Label).shade(Shade::Muted).tooltip(tl!("Page size")).show(ui);
            }
            if marks > 0 {
                // What is only marked is still in the file.
                let label = crate::i18n::trn(crate::i18n::current(), marks as u64, "{n} area to redact", "{n} areas to redact");
                let tip = tl!("What is marked is still in the file. Applies the marks, after asking.");
                if status(ui, label, "own-redact", tip.into()) {
                    asked.set(Some(Asked::Run("redact.apply")));
                }
            }
            if secured && status(ui, tl!("Protected").into(), "fluent-lock-closed", tl!("Shows what the document's security allows.").into()) {
                asked.set(Some(Asked::Security));
            }
            if signed && status(ui, tl!("Signed").into(), "fluent-signature", tl!("Shows the signatures and whether they are valid.").into()) {
                asked.set(Some(Asked::Signatures));
            }
            let why = tl!("The file was damaged and was repaired while it opened. Shows what was repaired.");
            if repaired && status(ui, tl!("Repaired").into(), "fluent-info", why.into()) {
                asked.set(Some(Asked::Repairs));
            }
        });

    if let Some(zoomed) = zoomed {
        view.apply_canvas_view(&zoomed);
    }
    let ctx = ui.ctx().clone();
    match asked.take() {
        Some(Asked::Run(command)) => app.run_command(&ctx, command),
        Some(Asked::Security) => app.open_properties(&ctx, crate::PropsTab::Security),
        Some(Asked::Repairs) => app.open_properties(&ctx, crate::PropsTab::Advanced),
        Some(Asked::Signatures) => app.choose_right_panel(Some(RightPanel::Signatures)),
        Some(Asked::Zoom) => zoom_dialog::open(app, &ctx),
        None => {}
    }
}

/// The zoom as the slider gives it, in whole percents, and the page's real size where it is close to it.
fn near_whole(percent: f64) -> f64 {
    if (96.0..=104.0).contains(&percent) { 100.0 } else { percent.round() }
}

fn percent_text(percent: Option<f64>) -> String {
    percent.map_or_else(String::new, |percent| format!("{percent:.0}%"))
}

/// "Page 3 of 12", whose 3 is a field: a click anywhere in it selects the number for another, and Enter goes there.
fn page_part(ui: &mut Ui, view: &mut DocView, before: &str, after: &str, info: &DocInfo) {
    let id = view.page_input_id();
    let reselect = std::mem::take(&mut view.page_input_reselect);
    let (size, line, gap, height) = {
        let tokens = &Env::of(ui).tokens;
        (tokens.typography.body.size, tokens.typography.body.line_height, tokens.space.gap.item, tokens.size.control.sm.max(20.0))
    };
    let wide = |text: &str| {
        let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), egui::Color32::PLACEHOLDER));
        galley.size().x.ceil()
    };
    let (before, after) = (before.trim(), after.trim());
    // The field is as wide as the number in it, so that the three read as one line, which never breaks.
    let widths = [wide(before) + 1.0, wide(&view.page_input).max(gap) + gap, wide(after) + 1.0];
    let whole = halopdf_ui::layout::place_in_flow(ui, egui::vec2(widths.iter().sum(), height));
    let from_right = ui.layout().prefer_right_to_left();
    let part = |at: usize, height: f32| {
        let before: f32 = if from_right { widths[at + 1..].iter().sum() } else { widths[..at].iter().sum() };
        let left = whole.left() + before;
        egui::Rect::from_center_size(egui::pos2(left + widths[at] / 2.0, whole.center().y), egui::vec2(widths[at], height))
    };
    let mut pressed = false;
    for (at, text) in [(0, before), (2, after)].into_iter().filter(|(_, text)| !text.is_empty()) {
        Text::new(text.to_owned()).show_at(ui, part(at, line));
        pressed |= ui.interact(part(at, height), id.with(at), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::Text).clicked();
    }
    let edit = TextField::new(tl!("Current page"), Bind::bound(&mut view.page_input))
        .id(id)
        .centred()
        .bare()
        .select_on_focus()
        .select_all(reselect)
        .submits()
        .tooltip(tl!("Type the page to go to"))
        .show_at(ui, part(1, height));
    if !edit.events.is_empty() {
        view.page_input_draft = true;
    }
    if edit.submitted {
        let typed = view.page_input.clone();
        let labels: Vec<String> = info.pages.iter().map(|p| p.label.clone()).collect();
        view.go_to_typed(&typed, &labels);
        view.page_input_draft = false;
    }
    if edit.escaped {
        view.page_input_draft = false;
    }
    // Moving through the document changes the number, never a number being typed.
    if !(view.page_input_draft && focus::is_focused(ui.ctx(), edit.response.id)) {
        view.page_input_draft = false;
        view.page_input = view.current_page_label(info.pages.get(view.current()).map(|p| p.label.as_str()));
    }
    if pressed {
        focus::request(ui.ctx(), FocusTarget::Id(id));
        view.page_input_reselect = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_said_with_its_label_and_its_place() {
        let shown = |current, count, label: &str| {
            let (before, after) = page_words(current, count, label);
            format!("{before}<{label}>{after}")
        };
        assert_eq!(shown(2, 12, "3"), "Page <3> of 12");
        assert_eq!(shown(2, 12, ""), "Page <> of 12");
        assert_eq!(shown(2, 180, "iii"), "Page <iii> (3 of 180)");
        assert_eq!(shown(usize::MAX, 3, "3"), "Page <3> of 3");
    }

    #[test]
    fn a_size_is_in_the_chosen_unit_without_needless_zeros() {
        assert_eq!(page_size(Unit::Millimetres, 595.276, 841.89), "210 × 297 mm");
        assert_eq!(page_size(Unit::Inches, 612.0, 792.0), "8.5 × 11 in");
        assert_eq!(page_size(Unit::Centimetres, 595.276, 841.89), "21 × 29.7 cm");
        assert_eq!(page_size(Unit::Points, 100.0, 200.5), "100 × 200.5 pt");
    }

    #[test]
    fn the_slider_stops_at_the_real_size() {
        assert_eq!((near_whole(97.3), near_whole(103.9), near_whole(142.6)), (100.0, 100.0, 143.0));
    }
}
