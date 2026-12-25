//! What stands in windows and panels: numbers under their headers, values in one column, long text inside its window, the
//! way out of a window always in reach, and the words of other languages in the room they have.

use egui::accesskit::Role;
use egui::os::OperatingSystem;
use egui::{Color32, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::ocr::{OcrPage, OcrSettings, PlacedWord};
use halopdf_engine::{Edit, MarkKind};
use halopdf_host::target::Os;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::fixtures::{numbered_pages, pdf_of};
use crate::support::{AppHarness as _, skip_without_catalogs, skip_without_glyphs};

type App = Harness<'static, HaloPdfApp>;

fn harness_at(size: egui::Vec2, bytes: Vec<u8>, setup: impl FnOnce(&mut HaloPdfApp, &egui::Context) + 'static) -> App {
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "doc.pdf", None, bytes).expect("opens");
        setup(&mut app, &ctx);
        app
    });
    h.run_steps(6);
    h
}

fn harness(bytes: Vec<u8>, setup: impl FnOnce(&mut HaloPdfApp, &egui::Context) + 'static) -> App {
    harness_at(vec2(1400.0, 900.0), bytes, setup)
}

/// The texts drawn in the last frame: what they read, where they are inside their clip, and their colour.
fn drawn(h: &App) -> Vec<(String, Rect, Color32)> {
    fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect, Color32)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, clip, out)),
            egui::Shape::Text(text) => {
                let of_section = text.galley.job.sections.first().map(|section| section.format.color);
                let color = text.override_text_color.or(of_section.filter(|color| *color != Color32::PLACEHOLDER)).unwrap_or(text.fallback_color);
                out.push((text.galley.text().to_owned(), Rect::from_min_size(text.pos, text.galley.size()).intersect(clip), color));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|shape| walk(&shape.shape, shape.clip_rect, &mut out));
    out
}

fn dialog(h: &App) -> Rect {
    h.get_by_role(Role::Dialog).rect()
}

/// The WCAG contrast of two colours.
fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let part = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A bookmark's title is in the colour the file gives it while that can be read, and only as much lighter or darker as
/// it takes where it can't.
#[test]
fn a_document_colour_is_kept_where_it_reads() {
    let _gpu = crate::gpu();
    let outlined = pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R >>".to_vec(),
        b"<< /Type /Outlines /First 5 0 R /Last 6 0 R /Count 2 >>".to_vec(),
        b"<< /Title (Dark blue) /Parent 4 0 R /Next 6 0 R /Dest [3 0 R /Fit] /C [0 0 0.4] >>".to_vec(),
        b"<< /Title (Pale yellow) /Parent 4 0 R /Prev 5 0 R /Dest [3 0 R /Fit] /C [1 1 0.8] >>".to_vec(),
    ]);
    let (blue, yellow) = (Color32::from_rgb(0, 0, 102), Color32::from_rgb(255, 255, 204));
    for (theme, kept, kept_colour, changed, changed_colour) in
        [("light", "Dark blue", blue, "Pale yellow", yellow), ("dark", "Pale yellow", yellow, "Dark blue", blue)]
    {
        let mut h = harness(outlined.clone(), move |app, ctx| {
            app.set_option(ctx, "theme", theme).unwrap();
            app.set_option(ctx, "panel", "bookmarks").unwrap();
        });
        h.run_steps(4);
        let title = |h: &App, text: &str| drawn(h).into_iter().find(|(t, ..)| t == text).unwrap_or_else(|| panic!("{text} is drawn"));
        assert_eq!(title(&h, kept).2, kept_colour, "{theme}: {kept} reads as it is");
        let (_, place, colour) = title(&h, changed);
        assert_ne!(colour, changed_colour, "{theme}: {changed} does not");
        let picture = h.render().expect("renders");
        let [r, g, b, _] = picture.get_pixel((place.right() + 12.0) as u32, place.center().y as u32).0;
        let ground = Color32::from_rgb(r, g, b);
        assert!(contrast(colour, ground) >= 3.0, "{theme}: {changed} is {colour:?} on {ground:?}");
        assert!(contrast(colour, ground) > contrast(changed_colour, ground));
    }
}

