//! The Organize pages grid: opened by its tool, sized with buttons, keys and a pinch, still exact when it is large, and
//! the split before chosen pages; and pages replaced by huge ones, which must not ask for a picture no graphics card takes.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_engine::Edit;
use halopdf_host::{Picked, ScriptedFiles};
use halopdf_ui::primitives::textures::{MAX_TEXTURE, Revision, TextureStore, TextureStoreOptions};
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::drive::page_texts;
use crate::support::fixtures::{numbered_pages, pdf_of};
use crate::support::input::{Button, drag_between};

type App = Harness<'static, HaloPdfApp>;

/// Draws nothing and keeps the longest side of the textures the app uploads.
#[derive(Clone, Default)]
struct Longest(Arc<AtomicUsize>);

impl egui_kittest::TestRenderer for Longest {
    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        for (_, images) in delta.set.drain() {
            for image in images {
                self.0.fetch_max(image.image.width().max(image.image.height()), Ordering::SeqCst);
            }
        }
        delta.free.clear();
    }

    fn render(&mut self, _: &egui::Context, _: &egui::FullOutput) -> Result<image::RgbaImage, String> {
        Err("this renderer only looks at the uploads".into())
    }
}

fn harness(pages: usize, files: Arc<ScriptedFiles>, options: &'static [(&'static str, &'static str)]) -> App {
    let mut h = Harness::builder().with_size(vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::app_with_files(files);
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "doc.pdf", None, numbered_pages(pages)).expect("opens");
        for (key, value) in options {
            app.set_option(&ctx, key, value).unwrap();
        }
        app
    });
    h.run_steps(5);
    h
}

fn grid(pages: usize) -> App {
    harness(pages, Arc::default(), &[("organize", "on")])
}

fn tile(h: &App, page: usize) -> Rect {
    h.get_by_label(&format!("Page {page}")).rect()
}

fn zoom(h: &App) -> f64 {
    h.state().organize_zoom
}

fn names(pages: &[usize]) -> Vec<String> {
    pages.iter().map(|page| format!("Page {page}")).collect()
}

/// The tool shows the grid at once, on the page that was read, with nothing to press first; left, it can be chosen again.
#[test]
fn organize_tool_opens_the_overview_directly_and_can_be_reentered() {
    let mut h = harness(9, Arc::default(), &[]);
    for page in [4, 7] {
        h.state_mut().views[0].go_to_page(page - 1);
        h.run_steps(3);
        assert!(h.execute("page.organize"));
        h.run_steps(5);
        assert!(h.state().views[0].organize, "the grid is open");
        let shown = tile(&h, page);
        assert!(h.ctx.content_rect().contains_rect(shown), "page {page} is in view: {shown:?}");
        assert_eq!(h.state().views[0].target_pages(), [page - 1], "and what the tools act on");
        h.get_all_by_label("Close").last().expect("the grid's Close").click();
        h.run_steps(4);
        assert!(!h.state().views[0].organize);
    }
}

/// The buttons, Ctrl with +, − and 0, and a pinch size the pages of the grid, within its limits, and not the interface.
#[test]
fn page_grid_zooms_with_its_buttons_keys_and_pinch() {
    let mut h = grid(6);
    let window = h.ctx.zoom_factor();
    let width = |h: &App| tile(h, 1).width();
    let (normal, start) = (width(&h), zoom(&h));
    h.get_by_label("Larger Thumbnails").click();
    h.run_steps(3);
    assert!(zoom(&h) > start && width(&h) > normal * 1.1, "{} at {}", width(&h), zoom(&h));
    h.get_by_label("Smaller Thumbnails").click();
    h.get_by_label("Smaller Thumbnails").click();
    h.run_steps(3);
    assert!(zoom(&h) < start && width(&h) < normal);
    let at = tile(&h, 1).center();
    crate::support::input::click_at(&mut h, at, Button::Primary);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    h.run_steps(3);
    assert_eq!(zoom(&h), start);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Plus);
    h.run_steps(3);
    assert!(zoom(&h) > start);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    h.run_steps(3);
    assert!(zoom(&h) < start);
    h.hover_at(tile(&h, 2).center());
    h.event(Event::Zoom(1.5));
    h.run_steps(3);
    let pinched = zoom(&h);
    assert!(pinched > start, "{pinched}");
    for factor in [100.0, 0.001] {
        h.event(Event::Zoom(factor));
        h.run_steps(3);
        assert!((0.5..=3.0).contains(&zoom(&h)), "within the limits: {}", zoom(&h));
    }
    assert_eq!(h.ctx.zoom_factor(), window);
}

/// At a large and at a small size a file goes in where its + is, and pages dragged go to the gap they are dropped at.
#[test]
fn a_zoomed_page_grid_still_inserts_and_moves_at_the_right_gap() {
    // The files picked are read from the disk.
    let note = std::env::temp_dir().join(format!("halopdf-lost-note-{}.txt", std::process::id()));
    std::fs::write(&note, "a note").unwrap();
    for size in ["200", "50"] {
        let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![note.clone()])]));
        let mut h = harness(5, files, &[("organize", "on")]);
        h.set_option("grid-zoom", size).unwrap();
        h.run_steps(5);
        h.get_by_label("Insert a file before page 3").scroll_to_me();
        h.run_steps(4);
        h.get_by_label("Insert a file before page 3").click();
        h.run_steps(4);
        let ctx = h.ctx.clone();
        let inserted = crate::support::step_until(&mut h, |h| h.state().session.docs()[0].info.pages.len() == 6);
        assert!(inserted, "at {size} %: {:?}", crate::support::shown_notice(&h));
        assert_eq!(page_texts(h.state()), ["Page 1", "Page 2", "a note", "Page 3", "Page 4", "Page 5"], "at {size} %");
        h.state_mut().undo(&ctx);
        h.run_steps(5);
        h.get_by_label("Page 1").scroll_to_me();
        h.run_steps(4);
        let (from, to) = (tile(&h, 1), tile(&h, 2));
        drag_between(&mut h, from.center(), to.right_center() - vec2(6.0, 0.0), 8, Modifiers::NONE, Button::Primary);
        h.run_steps(5);
        assert_eq!(page_texts(h.state()), names(&[2, 1, 3, 4, 5]), "at {size} %");
    }
    let _ = std::fs::remove_file(note);
}

