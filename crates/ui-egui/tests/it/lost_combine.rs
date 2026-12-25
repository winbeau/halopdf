//! The Combine files grid: picking and moving cards, their size, their actions, and the pictures, of which only those in
//! view are made, a few at a time.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_host::{Jobs, ScriptedFiles, ThreadJobs};
use halopdf_ui::InstallSpec;
use halopdf_ui::primitives::textures::{TextureState, ThumbRequest};
use halopdf_ui::shell::embed;
use halopdf_ui_egui::{CombineView, FilePurpose, HaloPdfApp};
use halopdf_window::system::NoWindows;

use crate::support::fixtures::{numbered_pages, pdf_of};
use crate::support::{AppHarness as _, host_with, services};

type App = Harness<'static, HaloPdfApp>;

type Job = Box<dyn FnOnce() + Send>;

thread_local! {
    /// The jobs that the picture job of this thread asked for: they start when it is done, as it hands its place on.
    static NEXT: RefCell<Option<Vec<Job>>> = const { RefCell::new(None) };
}

/// Runs each job on a thread, and counts how many of the picture jobs run at once.
#[derive(Default)]
struct Counted {
    now: Arc<AtomicUsize>,
    most: Arc<AtomicUsize>,
    all: Arc<AtomicUsize>,
}

impl Jobs for Counted {
    fn spawn(&self, name: &str, job: Job) {
        if name != "halopdf-textures" {
            return ThreadJobs.spawn(name, job);
        }
        let (now, most, all) = (self.now.clone(), self.most.clone(), self.all.clone());
        let counted: Job = Box::new(move || {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            all.fetch_add(1, Ordering::SeqCst);
            // Long enough that jobs started together are seen together.
            std::thread::sleep(Duration::from_millis(15));
            NEXT.set(Some(Vec::new()));
            job();
            now.fetch_sub(1, Ordering::SeqCst);
            for next in NEXT.take().into_iter().flatten() {
                ThreadJobs.spawn("halopdf-textures", next);
            }
        });
        let later = NEXT.with_borrow_mut(|next| match next {
            Some(next) => {
                next.push(counted);
                None
            }
            None => Some(counted),
        });
        if let Some(job) = later {
            ThreadJobs.spawn(name, job);
        }
    }
}

/// The Combine page with `files` in a window of `size`, and the jobs that make its pictures.
fn grid_in(files: Vec<(String, Vec<u8>)>, size: egui::Vec2) -> (App, Arc<Counted>) {
    let jobs = Arc::new(Counted::default());
    let of_app = jobs.clone();
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        let mut spec = InstallSpec::new(halopdf_host::target::ShellInfo::default(), Arc::new(NoWindows));
        spec.jobs = Some(of_app.clone());
        embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN)).expect("installs");
        crate::support::pin_shell_os(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = HaloPdfApp::with_host(
            host_with(of_app, Arc::new(ScriptedFiles::answering(Vec::new()))),
            services(crate::support::RecordingClipboard::default()),
        );
        app.set_option(&ctx, "language", "en").unwrap();
        app.use_files(&ctx, FilePurpose::Combine, files);
        app
    });
    h.run_steps(4);
    (h, jobs)
}

const WINDOW: egui::Vec2 = vec2(1400.0, 1400.0);

/// Files of so many pages each.
fn grid(files: &[(&str, usize)]) -> App {
    grid_in(files.iter().map(|(name, pages)| ((*name).to_owned(), numbered_pages(*pages))).collect(), WINDOW).0
}

/// `count` files of a page each, "f00.pdf" and so on.
fn many(count: usize) -> Vec<(String, Vec<u8>)> {
    (0..count).map(|i| (format!("f{i:02}.pdf"), numbered_pages(1))).collect()
}

fn card(h: &App, name: &str) -> Rect {
    h.get_by_label(name).rect()
}

fn names(h: &App) -> Vec<String> {
    h.state().combine_draft.iter().map(|f| f.name.clone()).collect()
}

fn click(h: &mut App, name: &str, modifiers: Modifiers) {
    let at = card(h, name).center();
    h.event(Event::ModifiersChanged(modifiers));
    h.hover_at(at);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
        h.run_steps(1);
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
}