/// The values of Document Properties are in one column, the fields to type in too, and a long one takes the lines it needs.
#[test]
fn document_properties_values_line_up_and_long_fields_wrap() {
    let producer = "A Producer With A Very Long Name That Goes On And On And Lists Every Library It Was Built With, Among Them ".repeat(6);
    let mut h = harness(numbered_pages(2), |_, _| {});
    let ctx = h.ctx.clone();
    for (key, value) in [("Producer", producer.trim_end()), ("Creator", "Writer")] {
        assert!(h.state_mut().apply_edit(&ctx, Edit::SetInfo { key: key.into(), value: value.into() }));
    }
    h.set_option("dialog", "properties").unwrap();
    h.run_steps(6);
    let window = dialog(&h);
    let texts: Vec<_> = drawn(&h).into_iter().filter(|(_, place, _)| place.is_positive() && window.expand(1.0).contains_rect(*place)).collect();
    let place = |text: &str| texts.iter().find(|(t, ..)| t.starts_with(text)).unwrap_or_else(|| panic!("{text} in {texts:?}")).1;
    let column = place("doc.pdf").left();
    assert!((place("Writer").left() - column).abs() < 1.0, "the values start at {column} and {}", place("Writer").left());
    let fields: Vec<Rect> = ["Title", "Author", "Subject", "Keywords"]
        .into_iter()
        .map(|label| {
            let named = |n: &egui_kittest::Node<'_>| n.accesskit_node().label().is_some_and(|l| l.starts_with(label));
            let field = h.get_by_role(Role::Dialog).query_all_by(|n| matches!(n.role(), Role::TextInput | Role::MultilineTextInput)).find(named);
            field.unwrap_or_else(|| panic!("no field {label}")).rect()
        })
        .collect();
    let first = fields[0];
    assert!(fields.iter().all(|field| (field.left() - first.left()).abs() < 1.0 && (field.right() - first.right()).abs() < 1.0), "{fields:?}");
    assert!(first.left() <= column && column - first.left() < 16.0, "the fields start with the values: {fields:?}, {column}");
    let long = place("A Producer");
    assert!(long.left() >= window.left() + 8.0 && long.right() <= window.right() - 8.0, "{long:?} in {window:?}");
    assert!((long.left() - column).abs() < 1.0, "beside its label, as the others: {long:?}, {column}");
    let line = place("Writer").height();
    let shown = h.query_all_by(|n| n.value().is_some_and(|value| value == producer.trim_end())).map(|n| n.rect()).next().expect("the producer");
    assert!(shown.height() > 6.0 * line && shown.contains_rect(long), "all of its lines show: {shown:?} for {long:?}, a line is {line}");
}

/// The sizes and shares of the space audit end where their headers end.
#[test]
fn space_audit_numbers_line_up_under_their_headers() {
    let mut h = harness(numbered_pages(5), |app, ctx| app.set_option(ctx, "dialog", "space-audit").unwrap());
    crate::support::wait_until(&mut h, "the space audit", |app| app.space_audit.read().is_ok_and(|rows| !rows.is_empty()));
    h.run_steps(4);
    let window = dialog(&h);
    let texts: Vec<_> = drawn(&h).into_iter().filter(|(_, place, _)| place.is_positive() && window.contains_rect(*place)).collect();
    let shares: Vec<Rect> = texts.iter().filter(|(text, ..)| text.ends_with('%')).map(|(_, place, _)| *place).collect();
    assert!(shares.len() >= 3, "{texts:?}");
    let right = shares[0].right();
    assert!(shares.iter().all(|place| (place.right() - right).abs() < 1.0), "the shares end at {shares:?}");
    let top = shares.iter().map(|place| place.top()).fold(f32::INFINITY, f32::min);
    // The columns' headers are the row of texts above the first share.
    let above = |place: &Rect| place.bottom() <= top + 2.0 && place.bottom() > top - 40.0;
    let header =
        texts.iter().filter(|(_, place, _)| above(place)).map(|(text, place, _)| (text, *place)).max_by(|a, b| a.1.right().total_cmp(&b.1.right()));
    let (name, header) = header.expect("the table has headers");
    assert!((header.right() - right).abs() < 3.0, "{name:?} ends at {}, its numbers at {right}", header.right());
    // And so do the sizes, in the column before.
    let sizes: Vec<Rect> = shares
        .iter()
        .filter_map(|share| {
            let row = texts.iter().filter(|(_, place, _)| (place.center().y - share.center().y).abs() < 3.0 && place.right() < share.left());
            row.map(|(_, place, _)| *place).max_by(|a, b| a.right().total_cmp(&b.right()))
        })
        .collect();
    assert_eq!(sizes.len(), shares.len());
    assert!(sizes.iter().all(|place| (place.right() - sizes[0].right()).abs() < 1.0), "the sizes end at {sizes:?}");
}

