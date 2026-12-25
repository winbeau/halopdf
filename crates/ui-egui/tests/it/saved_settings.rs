//! A settings file that an earlier build wrote reads whole, whatever crates its types are in by now: `data/settings-before-crates-ui.toml`
//! is a `config.toml` of the build of 24 December 2026, before the interface components moved to `crates/ui`.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use halopdf_behavior::ColumnKey;
use halopdf_review::SavedSignature;
use halopdf_settings::{Location, OpenOptions, SettingsStore};
use halopdf_theme::{ModeChoice, MotionChoice};
use halopdf_ui_egui::HaloPdfApp;
use halopdf_ui_egui::settings::HaloPdfSettings;

const WRITTEN: &str = include_str!("../data/settings-before-crates-ui.toml");
/// Where the edge of the navigation pane stood when the file was written, in points; a new window has it at 286.
const DIVIDER: f32 = 344.0;

type App = Harness<'static, HaloPdfApp>;

/// The app with a one-page document and the bookmarks open.
fn harness(setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> App {
    let page = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >> endobj
trailer << /Root 1 0 R >>
%%EOF";
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "doc.pdf", None, page.to_vec()).unwrap();
        app.set_option(&cc.egui_ctx, "panel", "bookmarks").unwrap();
        setup(&mut app);
        app
    });
    h.run_steps(6);
    h
}

/// The edge of the navigation pane.
fn divider_x(h: &App) -> f32 {
    let pane = h.get_by_label("This document has no bookmarks.").rect().right();
    h.get_all_by_label("Resize panels").map(|n| n.rect().center().x).filter(|x| *x > pane).min_by(f32::total_cmp).expect("the pane has an edge")
}

/// The settings in a file, without the version the store adds.
fn table(text: &str) -> toml::Table {
    let mut table: toml::Table = text.parse().unwrap();
    table.remove("schema_version");
    table
}

#[test]
fn a_settings_file_from_before_the_components_moved_reads_whole() {
    let dir = std::env::temp_dir().join(format!("halopdf-saved-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), WRITTEN).unwrap();
    let (store, report) = SettingsStore::<HaloPdfSettings>::open_with(OpenOptions::new(Location::Dir(dir.clone())));
    assert!(!report.has_problems(), "{report:?}");
    let read = store.get().clone();
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();

    // Nothing in the file is unknown or refused: written again, every value is there.
    assert_eq!(table(&toml::to_string(&read).unwrap()), table(WRITTEN));
    // The values whose types the components define.
    assert_eq!((read.layout.theme, read.layout.animation_effects), (Some(ModeChoice::Dark), Some(MotionChoice::Reduced)));
    let columns = read.layout.combine_columns.as_ref().unwrap();
    assert_eq!(columns.widths, [(ColumnKey::new("name"), 312.5), (ColumnKey::new("pages"), 90.0)]);
    assert_eq!(columns.hidden, [ColumnKey::new("warnings")]);
    let signatures = read.signature.signatures.as_ref().unwrap();
    assert_eq!(signatures.signature, Some(SavedSignature::Drawn(vec![vec![[0.125, 0.25], [0.5, 0.75]], vec![[0.625, 0.5]]])));
    assert_eq!(signatures.initials, Some(SavedSignature::Typed("WW".into())));

    // And the window comes back as it was left.
    let mut saved = read.clone();
    saved.view.ui_scale = None; // the points are those of the scale it was measured at
    let h = harness(move |app| app.apply_settings(&saved));
    assert!((divider_x(&h) - DIVIDER).abs() < 0.5, "the navigation pane keeps its width: its edge is at {}", divider_x(&h));
    let now = h.state().settings_snapshot();
    assert_eq!(now.dock, read.dock);
    assert_eq!(now.layout, read.layout);
    // The list of kept signatures, empty in the file, takes the drawn one up, as in every version that has the list.
    assert_eq!(now.signature.signatures, read.signature.signatures);
}