fn drag(h: &mut App, from: Pos2, to: Pos2) {
    crate::support::input::drag_between(h, from, to, 8, Modifiers::NONE, crate::support::input::Button::Primary);
    h.run_steps(4);
}

/// One wheel notch at `at`, with Ctrl held when `ctrl`.
fn wheel(h: &mut App, at: Pos2, dy: f32, ctrl: bool) {
    let modifiers = if ctrl { Modifiers::COMMAND | Modifiers::CTRL } else { Modifiers::NONE };
    h.event(Event::ModifiersChanged(modifiers));
    h.hover_at(at);
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        modifiers,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(1);
}

/// The size the pictures of single-page cards are asked at now, as the grid asks for them.
fn request(h: &App, name: &str, stacked: bool) -> ThumbRequest {
    let env = halopdf_ui::runtime::env::Env::of_root(&h.ctx);
    let tokens = &env.tokens;
    let side = card(h, name).width() - 2.0 * tokens.size.icon.md - if stacked { 2.0 * tokens.space.gap.tight } else { 0.0 };
    ThumbRequest::for_cell(side, h.ctx.pixels_per_point())
}

fn ready(state: &TextureState) -> bool {
    matches!(state, TextureState::Ready(_))
}

/// The files whose cards are laid out now, by place in the list.
fn in_view(h: &App) -> Vec<usize> {
    names(h).iter().enumerate().filter(|(_, name)| h.query_by_label(name.as_str()).is_some()).map(|(i, _)| i).collect()
}

/// Runs frames until every card in view has its picture.
fn settle(h: &mut App) {
    let done = crate::support::step_until(h, |h| {
        let shown = in_view(h);
        let Some(first) = shown.first() else { return false };
        let request = request(h, &names(h)[*first], false);
        let pictures = h.state().combine_thumbnails(&h.ctx, &request);
        shown.iter().all(|i| ready(&pictures[*i]))
    });
    assert!(done, "the cards in view have their pictures");
}

/// The places in the list whose picture is ready at the size shown.
fn made(h: &App) -> Vec<usize> {
    let shown = in_view(h);
    let request = request(h, &names(h)[shown[0]], false);
    h.state().combine_thumbnails(&h.ctx, &request).iter().enumerate().filter(|(_, state)| ready(state)).map(|(i, _)| i).collect()
}

/// The card's own button `action`, when it shows.
fn on_card(h: &App, name: &str, action: &str) -> bool {
    let card = card(h, name);
    h.query_all_by_label(action).any(|n| card.contains(n.rect().center()))
}

fn hover(h: &mut App, name: &str) {
    let at = card(h, name).center();
    h.hover_at(at);
    h.run_steps(3);
}

fn tile_action(h: &mut App, name: &str, action: &str) {
    hover(h, name);
    let card = card(h, name);
    h.query_all_by_label(action).find(|n| card.contains(n.rect().center())).unwrap_or_else(|| panic!("{name} offers {action}")).click();
    h.run_steps(3);
}

/// A click takes a card alone, Ctrl adds or takes out one, Shift all from the last clicked; the list has the same rows
/// selected, and what is picked there is picked in the grid.
#[test]
fn cards_select_like_the_list_and_the_selection_survives_switching_views() {
    let mut h = grid(&[("a.pdf", 1), ("b.pdf", 1), ("c.pdf", 1), ("d.pdf", 1), ("e.pdf", 1)]);
    for (name, modifiers, want) in [
        ("b.pdf", Modifiers::NONE, vec![1]),
        ("d.pdf", Modifiers::COMMAND, vec![1, 3]),
        ("b.pdf", Modifiers::COMMAND, vec![3]),
        ("a.pdf", Modifiers::NONE, vec![0]),
        ("c.pdf", Modifiers::SHIFT, vec![0, 1, 2]),
    ] {
        click(&mut h, name, modifiers);
        assert_eq!(h.state().combine_selection(), want, "{name} with {modifiers:?}");
    }
    h.get_by_label("List view").click();
    h.run_steps(3);
    assert_eq!(h.state().combine_view, CombineView::List);
    assert_eq!(h.state().combine_selection(), [0, 1, 2], "the same files in the list");
    let row = h.get_by(|n| n.role() == Role::ListItem && n.label().as_deref() == Some("e.pdf")).rect();
    h.event(Event::ModifiersChanged(Modifiers::COMMAND));
    let at = Pos2::new(row.left() + 60.0, row.center().y);
    h.hover_at(at);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::COMMAND });
        h.run_steps(1);
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    h.get_by_label("Grid view").click();
    h.run_steps(3);
    assert_eq!(h.state().combine_selection(), [0, 1, 2, 4]);
}