/// A recognized word in the first line of a page.
fn word(text: &str) -> PlacedWord {
    PlacedWord { text: text.into(), origin: [20.0, 150.0], across: [60.0, 0.0], up: [0.0, 14.0], confidence: Some(40.0), source: "ocrs".into() }
}

/// Correct recognized text is a screen in the window, whose title bar, ribbon and status bar stay; it shows the page
/// that was read, and leaving it brings the document back.
#[test]
fn correct_recognized_text_keeps_the_chrome_and_shows_the_page() {
    let mut h = harness(numbered_pages(3), |_, _| {});
    let tabs = h.get_by_role_and_label(Role::TabList, "Tools").rect();
    assert!(h.execute("ocr.correct"));
    h.run_steps(4);
    assert!(h.query_by_label("Run OCR").is_some());
    assert_eq!(h.get_by_role_and_label(Role::TabList, "Tools").rect(), tabs, "the ribbon stays");
    assert!(h.query_by_role_and_label(Role::Group, "Title Bar").is_some(), "and the title bar");
    review(&mut h, 1);
    let field = h.query_all_by_value("Helo").next().is_some() || h.query_by_label_contains("Helo").is_some();
    assert!(field, "the words of the page are there to correct");
    h.get_by_label("Reject").click();
    h.run_steps(4);
    h.get_by_label("Exit").click();
    h.run_steps(4);
    assert!(h.query_by_label("Run OCR").is_none());
    assert!(h.state().views[0].page_screen_rect(0).is_some(), "the document is back");
}

/// Hands the screen what recognizing page `page` found, as the worker does.
fn review(h: &mut App, page: usize) {
    let app = h.state_mut();
    let id = app.active_ids().unwrap().1;
    let job = app.session.ocr_job(id, &[page], OcrSettings::default()).unwrap();
    let found = OcrPage { stacked: false, already_on_page: 0, page, words: vec![word("Helo")], skipped: None, notes: Vec::new() };
    app.ocr_verify.load(id, job.guard.clone(), vec![found]);
    h.run_steps(4);
}

/// The page the screen names is the one of the document, not the first of those that were read.
#[test]
fn page_indicator_numbers_pages_in_the_document() {
    let mut h = harness(numbered_pages(7), |_, _| {});
    assert!(h.execute("ocr.correct"));
    h.run_steps(4);
    review(&mut h, 4);
    let shown: Vec<String> = drawn(&h).into_iter().map(|(text, ..)| text).collect();
    let says = |page: &str| shown.iter().any(|text| text.contains(page));
    assert!(says("5 / 7") || says("5 of 7") || says("5/7"), "page 5 of 7 in {shown:?}");
    assert!(!says("1 / 7") && !says("1 of 7") && !says("1 / 1"), "{shown:?}");
}

/// The Close of Preferences is on screen, whole, however low the window is, without scrolling.
#[test]
fn ok_is_on_screen_without_scrolling_at_any_window_height() {
    for height in [1000.0, 700.0, 500.0, 420.0, 360.0] {
        let mut h = harness_at(vec2(1000.0, height), numbered_pages(1), |app, _| app.open_preferences());
        h.run_steps(4);
        crate::support::preferences_page(&mut h, "View");
        let close = close_button(&h);
        assert!(h.ctx.content_rect().contains_rect(close), "in {height}: {close:?}");
    }
}

/// The button of the open window that closes it.
fn close_button(h: &App) -> Rect {
    h.get_by_role(Role::Dialog).query_all_by_role_and_label(Role::Button, "Close").next().expect("the window has a Close").rect()
}

