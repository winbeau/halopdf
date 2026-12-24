//! The right-click menus go by Word's order: Cut, Copy and Paste first, then what can be done with the thing under the
//! pointer, and its properties last. What can't be used now keeps its place, grey.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_ui_egui::HaloPdfApp;

use crate::support::input::{Button, click_at, press_key};

type App = Harness<'static, HaloPdfApp>;

/// Two pages, a note and a square on the first, and two bookmarks.
const PDF: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R /Outlines 5 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Annots [8 0 R] >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >> endobj
5 0 obj << /Type /Outlines /First 6 0 R /Last 7 0 R /Count 2 >> endobj
6 0 obj << /Title (First) /Parent 5 0 R /Next 7 0 R /Dest [3 0 R /Fit] >> endobj
7 0 obj << /Title (Second) /Parent 5 0 R /Prev 6 0 R /Dest [4 0 R /Fit] >> endobj
8 0 obj << /Type /Annot /Subtype /Square /Rect [50 250 150 350] /IC [1 1 0] /C [1 0 0] /F 4 /P 3 0 R /T (Ada) >> endobj
trailer << /Root 1 0 R >>
%%EOF";

fn harness(panel: &'static str) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "menus.pdf", None, PDF.to_vec()).unwrap();
        app.set_option(&ctx, "panel", panel).unwrap();
        app.set_option(&ctx, "zoom", "100").unwrap();
        app
    });
    h.run_steps(4);
    crate::support::settle(&mut h);
    h
}

/// The rows of the open menu from the top down, each with whether it can be used.
fn rows(h: &App) -> Vec<(String, bool)> {
    let mut rows: Vec<_> = h
        .query_all_by_role(Role::MenuItem)
        .filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?, !node.accesskit_node().is_disabled())))
        // The menu bar's own rows are above the ribbon.
        .filter(|(top, ..)| *top > 100.0)
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, label, on)| (label, on)).collect()
}

fn menu_at(h: &mut App, at: egui::Pos2) -> Vec<(String, bool)> {
    click_at(h, at, Button::Secondary);
    h.run_steps(4);
    let shown = rows(h);
    press_key(h, egui::Key::Escape, Default::default());
    h.run_steps(3);
    shown
}

/// The first three rows and the last one.
fn ends(rows: &[(String, bool)]) -> Vec<&str> {
    let labels: Vec<&str> = rows.iter().map(|(label, _)| label.as_str()).collect();
    labels.iter().take(3).chain(labels.last()).copied().collect()
}

#[test]
fn context_menus_start_with_the_clipboard_and_end_with_the_properties() {
    let mut h = harness("none");
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let on = |x: f32, y: f32| page.min + page.size() * egui::vec2(x, y);
    let of_page = menu_at(&mut h, on(0.8, 0.6));
    assert_eq!(ends(&of_page), ["Cut", "Copy", "Paste", "Document properties…"]);
    assert_eq!((of_page[0].1, of_page[1].1), (false, false), "nothing is selected to cut or copy");
    let of_comment = menu_at(&mut h, on(1.0 / 3.0, 0.25));
    assert_eq!(ends(&of_comment), ["Cut", "Copy comment", "Paste comments", "Properties…"]);
    assert!(!of_comment[0].1 && of_comment[1].1 && !of_comment[2].1, "{of_comment:?}");

    let mut h = harness("pages");
    let pane = h.get_by_role_and_label(Role::TabPanel, "Page thumbnails").rect();
    let of_thumbnail = menu_at(&mut h, pane.left_top() + egui::vec2(pane.width() * 0.45, 240.0));
    assert_eq!(ends(&of_thumbnail), ["Cut", "Copy", "Paste after", "Page properties"]);

    let mut h = harness("bookmarks");
    let row = h.get_all_by_label_contains("Second").map(|node| node.rect()).next().unwrap();
    let of_bookmark = menu_at(&mut h, row.center());
    let labels: Vec<&str> = of_bookmark.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels[..3], ["Cut", "Copy", "Paste"]);
    assert_eq!(labels[labels.len() - 2..], ["Style", "Colour"], "how it looks comes last");
}