/// Cards picked together go together, in their order, before the first card and after the last one.
#[test]
fn a_dragged_selection_moves_together_to_the_first_and_last_gaps() {
    let files = [("a.pdf", 1), ("b.pdf", 1), ("c.pdf", 1), ("d.pdf", 1)];
    let mut h = grid(&files);
    click(&mut h, "b.pdf", Modifiers::NONE);
    click(&mut h, "d.pdf", Modifiers::COMMAND);
    let (from, first) = (card(&h, "d.pdf"), card(&h, "a.pdf"));
    drag(&mut h, from.center(), first.center() - vec2(first.width() * 0.3, 0.0));
    assert_eq!(names(&h), ["b.pdf", "d.pdf", "a.pdf", "c.pdf"]);
    assert_eq!(h.state().combine_selection(), [0, 1], "they stay selected");
    let (from, last) = (card(&h, "b.pdf"), card(&h, "c.pdf"));
    drag(&mut h, from.center(), last.center() + vec2(last.width() * 0.3, 0.0));
    assert_eq!(names(&h), ["a.pdf", "c.pdf", "b.pdf", "d.pdf"]);
    for want in [["b.pdf", "d.pdf", "a.pdf", "c.pdf"], ["a.pdf", "b.pdf", "c.pdf", "d.pdf"]] {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        assert_eq!(names(&h), want, "one step each");
    }
}

/// Of many files only the pictures of the cards in view are made, at most three at a time; those further down come when
/// they are scrolled to.
#[test]
fn many_files_render_only_what_is_in_view_a_few_at_a_time() {
    let (mut h, jobs) = grid_in(many(90), vec2(1400.0, 900.0));
    settle(&mut h);
    let first = in_view(&h);
    assert!(first.contains(&0) && !first.contains(&89), "{first:?}");
    let pictures = made(&h);
    assert!(pictures.len() <= first.len() + 12, "at most a row beyond those in view: {} of {}", pictures.len(), first.len());
    assert!(!pictures.contains(&89));
    let at = card(&h, "f00.pdf").center();
    for _ in 0..60 {
        wheel(&mut h, at, -400.0, false);
        if in_view(&h).contains(&89) {
            break;
        }
    }
    settle(&mut h);
    assert!(made(&h).contains(&89), "the last comes when it is scrolled to");
    assert!(jobs.most.load(Ordering::SeqCst) <= 3, "{} pictures at once", jobs.most.load(Ordering::SeqCst));
}

/// A page many times longer than wide, or the other way round, has a picture, with neither side past the limit.
#[test]
fn long_thin_pages_get_thumbnails_within_the_size_limits() {
    let page = |w: u32, h: u32| {
        pdf_of(&[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] >>").into_bytes(),
        ])
    };
    let files = [("receipt.pdf", page(60, 9000)), ("banner.pdf", page(12000, 40)), ("dot.pdf", page(3, 3))];
    let (mut h, _) = grid_in(files.map(|(name, bytes)| (name.to_owned(), bytes)).to_vec(), WINDOW);
    h.state_mut().set_combine_zoom(5.0);
    h.run_steps(3);
    let mut sizes = Vec::new();
    for (i, name) in ["receipt.pdf", "banner.pdf", "dot.pdf"].into_iter().enumerate() {
        let shown = crate::support::step_until(&mut h, |h| {
            h.query_by_label(name).is_some() || {
                let at = h.ctx.content_rect().center();
                wheel(h, at, -200.0, false);
                false
            }
        });
        assert!(shown, "{name}");
        let request = request(&h, name, false);
        let ctx = h.ctx.clone();
        assert!(crate::support::step_until(&mut h, |h| ready(&h.state().combine_thumbnails(&ctx, &request)[i])), "{name} has a picture");
        let TextureState::Ready(picture) = &h.state().combine_thumbnails(&ctx, &request)[i] else { unreachable!() };
        sizes.push(picture.size_vec2());
    }
    for size in &sizes {
        assert!(size.min_elem() >= 1.0 && size.max_elem() <= 1537.0, "{sizes:?}");
    }
    assert!(sizes[0].y > sizes[0].x * 20.0 && sizes[1].x > sizes[1].y * 20.0, "they keep their shape: {sizes:?}");
}