/// In a low window the settings scroll above that button, down to the last, and it closes the window.
#[test]
fn ok_closes_the_dialog_in_a_short_window_and_the_settings_still_scroll() {
    let mut h = harness_at(vec2(1000.0, 420.0), numbered_pages(1), |app, _| app.open_preferences());
    h.run_steps(4);
    crate::support::preferences_page(&mut h, "View");
    let (window, close) = (dialog(&h), close_button(&h));
    let rows = |h: &App| {
        let kinds = [Role::CheckBox, Role::Switch, Role::ComboBox, Role::SpinButton, Role::RadioGroup];
        h.get_by_role(Role::Dialog).query_all_by(move |n| kinds.contains(&n.role())).map(|n| n.rect()).collect::<Vec<_>>()
    };
    let last = rows(&h).into_iter().max_by(|a, b| a.bottom().total_cmp(&b.bottom())).expect("the page has settings");
    let first = rows(&h).into_iter().min_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    assert!(last.bottom() > window.bottom(), "they are more than fit: {last:?} in {window:?}");
    for _ in 0..40 {
        crate::support::drive::wheel_over(&mut h, window, -120.0);
    }
    let now = rows(&h);
    let end = now.iter().map(|r| r.bottom()).fold(f32::NEG_INFINITY, f32::max);
    assert!(end <= window.bottom() + 1.0, "the last can be reached: {end} in {window:?}");
    assert!(now.iter().all(|r| r.top() < first.top() || r.height() == 0.0 || *r != first), "they scrolled");
    assert_eq!(close_button(&h), close, "the button stands still");
    crate::support::input::click_at(&mut h, close.center(), crate::support::input::Button::Primary);
    h.run_steps(4);
    assert!(h.query_by_role(Role::Dialog).is_none());
}

/// Full screen with Fill screen on: the page goes from edge to edge, with nothing of the window and no margin round it.
#[test]
fn full_screen_fills_the_screen_edge_to_edge() {
    for (w, h) in [(1400.0, 900.0), (900.0, 1400.0)] {
        let page = pdf_of(&[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 400] >>".to_vec(),
        ]);
        let mut h = harness_at(vec2(w, h), page, |_, _| {});
        h.press_full_screen();
        h.run_steps(10);
        assert!(h.state().full_screen());
        let screen = h.ctx.content_rect();
        assert_eq!(h.state().views[0].viewport_rect(), screen, "the page area is the screen");
        let page = h.state().views[0].page_screen_rect(0).expect("the page shows");
        let (across, down) = ((page.width() - screen.width()).abs(), (page.height() - screen.height()).abs());
        assert!(across.min(down) < 1.5, "{page:?} touches two edges of {screen:?}");
        assert!(page.width() <= screen.width() + 1.0 && page.height() <= screen.height() + 1.0, "and is whole");
        assert!((page.center() - screen.center()).length() < 1.5, "in the middle");
    }
}

/// The keys written beside the commands are named as the language and the system name them.
#[test]
fn localized_shortcut_labels_follow_language_and_platform() {
    if skip_without_catalogs("localized_shortcut_labels_follow_language_and_platform") {
        return;
    }
    // The keys the window of shortcuts lists.
    let listed = |os: Os, language: &str| {
        let mut h = harness(numbered_pages(1), |_, _| {});
        halopdf_ui::testing::windows::set_os(&h.ctx, os);
        h.set_option("language", language).unwrap();
        h.run_steps(4);
        assert!(h.execute("help.shortcuts"));
        h.run_steps(6);
        drawn(&h).into_iter().map(|(text, ..)| text).collect::<Vec<_>>()
    };
    let any = |texts: &[String], part: &str| texts.iter().any(|text| text.contains(part));
    for language in ["en", "zh-hans"] {
        if skip_without_glyphs("localized_shortcut_labels_follow_language_and_platform", language, "⇧⌘") {
            continue;
        }
        let (windows, mac) = (listed(Os::Windows, language), listed(Os::Mac, language));
        assert!(any(&windows, "Ctrl+") && !any(&windows, "⌘"), "{language}: {windows:?}");
        assert!(any(&mac, "⌘") && !any(&mac, "Ctrl+"), "{language}: {mac:?}");
    }
}