/// Split at the pages selected: a new file begins at each of them.
#[test]
fn split_before_selected_pages() {
    let dir = Path::new("/docs/parts");
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![dir.to_owned()])]));
    let mut h = harness(6, files.clone(), &[("organize", "on")]);
    h.state_mut().views[0].select_pages(&[2, 4]);
    h.run_steps(3);
    assert!(h.execute("page.split"));
    h.run_steps(4);
    let dialog = h.get_by_role_and_label(Role::Dialog, "Split document");
    let choices: Vec<String> =
        dialog.query_all_by_role(Role::RadioButton).filter_map(|n| egui_kittest::kittest::NodeT::accesskit_node(&n).label()).collect();
    if let Some(choice) = choices.iter().find(|label| label.to_lowercase().contains("selected")) {
        dialog.get_by_label(choice).click();
    }
    h.run_steps(3);
    assert!(h.query_by_label_contains("Creates 3 files from 6 pages").is_some(), "of {choices:?}");
    h.get_by_role_and_label(Role::Dialog, "Split document").get_by_role_and_label(Role::Button, "Split").click();
    h.run_steps(5);
    for (name, pages) in [("doc (pages 1-2).pdf", 1..=2), ("doc (pages 3-4).pdf", 3..=4), ("doc (pages 5-6).pdf", 5..=6)] {
        let bytes = files.file(&dir.join(name)).unwrap_or_else(|| panic!("no {name}"));
        let mut session = halopdf_engine::Session::new();
        let id = session.open(name, None, Arc::new(bytes.to_vec()), None).unwrap();
        let mut part = crate::support::apps::new_app();
        part.open_bytes(&egui::Context::default(), name, None, session.get(id).unwrap().bytes.to_vec()).unwrap();
        assert_eq!(page_texts(&part), names(&pages.collect::<Vec<_>>()), "{name}");
    }
}

/// A page replaced by one two hundred inches wide, while its place is laid out for the small one: every picture sent to
/// the graphics card fits what the card takes, and the page is drawn.
#[test]
fn replacing_a_page_after_layout_never_uploads_an_oversized_texture() {
    let huge = pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 14400 14400] >>".to_vec(),
    ]);
    const CARD: usize = 2048;
    for options in [&[("zoom", "400")][..], &[("organize", "on"), ("grid-zoom", "300")][..]] {
        let longest = Longest::default();
        let seen = longest.0.clone();
        let mut h = Harness::builder().with_size(vec2(1400.0, 900.0)).renderer(longest).build_eframe(|cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            let ctx = egui::Context::default();
            let mut app = crate::support::apps::new_app();
            app.open_bytes(&ctx, "doc.pdf", None, numbered_pages(2)).expect("opens");
            app
        });
        h.input_mut().max_texture_side = Some(CARD);
        for (key, value) in options {
            h.set_option(key, value).unwrap();
        }
        crate::support::settle(&mut h);
        let ctx = h.ctx.clone();
        // What the interface's own icons and letters took does not count.
        seen.store(0, Ordering::SeqCst);
        let edit = Edit::ReplacePages { pages: vec![0], name: "huge.pdf".into(), bytes: Arc::new(huge.clone()), src_pages: vec![0] };
        assert!(h.state_mut().apply_edit(&ctx, edit));
        let mut idle = 0;
        let settled = crate::support::step_until(&mut h, |h| {
            h.input_mut().max_texture_side = Some(CARD);
            idle = if h.state().render_pending() { 0 } else { idle + 1 };
            idle > 40
        });
        assert!(settled, "{options:?}");
        let side = seen.load(Ordering::SeqCst);
        assert!(side > 0 && side <= CARD, "{options:?}: a side of {side}");
        assert!(h.state().views[0].page_errors().is_empty(), "{options:?}: {:?}", h.state().views[0].page_errors());
    }
}

/// A picture that came out larger than a texture may be is made to fit, in the place of the one before it.
#[test]
fn oversized_raster_results_do_not_replace_cached_textures() {
    let h = harness(1, Arc::default(), &[]);
    let store = TextureStore::<u8>::in_context(&h.ctx, "lost-textures", TextureStoreOptions::thumbnails());
    let picture = |w: usize, height: usize| egui::ColorImage::filled([w, height], egui::Color32::RED);
    let first = store.put(&h.ctx, 1, Revision::of(&1), picture(64, 32));
    assert_eq!((first.size.width, first.size.height), (64, 32));
    let side = h.ctx.input(|input| input.max_texture_side).min(MAX_TEXTURE as usize);
    let next = store.put(&h.ctx, 1, Revision::of(&2), picture(side + 500, 10));
    assert!(next.size.width as usize <= side && next.size.height >= 1, "{:?} of {side}", next.size);
    assert!(store.state(&h.ctx, &1, Revision::of(&2)).shown().is_some_and(|shown| shown.size == next.size), "it is what shows");
}