/// Files added and removed while their pictures are being made never start more than three at once.
#[test]
fn render_threads_never_exceed_three_while_files_come_and_go() {
    let (mut h, jobs) = grid_in(many(12), WINDOW);
    for round in 0..6 {
        let ctx = h.ctx.clone();
        let more = (0..6).map(|i| (format!("r{round}-{i}.pdf"), numbered_pages(1 + i))).collect();
        h.state_mut().use_files(&ctx, FilePurpose::Combine, more);
        h.run_steps(2);
        let gone = format!("f{round:02}.pdf");
        click(&mut h, &gone, Modifiers::NONE);
        h.key_press(Key::Delete);
        h.run_steps(2);
        assert!(!names(&h).contains(&gone));
        std::thread::sleep(Duration::from_millis(10));
    }
    settle(&mut h);
    assert!(jobs.all.load(Ordering::SeqCst) > 12);
    assert!(jobs.most.load(Ordering::SeqCst) <= 3, "{} pictures at once", jobs.most.load(Ordering::SeqCst));
}

/// Large pictures past what is kept go in the order they were last seen. Those in view stay, whatever they take.
#[test]
fn textures_over_budget_go_longest_unseen_first_and_those_in_view_stay() {
    let (mut h, jobs) = grid_in(many(24), vec2(1400.0, 1000.0));
    h.state_mut().set_combine_zoom(5.0);
    // Asking for a picture counts as seeing it, so what is made is asked once, at the end.
    let quiet = |h: &mut App| {
        let mut idle = 0;
        let done = crate::support::step_until(h, |_| {
            idle = if jobs.now.load(Ordering::SeqCst) == 0 { idle + 1 } else { 0 };
            idle > 8
        });
        assert!(done, "the pictures are made");
    };
    quiet(&mut h);
    let at = h.ctx.content_rect().center();
    while !in_view(&h).contains(&23) {
        wheel(&mut h, at, -300.0, false);
        quiet(&mut h);
    }
    let kept = made(&h);
    let shown = in_view(&h);
    assert!(shown.iter().all(|i| kept.contains(i)), "those in view stay: {shown:?} of {kept:?}");
    assert!(!kept.contains(&0), "the first seen went: {kept:?}");
    // What is left is the end of the list, with no gap in it: nothing went before something seen earlier.
    let first = kept[0];
    assert_eq!(kept, (first..24).collect::<Vec<_>>());
}

/// A file that opens but whose pages can't be measured says that it has no picture, and can still be combined.
#[test]
fn a_file_whose_pages_cant_be_measured_says_there_is_no_preview() {
    let mut doc = halopdf_cos::Document::open(Arc::new(numbered_pages(2))).unwrap();
    doc.set_encryption_legacy(&halopdf_cos::NewEncryption {
        algorithm: halopdf_cos::Algorithm::Rc4_128,
        user_password: "pw",
        owner_password: "owner",
        permissions: -1,
        encrypt_metadata: true,
        seed: [4; 32],
    })
    .unwrap();
    let locked = halopdf_cos::write_full(&doc, &Default::default()).unwrap();
    let (mut h, _) = grid_in(vec![("a.pdf".into(), numbered_pages(1)), ("old.pdf".into(), locked)], WINDOW);
    assert!(h.state_mut().combine_unlock_rows(&[1], "owner"));
    h.run_steps(4);
    let card = h.get_by_label_contains("old.pdf. No preview").rect();
    h.hover_at(card.center());
    h.run_steps(3);
    let offers = |action: &str| h.query_all_by_label(action).any(|n| card.contains(n.rect().center()));
    assert!(offers("Remove") && !offers("Preview"), "it can be removed and not shown large");
}

