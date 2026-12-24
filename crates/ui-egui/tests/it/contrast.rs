//! The text of the window stands out from what is behind it: at least 4.5 to 1, as WCAG 2.1 asks of small text (1.4.3). What
//! is switched off is dimmed on purpose and left out, as it is there.

use std::collections::HashMap;

use egui::accesskit::Role;
use egui::{Color32, Rect, Shape};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;

type App = Harness<'static, HaloPdfApp>;

fn harness(theme: &'static str) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.set_option(&egui::Context::default(), "theme", theme).unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, crate::support::fixtures::numbered_pages(3)).unwrap();
        app
    });
    h.run_steps(6);
    h
}

/// How light `color` is, from 0 to 1 (WCAG's relative luminance).
fn luminance(color: Color32) -> f32 {
    let [r, g, b] = [color.r(), color.g(), color.b()].map(|v| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The texts painted in this frame, with their colour and place.
fn texts(shape: &Shape, clip: Rect, out: &mut Vec<(String, Color32, Rect)>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, clip, out)),
        Shape::Text(text) => {
            let color = text.override_text_color.or_else(|| text.galley.job.sections.first().map(|section| section.format.color));
            let color = color.map(|color| if color == Color32::PLACEHOLDER { text.fallback_color } else { color });
            let rect = text.visual_bounding_rect().intersect(clip);
            if let Some(color) = color.filter(|_| rect.is_positive() && !text.galley.text().trim().is_empty()) {
                out.push((text.galley.text().to_owned(), color.gamma_multiply(text.opacity_factor), rect));
            }
        }
        _ => {}
    }
}

/// The texts that don't stand out from the colour most of their place has; with a dialog open those in it, as the window
/// under it is dimmed.
fn faint(h: &mut App, place: &str) -> Vec<String> {
    let mut painted = Vec::new();
    for shape in &h.output().shapes {
        texts(&shape.shape, shape.clip_rect, &mut painted);
    }
    let dialog = h.query_all_by(|n| matches!(n.role(), Role::Dialog | Role::AlertDialog)).last().map(|dialog| dialog.rect());
    assert_eq!(dialog.is_some(), place.contains("dialog"), "{place}");
    painted.retain(|(_, _, rect)| dialog.is_none_or(|dialog| dialog.contains_rect(*rect)));
    assert!(painted.len() > 3, "{place}: {painted:?}");
    let off: Vec<Rect> = h.query_all_by(|n| n.is_disabled()).map(|n| n.rect()).collect();
    let scale = h.ctx.pixels_per_point();
    let image = h.render().expect("the window is drawn");
    let mut faint = Vec::new();
    for (text, color, rect) in painted.into_iter().filter(|(_, _, rect)| !off.iter().any(|off| off.contains(rect.center()))) {
        // The letters fill much of their own box; a little round it, less their colour, is what they stand on.
        let round = rect.expand(3.0);
        let mut seen: HashMap<[u8; 4], usize> = HashMap::new();
        for y in (round.top().max(0.0) * scale) as u32..((round.bottom() * scale) as u32).min(image.height()) {
            for x in (round.left().max(0.0) * scale) as u32..((round.right() * scale) as u32).min(image.width()) {
                let pixel = image.get_pixel(x, y).0;
                if pixel[..3] != color.to_array()[..3] {
                    *seen.entry(pixel).or_default() += 1;
                }
            }
        }
        let Some(([r, g, b, _], _)) = seen.into_iter().max_by_key(|(_, count)| *count) else { continue };
        let behind = Color32::from_rgb(r, g, b);
        let ratio = contrast(behind.blend(color), behind);
        if ratio < 4.5 {
            faint.push(format!("{place}: {text:?} {ratio:.2} ({color:?} on {behind:?})"));
        }
    }
    faint
}

#[test]
fn text_stands_out_in_the_tabs_the_title_bar_and_the_dialogs() {
    let mut found = Vec::new();
    for theme in ["light", "dark"] {
        let mut h = harness(theme);
        for tab in ["home", "insert", "draw", "layout", "forms", "review", "convert", "view"] {
            h.set_option("ribbon-tab", tab).unwrap();
            h.run_steps(4);
            found.extend(faint(&mut h, &format!("{theme}, {tab}")));
        }
        for dialog in ["shortcuts", "properties", "split", "header-footer", "protect", "preferences", "optimize", "recognize-text", "merge", "about"]
        {
            h.set_option("dialog", dialog).unwrap_or_else(|e| panic!("{dialog}: {e}"));
            // Past the time it takes to appear.
            h.run_steps(12);
            found.extend(faint(&mut h, &format!("{theme}, dialog {dialog}")));
            // Closed as a user closes it, so the next one stands on the window and not under this one.
            h.key_press(egui::Key::Escape);
            h.run_steps(4);
            assert!(h.query_all_by(|n| matches!(n.role(), Role::Dialog | Role::AlertDialog)).next().is_none(), "Escape closes {dialog}");
        }
    }
    found.sort();
    found.dedup();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