/// Right-to-left names are laid out from the right, also where Latin letters or a sign stands in them.
#[test]
fn arabic_ui_labels_use_an_explicit_paragraph_direction() {
    let name = "arabic_ui_labels_use_an_explicit_paragraph_direction";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "ar", "") {
        return;
    }
    let mut h = harness(numbered_pages(1), |_, _| {});
    let ltr = h.get_by_role_and_label(Role::TabList, "Tools").rect();
    let first = |h: &App, list: Rect| {
        let mut tabs: Vec<(f32, String)> = h
            .query_all_by_role(Role::Tab)
            .filter(|n| list.contains_rect(n.rect()))
            .filter_map(|n| Some((n.rect().left(), n.accesskit_node().label()?)))
            .collect();
        tabs.sort_by(|a, b| a.0.total_cmp(&b.0));
        tabs
    };
    let english = first(&h, ltr);
    h.set_option("language", "ar").unwrap();
    h.run_steps(6);
    let arabic = first(&h, h.ctx.content_rect());
    assert!(arabic.len() >= english.len());
    // The strip is mirrored: its first tab (Home) is the rightmost.
    let home = halopdf_ui_egui::i18n::tr(halopdf_ui_egui::i18n::Lang::from_code("ar").expect("Arabic"), "Home");
    let ribbon: Vec<&(f32, String)> = arabic.iter().filter(|(_, label)| label.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c))).collect();
    assert_eq!(ribbon.last().map(|(_, label)| label.as_str()), Some(home), "{ribbon:?}");
    // A name with a Latin part, laid out by egui as the app hands it over.
    let arabic_texts: Vec<_> = drawn(&h).into_iter().filter(|(text, ..)| text.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c))).collect();
    assert!(arabic_texts.len() > 5);
}

/// The Search of the title bar has room for its word and its keys, in the languages with the longest names for them.
#[test]
fn search_placeholder_never_overlaps_the_shortcut() {
    if skip_without_catalogs("search_placeholder_never_overlaps_the_shortcut") {
        return;
    }
    for language in ["en", "de", "fr", "es", "hu", "zh-hans"] {
        if skip_without_glyphs("search_placeholder_never_overlaps_the_shortcut", language, "") {
            continue;
        }
        for width in [1400.0, 900.0] {
            let mut h = harness_at(vec2(width, 900.0), numbered_pages(1), |_, _| {});
            h.ctx.set_os(OperatingSystem::Windows);
            h.set_option("language", language).unwrap();
            h.run_steps(5);
            let bar = h.ctx.content_rect().with_max_y(44.0);
            let texts: Vec<_> =
                drawn(&h).into_iter().filter(|(text, place, _)| !text.is_empty() && place.is_positive() && bar.contains_rect(*place)).collect();
            for (i, (a, first, _)) in texts.iter().enumerate() {
                for (b, second, _) in &texts[i + 1..] {
                    let both = first.intersect(*second);
                    assert!(!both.is_positive() || both.width() < 1.0, "{language} at {width}: {a:?} {first:?} runs into {b:?} {second:?}");
                }
            }
        }
    }
}

/// Header and footer on all pages, a range, the odd and the even ones: the pages chosen are the pages that get it.
#[test]
fn page_range_scopes_pick_pages_then_apply_the_subset() {
    use halopdf_pages::ui::PageRangeOptions;
    use halopdf_pages::{PageRange, PageScope, Subset};
    let range = |from: usize, to: usize| PageRange { scope: PageScope::Range, from, to: Some(to), subset: Subset::All };
    let cases = [
        (PageRange::default(), vec![0, 1, 2, 3, 4, 5]),
        (PageRange { subset: Subset::Odd, ..PageRange::default() }, vec![0, 2, 4]),
        (PageRange { subset: Subset::Even, ..PageRange::default() }, vec![1, 3, 5]),
        (range(2, 5), vec![1, 2, 3, 4]),
        (PageRange { subset: Subset::Odd, ..range(2, 5) }, vec![2, 4]),
        (PageRange { subset: Subset::Even, ..range(2, 5) }, vec![1, 3]),
    ];
    for (picked, pages) in cases {
        let mut h = harness(numbered_pages(6), |_, _| {});
        assert!(h.execute("edit.header_footer"));
        h.run_steps(4);
        let ctx = h.ctx.clone();
        let id = h.state().dialogs.open_dialogs().last().expect("the window is open").id;
        for (key, value) in
            [("hf.text.1", serde_json::json!("Draft")), ("range", serde_json::to_value(PageRangeOptions::field_value(&picked)).unwrap())]
        {
            h.state_mut().dialogs.set_json_field(&ctx, id, key, value).unwrap_or_else(|e| panic!("{key}: {e}"));
            h.run_steps(2);
        }
        h.state_mut().dialogs.confirm_by_id(&ctx, id);
        h.run_steps(5);
        let app = h.state();
        let headers = app.session.get(app.views[0].id).unwrap().header_footers();
        assert_eq!(headers.iter().map(|header| header.pages.clone()).collect::<Vec<_>>(), [pages], "{picked:?}");
        assert_eq!(app.session.get(app.views[0].id).unwrap().marks(), [MarkKind::HeaderFooter]);
    }
}