/// At the largest size a Letter page is drawn at least as large as on paper, from a picture as fine.
#[test]
fn the_cards_zoom_far_enough_to_read_a_value() {
    let letter = pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec(),
    ]);
    let (mut h, _) = grid_in(vec![("invoice.pdf".into(), letter)], WINDOW);
    h.set_option("combine-zoom", "500").unwrap();
    h.run_steps(4);
    let shown = card(&h, "invoice.pdf");
    assert!(shown.height() >= 792.0, "the card is {shown:?}");
    settle(&mut h);
    let request = request(&h, "invoice.pdf", false);
    let TextureState::Ready(picture) = &h.state().combine_thumbnails(&h.ctx, &request)[0] else { panic!("no picture") };
    assert!(picture.size_vec2().y >= 792.0, "its picture is {:?}", picture.size_vec2());
}

/// Ctrl with +, − and 0 and Ctrl with the wheel size the cards, not the interface; the wheel alone scrolls.
#[test]
fn ctrl_keys_and_ctrl_wheel_size_the_cards_and_leave_the_window_alone() {
    let (mut h, _) = grid_in(many(40), vec2(1400.0, 900.0));
    let window = h.ctx.zoom_factor();
    click(&mut h, "f01.pdf", Modifiers::NONE);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Plus);
    h.run_steps(3);
    let larger = h.state().combine_zoom;
    assert!(larger > 1.0, "{larger}");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    h.run_steps(3);
    assert!(h.state().combine_zoom < 1.0);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    h.run_steps(3);
    assert_eq!(h.state().combine_zoom, 1.0);
    let at = card(&h, "f01.pdf").center();
    wheel(&mut h, at, 60.0, true);
    assert!(h.state().combine_zoom > 1.0, "{}", h.state().combine_zoom);
    wheel(&mut h, at, -200.0, true);
    assert!(h.state().combine_zoom < 1.0, "{}", h.state().combine_zoom);
    let (zoom, top) = (h.state().combine_zoom, card(&h, "f01.pdf").top());
    wheel(&mut h, at, -60.0, false);
    h.run_steps(6);
    assert_eq!(h.state().combine_zoom, zoom, "the wheel alone sizes nothing");
    assert!(h.query_by_label("f01.pdf").is_none_or(|n| n.rect().top() < top - 10.0), "it scrolls");
    assert_eq!(h.ctx.zoom_factor(), window, "the interface keeps its size");
}

/// While the wheel sizes the cards the one under the pointer stays at its height, in whatever column its row has it now,
/// and every card keeps a picture, the one of the old size until the new one is there.
#[test]
fn zooming_keeps_the_card_under_the_pointer_in_place_and_thumbnails_never_go_blank() {
    let (mut h, _) = grid_in(many(60), vec2(1400.0, 1000.0));
    settle(&mut h);
    let at = h.ctx.content_rect().center() + vec2(0.0, 120.0);
    for _ in 0..3 {
        wheel(&mut h, at, -120.0, false);
    }
    settle(&mut h);
    let under = |h: &App| names(h).into_iter().find(|name| h.query_by_label(name.as_str()).is_some_and(|n| n.rect().contains(at)));
    for dy in [40.0, 40.0, 40.0, -40.0, -40.0] {
        let before = in_view(&h);
        let held = under(&h).expect("a card is under the pointer");
        let share = |h: &App| (at.y - card(h, &held).top()) / card(h, &held).height();
        let was = share(&h);
        wheel(&mut h, at, dy, true);
        let now = share(&h);
        assert!((now - was).abs() < 0.25 && (0.0..=1.0).contains(&now), "after {dy}: the pointer went from {was} of {held} to {now}");
        let shown = in_view(&h);
        let request = request(&h, &held, false);
        let pictures = h.state().combine_thumbnails(&h.ctx, &request);
        for i in shown.iter().filter(|i| before.contains(i)) {
            assert!(pictures[*i].shown().is_some(), "file {i} shows {:?}", pictures[*i]);
        }
    }
}

/// Sizing the cards quickly asks for the pictures anew at every size, and still makes at most three at once.
#[test]
fn zooming_quickly_never_runs_more_than_three_render_threads() {
    let (mut h, jobs) = grid_in(many(40), WINDOW);
    let at = card(&h, "f00.pdf").center();
    for dy in [80.0, 80.0, -120.0, 90.0, 90.0, -200.0, 60.0, 150.0, -100.0, 80.0] {
        wheel(&mut h, at, dy, true);
        std::thread::sleep(Duration::from_millis(5));
    }
    settle(&mut h);
    assert!(jobs.all.load(Ordering::SeqCst) > 10);
    assert!(jobs.most.load(Ordering::SeqCst) <= 3, "{} pictures at once", jobs.most.load(Ordering::SeqCst));
}

/// A card's own buttons show while the pointer is on it, on no other card and not without it.
#[test]
fn hovering_a_card_shows_its_trash_and_magnifier_and_only_then() {
    let mut h = grid(&[("a.pdf", 1), ("b.pdf", 1)]);
    let shown = |h: &App| ["a.pdf", "b.pdf"].map(|name| (on_card(h, name, "Remove"), on_card(h, name, "Preview")));
    h.hover_at(egui::pos2(5.0, 1390.0));
    h.run_steps(3);
    assert_eq!(shown(&h), [(false, false), (false, false)]);
    hover(&mut h, "a.pdf");
    assert_eq!(shown(&h), [(true, true), (false, false)]);
    hover(&mut h, "b.pdf");
    assert_eq!(shown(&h), [(false, false), (true, true)]);
    h.hover_at(egui::pos2(5.0, 1390.0));
    h.run_steps(20);
    assert_eq!(shown(&h), [(false, false), (false, false)]);
}

/// The right-click menu of a card has the same two, for that file whatever is selected.
#[test]
fn a_right_click_on_a_card_offers_preview_and_remove() {
    let mut h = grid(&[("a.pdf", 1), ("b.pdf", 2), ("c.pdf", 1)]);
    let row = |h: &App, label: &str| h.query_all_by(|n| n.role() == Role::MenuItem && n.label().as_deref() == Some(label)).count();
    let pick = |h: &mut App, label: &str| {
        h.get_by(|n| n.role() == Role::MenuItem && n.label().as_deref() == Some(label)).click();
        h.run_steps(3);
    };
    h.get_by_label("b.pdf").click_secondary();
    h.run_steps(3);
    assert_eq!((row(&h, "Preview"), row(&h, "Remove b.pdf"), row(&h, "Unlock…")), (1, 1, 0));
    pick(&mut h, "Preview");
    assert_eq!(h.state().combine_preview(), Some(("b.pdf".to_owned(), 0)));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().combine_preview(), None);
    click(&mut h, "a.pdf", Modifiers::NONE);
    h.get_by_label("c.pdf").click_secondary();
    h.run_steps(3);
    pick(&mut h, "Remove c.pdf");
    assert_eq!(names(&h), ["a.pdf", "b.pdf"]);
}

/// Space shows the file the keyboard is on large, in the grid and in the list, and Space or Escape closes it.
#[test]
fn space_shows_the_selected_file_large_in_the_grid_and_the_list() {
    let mut h = grid(&[("a.pdf", 1), ("b.pdf", 3)]);
    click(&mut h, "b.pdf", Modifiers::NONE);
    h.hover_at(egui::pos2(5.0, 1390.0));
    h.key_press(Key::Space);
    h.run_steps(3);
    assert_eq!(h.state().combine_preview(), Some(("b.pdf".to_owned(), 0)), "in the grid");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().combine_preview(), None);
    h.get_by_label("List view").click();
    h.run_steps(3);
    let row = h.get_by(|n| n.role() == Role::ListItem && n.label().as_deref() == Some("a.pdf")).rect();
    crate::support::input::click_at(&mut h, Pos2::new(row.left() + 60.0, row.center().y), crate::support::input::Button::Primary);
    h.run_steps(2);
    assert_eq!(h.state().combine_selection(), [0]);
    h.key_press(Key::Space);
    h.run_steps(3);
    assert_eq!(h.state().combine_preview(), Some(("a.pdf".to_owned(), 0)), "in the list");
}

/// Of a file shown as its pages a click takes the page, and Up and Down go to the page above and below it.
#[test]
fn a_page_click_selects_that_page_and_the_arrows_step_rows_of_cards() {
    let mut h = grid(&[("a.pdf", 1), ("b.pdf", 30)]);
    tile_action(&mut h, "b.pdf", "Expand");
    let page = |n: usize| format!("Page {n} · b.pdf");
    click(&mut h, &page(2), Modifiers::NONE);
    assert_eq!(h.state().combine_selected_pages(), [(1, 1)]);
    assert!(h.state().combine_selection().is_empty(), "the page, not its file");
    // (Right goes to the buttons of the card itself.)
    click(&mut h, &page(3), Modifiers::NONE);
    let (at, row) = (card(&h, &page(3)), card(&h, &page(1)).top());
    let columns = (1..=30).take_while(|n| h.query_by_label(&page(*n)).is_some_and(|c| (c.rect().top() - row).abs() < 1.0)).count();
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    let [(1, below)] = h.state().combine_selected_pages()[..] else { panic!("one page: {:?}", h.state().combine_selected_pages()) };
    assert_eq!(below, 2 + columns, "a row of {columns} further");
    assert!((card(&h, &page(below + 1)).center().x - at.center().x).abs() < 2.0, "straight below");
    h.key_press(Key::ArrowUp);
    h.run_steps(2);
    assert_eq!(h.state().combine_selected_pages(), [(1, 2)]);
    h.key_press(Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(h.state().combine_selected_pages(), [(1, 1)]);
}

/// Of a long file shown as its pages only the pages in view are made, at most three at once.
#[test]
fn a_long_file_expanded_renders_only_its_pages_in_view_within_three_threads() {
    let (mut h, jobs) = grid_in(vec![("long.pdf".into(), numbered_pages(400))], vec2(1400.0, 900.0));
    tile_action(&mut h, "long.pdf", "Expand");
    let page = |n: usize| format!("Page {n} · long.pdf");
    let request = request(&h, &page(1), false);
    let ctx = h.ctx.clone();
    let made = |h: &App| {
        let pages = h.state().combine_page_thumbnails(&ctx, 0, &request);
        pages.iter().filter(|(_, state)| ready(state)).map(|(page, _)| *page).collect::<Vec<_>>()
    };
    let view = (1..=400).filter(|n| h.query_by_label(&page(*n)).is_some()).count();
    assert!(crate::support::step_until(&mut h, |h| made(h).len() >= view), "the pages in view are made: {:?} of {view}", made(&h));
    h.run_steps(20);
    assert!(made(&h).len() <= view + 12 && view < 100, "{} made, {view} in view", made(&h).len());
    assert!(jobs.most.load(Ordering::SeqCst) <= 3, "{} pictures at once", jobs.most.load(Ordering::SeqCst));
}

/// Collapsing a file from far down among its pages shows the card it became, not an empty stretch or other files.
#[test]
fn collapsing_brings_the_files_card_into_view() {
    let mut files = many(30);
    files.insert(10, ("long.pdf".to_owned(), numbered_pages(200)));
    let (mut h, _) = grid_in(files, vec2(1400.0, 900.0));
    let at = h.ctx.content_rect().center() + vec2(0.0, 150.0);
    while h.query_by_label("long.pdf").is_none_or(|n| n.rect().bottom() > 800.0) {
        wheel(&mut h, at, -100.0, false);
    }
    tile_action(&mut h, "long.pdf", "Expand");
    let page = |n: usize| format!("Page {n} · long.pdf");
    while h.query_by_label(&page(120)).is_none_or(|n| n.rect().bottom() > 800.0) {
        wheel(&mut h, at, -300.0, false);
    }
    tile_action(&mut h, &page(120), "Collapse");
    h.run_steps(10);
    assert!(h.state().combine_expanded().is_empty());
    let card = h.query_by_label("long.pdf").expect("the file's card is laid out").rect();
    assert!(card.top() >= 0.0 && card.bottom() <= 900.0, "and in view: {card:?}");
}

/// A file of more pages than can be spread out does not offer it; with a range that takes fewer it does.
#[test]
fn a_file_too_long_to_spread_out_offers_no_expand() {
    let mut h = grid(&[("long.pdf", 2001), ("b.pdf", 2)]);
    hover(&mut h, "long.pdf");
    assert!(on_card(&h, "long.pdf", "Remove") && !on_card(&h, "long.pdf", "Expand"));
    h.get_by_label("Expand all").click();
    h.run_steps(3);
    assert_eq!(h.state().combine_expanded(), [1], "Expand all leaves it out");
    h.state_mut().combine_draft[0].range = "1-5".into();
    h.run_steps(3);
    hover(&mut h, "long.pdf");
    assert!(on_card(&h, "long.pdf", "Expand"));
}
