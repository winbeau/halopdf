//! The U1 sample sheet: every base component of the Word-for-Mac look in one page, light or dark, with disabled and
//! keyboard-focus states (docs/refactor/35-office-ui.md). Headless, as `shot`.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example u1_sheet -- out-light.png --theme light
//! cargo run -p halopdf-ui-egui --example u1_sheet -- out-dark.png --theme dark
//! ```
//!
//! The two-tone icons are placeholders drawn here (an outline over a filled shape of the same outline), standing in
//! for the Fluent icons U2 installs; the full-colour ones are the originals in `assets/icons/own/`.

use egui::Ui;
use egui_kittest::Harness;
use halopdf_behavior::IconId;
use halopdf_menu::ribbon::{SmallRows, small_rows};
use halopdf_menu::{Ribbon, RibbonGroup, RibbonRow, RibbonTab};
use halopdf_theme::ModeChoice;
use halopdf_theme::variant::Variant;
use halopdf_ui::buttons::{Arrangement, Button, SplitButton, ToggleButton};
use halopdf_ui::choice::{Checkbox, Radio, RadioGroup, Segmented};
use halopdf_ui::contract::{Bind, Entry, Gap, Pad, PadEdges, Props as _, Show as _, ShowContainer as _, Sizing};
use halopdf_ui::dialog::{DialogFrame, dialog_card};
use halopdf_ui::display::Text;
use halopdf_ui::form::{Field, FieldGroup};
use halopdf_ui::layout_components::{Row, Stack};
use halopdf_ui::pickers::Select;
use halopdf_ui::primitives::{AppIcons, IconTone, register_app_icons};
use halopdf_ui::sections::{DialogRole, FooterBar, FooterButton};
use halopdf_ui::style::SurfaceKind;
use halopdf_ui::text::NumberField;
use halopdf_ui::value_drag::Slider;

/// An outline: a page with a folded corner.
const PAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linejoin="round"><path d="M6 2.75h8l4.25 4.25v14.25H6z"/><path d="M14 2.75V7h4.25"/><path d="M8.75 12h6.5M8.75 15h6.5M8.75 18h4"/></svg>"##;
/// The page's fill layer: the same page, filled.
const PAGE_FILL: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 2.75h8l4.25 4.25v14.25H6z" fill="#000"/></svg>"##;
/// An outline: a plus in a circle.
const ADD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5"><circle cx="12" cy="12" r="8.75"/><path d="M12 8v8M8 12h8"/></svg>"##;
/// The plus's fill layer.
const ADD_FILL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.75" fill="#000"/></svg>"##;
/// An outline: a star.
const STAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linejoin="round"><path d="M12 3l2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8 6.6 19.7l1.1-6.1L3.2 9.4l6.1-.8z"/></svg>"##;
/// The star's fill layer.
const STAR_FILL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 3l2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8 6.6 19.7l1.1-6.1L3.2 9.4l6.1-.8z" fill="#000"/></svg>"##;
/// An outline: a bin.
const BIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linejoin="round"><path d="M4 6.5h16M9.5 6.5V4h5v2.5M6.5 6.5l1 14h9l1-14"/></svg>"##;
/// The bin's fill layer.
const BIN_FILL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6.5 6.5l1 14h9l1-14z" fill="#000"/></svg>"##;
/// An outline only: bold text, which has no fill layer.
const BOLD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linejoin="round"><path d="M7 4.5h6a3.5 3.5 0 0 1 0 7H7zM7 11.5h7a4 4 0 0 1 0 8H7z"/></svg>"##;

/// The placeholder two-tone set, as U2 will register the Fluent icons: the regular outlines, and their filled
/// drawings as fill layers in the theme's tones.
static TWO_TONE: AppIcons =
    AppIcons::new("u1-sample", None, &[("u1-page", PAGE), ("u1-add", ADD), ("u1-star", STAR), ("u1-bin", BIN), ("u1-bold", BOLD)]).with_fills(&[
        ("u1-page", IconTone::Fill, PAGE_FILL),
        ("u1-add", IconTone::Good, ADD_FILL),
        ("u1-star", IconTone::Warm, STAR_FILL),
        ("u1-bin", IconTone::Bad, BIN_FILL),
    ]);

/// The full-colour originals, drawn as they are (never tinted).
static COLOUR: AppIcons = AppIcons::new(
    "u1-colour",
    None,
    &[
        ("u1-word-pdf", include_bytes!("../../../assets/icons/own/conv-word-pdf.svg")),
        ("u1-pdf-img", include_bytes!("../../../assets/icons/own/conv-pdf-img.svg")),
        ("u1-redact", include_bytes!("../../../assets/icons/own/redact.svg")),
        ("u1-stamp", include_bytes!("../../../assets/icons/own/stamp.svg")),
    ],
)
.with_dark(&[
    ("u1-word-pdf", include_bytes!("../../../assets/icons/own/dark/conv-word-pdf.svg")),
    ("u1-pdf-img", include_bytes!("../../../assets/icons/own/dark/conv-pdf-img.svg")),
    ("u1-redact", include_bytes!("../../../assets/icons/own/dark/redact.svg")),
    ("u1-stamp", include_bytes!("../../../assets/icons/own/dark/stamp.svg")),
])
.in_colour();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Tab {
    #[default]
    Home,
    Insert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pick {
    One,
    Two,
    Three,
}

/// The sheet's own state: every control's value.
struct Sheet {
    mode: ModeChoice,
    toggle: bool,
    check: bool,
    radio: Pick,
    segment: Pick,
    select: Pick,
    number: Option<f64>,
    slider: f64,
}

impl eframe::App for Sheet {
    fn raw_input_hook(&mut self, ctx: &egui::Context, _raw: &mut egui::RawInput) {
        let mode = self.mode;
        halopdf_ui::shell::embed::before_input(ctx, |_| halopdf_ui::runtime::frame::FrameInput::new(halopdf_ui_egui::app_root_env(mode)));
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        halopdf_ui::shell::embed::logic(ctx, || halopdf_ui::shell::embed::CloseDecision::Close);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        halopdf_ui::shell::embed::before_ui(ui.ctx(), frame);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            // The window's light grey (dark grey in dark mode) behind everything, as the app's chrome.
            let ground = Stack::new().surface(SurfaceKind::Background).sizing(Sizing::Fill).pad(Pad::Regular).gap(Gap::Section);
            ground.show(ui, |ui, _| {
                // The tabs stand directly over the card, as in the app.
                Stack::new().gap(Gap::None).fill_width().show(ui, |ui, _| ribbon(ui));
                Row::new().gap(Gap::Section).show(ui, |ui, _| {
                    Stack::new().gap(Gap::Section).show(ui, |ui, _| {
                        self.buttons(ui);
                        self.choices(ui);
                        icons(ui);
                    });
                    // Room around the frame, so its shadow shows whole.
                    Stack::new().pad(Pad::Regular).show(ui, |ui, _| self.dialog(ui));
                });
            });
        });
    }
}

/// A caption over a row of samples.
fn caption(ui: &mut Ui, text: &str) {
    Text::new(text.to_owned()).show(ui);
}

/// A group padded at its sides as the app's ribbon pads its groups.
fn group(row: &mut RibbonRow<'_>, key: &'static str, title: &'static str, icon: &'static str, mut body: impl FnMut(&mut Ui)) {
    row.group(RibbonGroup::new(key, title, IconId::new(icon).into()), |ui| {
        Row::new().pad(Pad::Control).pad_edges(PadEdges::Inline).gap(Gap::Row).sizing(Sizing::FillHeight).show(ui, |ui, _| body(ui));
    });
}

/// The ribbon: a white card of untitled groups with large two-tone buttons, a large split button, and small buttons
/// in three rows and in two.
fn ribbon(ui: &mut Ui) {
    let tabs = [RibbonTab::new(Tab::Home, "Home"), RibbonTab::new(Tab::Insert, "Insert")];
    Ribbon::new("Tools", &tabs, Bind::given(Tab::Home)).look(halopdf_ui_egui::RIBBON_LOOK).launcher_icon(IconId::new("chevron_down")).show(
        ui,
        |row, _| {
            group(row, "sheet.large", "Large buttons", "u1-page", |ui| {
                Button::new("New page").icon(IconId::new("u1-page")).arrangement(Arrangement::Stacked).show(ui);
                Button::new("Add files").icon(IconId::new("u1-add")).arrangement(Arrangement::Stacked).show(ui);
                Button::new("Favourites").icon(IconId::new("u1-star")).arrangement(Arrangement::Stacked).show(ui);
                Button::new("Delete pages").icon(IconId::new("u1-bin")).arrangement(Arrangement::Stacked).enabled(false).show(ui);
            });
            group(row, "sheet.split", "Split buttons", "u1-page", |ui| {
                let entries = [Entry::new(Pick::One, "Word"), Entry::new(Pick::Two, "Image")];
                SplitButton::new("Convert to Word", &entries)
                    .arrow_label("More conversions")
                    .icon(IconId::new("u1-word-pdf"))
                    .arrangement(Arrangement::Stacked)
                    .show(ui);
                Button::new("Redact").icon(IconId::new("u1-redact")).arrangement(Arrangement::Stacked).show(ui);
                Button::new("Stamp").icon(IconId::new("u1-stamp")).arrangement(Arrangement::Stacked).enabled(false).show(ui);
            });
            group(row, "sheet.three", "Three rows", "u1-page", |ui| {
                small_rows(ui, SmallRows::Three, |ui| {
                    Button::new("Insert page").icon(IconId::new("u1-page")).arrangement(Arrangement::Inline).show(ui);
                    Button::new("Add bookmark").icon(IconId::new("u1-add")).arrangement(Arrangement::Inline).show(ui);
                    Button::new("Clear marks").icon(IconId::new("u1-bin")).arrangement(Arrangement::Inline).show(ui);
                });
            });
            group(row, "sheet.two", "Two rows", "u1-bold", |ui| {
                small_rows(ui, SmallRows::Two, |ui| {
                    Row::new().show(ui, |ui, _| {
                        ToggleButton::new("Bold", Bind::given(true)).icon(IconId::new("u1-bold")).show(ui);
                        Button::new("Star").icon(IconId::new("u1-star")).show(ui);
                    });
                    Row::new().show(ui, |ui, _| {
                        ToggleButton::new("Bold", Bind::given(false)).icon(IconId::new("u1-bold")).show(ui);
                        Button::new("Delete").icon(IconId::new("u1-bin")).enabled(false).show(ui);
                    });
                });
            });
        },
    );
}

impl Sheet {
    /// Plain, default and toggle buttons and split buttons, each enabled and disabled.
    fn buttons(&mut self, ui: &mut Ui) {
        Stack::new().gap(Gap::Stack).show(ui, |ui, _| {
            caption(ui, "Buttons: plain, default, toggle (off, on), split; the second row disabled");
            Row::new().gap(Gap::Row).show(ui, |ui, _| {
                Button::new("Plain").variant(Variant::SECONDARY).show(ui);
                Button::new("Default").variant(Variant::PRIMARY).show(ui);
                ToggleButton::new("Toggle", Bind::given(false)).show(ui);
                ToggleButton::new("Toggle", Bind::bound(&mut self.toggle)).show(ui);
                let entries = [Entry::new(Pick::One, "One"), Entry::new(Pick::Two, "Two")];
                SplitButton::new("Split", &entries).arrow_label("More").icon(IconId::new("u1-page")).show(ui);
            });
            Row::new().gap(Gap::Row).show(ui, |ui, _| {
                Button::new("Plain").variant(Variant::SECONDARY).enabled(false).show(ui);
                Button::new("Default").variant(Variant::PRIMARY).enabled(false).show(ui);
                ToggleButton::new("Toggle", Bind::given(false)).enabled(false).show(ui);
                ToggleButton::new("Toggle", Bind::given(true)).enabled(false).show(ui);
                let entries = [Entry::new(Pick::One, "One"), Entry::new(Pick::Two, "Two")];
                SplitButton::new("Split", &entries).arrow_label("More").icon(IconId::new("u1-page")).enabled(false).show(ui);
            });
        });
    }

    /// The pop-up button, the stepper number field, the slider, check boxes, radio buttons and the segmented control.
    fn choices(&mut self, ui: &mut Ui) {
        let picks = [Entry::new(Pick::One, "Letter"), Entry::new(Pick::Two, "A4"), Entry::new(Pick::Three, "Legal")];
        Stack::new().gap(Gap::Stack).show(ui, |ui, _| {
            caption(ui, "Pop-up button, stepper, slider; check boxes, radio buttons, segmented control");
            Row::new().gap(Gap::Row).show(ui, |ui, _| {
                Select::new("Paper", Bind::bound(&mut self.select), &picks).show(ui);
                Select::new("Paper", Bind::given(Pick::Two), &picks).enabled(false).show(ui);
                NumberField::new("Copies", Bind::bound(&mut self.number)).range(1.0..=99.0).steppers(true).show(ui);
                NumberField::new("Copies", Bind::given(Some(2.0))).range(1.0..=99.0).steppers(true).enabled(false).show(ui);
            });
            Row::new().gap(Gap::Row).show(ui, |ui, _| {
                Slider::new(Bind::bound(&mut self.slider), 0.0..=100.0).label("Scale").show(ui);
                Slider::new(Bind::given(30.0), 0.0..=100.0).label("Scale").enabled(false).show(ui);
            });
            Row::new().gap(Gap::CardColumn).show(ui, |ui, _| {
                Checkbox::new(Bind::bound(&mut self.check)).label("Collate").show(ui);
                Checkbox::new(Bind::given(false)).label("Two-sided").show(ui);
                Checkbox::new(Bind::given(true)).label("Grey").enabled(false).show(ui);
                RadioGroup::new("Pages", Bind::bound(&mut self.radio)).show(ui, |ui, _| {
                    Row::new().gap(Gap::CardColumn).show(ui, |ui, _| {
                        Radio::new(Pick::One).label("All").show(ui);
                        Radio::new(Pick::Two).label("Current").show(ui);
                        Radio::new(Pick::Three).label("Range").enabled(false).show(ui);
                    });
                });
            });
            Row::new().gap(Gap::Section).show(ui, |ui, _| {
                let parts = [Entry::new(Pick::One, "Layout"), Entry::new(Pick::Two, "Paper"), Entry::new(Pick::Three, "Colour")];
                Segmented::new("Section", Bind::bound(&mut self.segment), &parts).show(ui);
                Segmented::new("Section", Bind::given(Pick::One), &parts).enabled(false).show(ui);
            });
        });
    }

    /// A dialog frame: the bold grey title over its rule, the content on grey cards, and the foot with Help on the
    /// left and Cancel and the default button on the right.
    fn dialog(&mut self, ui: &mut Ui) {
        let printers = [Entry::new(Pick::One, "Office printer"), Entry::new(Pick::Two, "Save as PDF")];
        let presets = [Entry::new(Pick::One, "Default settings"), Entry::new(Pick::Two, "Two-sided")];
        DialogFrame::new("Print")
            .footer(|ui, _| {
                Button::new("Help").variant(Variant::SECONDARY).show(ui);
                Button::new("PDF").variant(Variant::SECONDARY).show(ui);
                FooterBar::buttons([FooterButton::new("Cancel", DialogRole::Cancel), FooterButton::new("Print", DialogRole::Accept)]).show_footer(ui);
            })
            .show(ui, |ui, _| {
                dialog_card(ui, |ui, _| {
                    FieldGroup::new("Destination").show(ui, |ui, _| {
                        Field::new("Printer").show(ui, |ui, _| {
                            Select::new("Printer", Bind::given(Pick::One), &printers).show(ui);
                        });
                        Field::new("Presets").show(ui, |ui, _| {
                            Select::new("Presets", Bind::given(Pick::One), &presets).show(ui);
                        });
                    });
                });
                dialog_card(ui, |ui, _| {
                    Field::new("Copies").show(ui, |ui, _| {
                        NumberField::new("Copies", Bind::given(Some(1.0))).range(1.0..=99.0).steppers(true).show(ui);
                    });
                    Checkbox::new(Bind::given(true)).label("Collate").show(ui);
                    RadioGroup::new("Pages", Bind::given(Pick::One)).show(ui, |ui, _| {
                        Radio::new(Pick::One).label("All pages").show(ui);
                        Radio::new(Pick::Two).label("Current page").show(ui);
                    });
                });
            });
    }
}

/// The icons: two-tone in each fill tone, an outline-only one, and full-colour originals, enabled and disabled.
fn icons(ui: &mut Ui) {
    Stack::new().gap(Gap::Stack).show(ui, |ui, _| {
        caption(ui, "Icons: two-tone (blue, green, orange, red fills), outline only, full colour; the second row disabled");
        for enabled in [true, false] {
            Row::new().gap(Gap::Row).show(ui, |ui, _| {
                for name in ["u1-page", "u1-add", "u1-star", "u1-bin", "u1-bold", "u1-word-pdf", "u1-pdf-img", "u1-redact", "u1-stamp"] {
                    Button::new(name.trim_start_matches("u1-").to_owned())
                        .icon(IconId::new(name))
                        .arrangement(Arrangement::Stacked)
                        .variant(Variant::GHOST)
                        .enabled(enabled)
                        .show(ui);
                }
            });
        }
    });
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage: u1_sheet <out.png> [--theme light|dark] [--size WxH] [--focus N]")?;
    let (mut mode, mut size, mut focus) = (ModeChoice::Light, egui::vec2(1280.0, 640.0), 2usize);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--theme" => mode = if args.next().is_some_and(|v| v == "dark") { ModeChoice::Dark } else { ModeChoice::Light },
            "--size" => {
                let v = args.next().unwrap_or_default();
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "--focus" => focus = args.next().and_then(|v| v.parse().ok()).ok_or("bad --focus")?,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    register_app_icons(&TWO_TONE);
    register_app_icons(&COLOUR);
    let mut harness = Harness::builder().with_size(size).with_pixels_per_point(2.0).build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        Sheet { mode, toggle: true, check: true, radio: Pick::One, segment: Pick::Two, select: Pick::One, number: Some(1.0), slider: 60.0 }
    });
    harness.run_steps(6);
    // Keyboard focus on the `focus`-th stop, so its focus ring shows.
    for _ in 0..focus {
        harness.key_press(egui::Key::Tab);
        harness.run_steps(1);
    }
    harness.run_steps(4);
    let image = harness.render()?;
    let (w, h) = (image.width(), image.height());
    let picture =
        halopdf_image_codecs::Image::from_u8(w, h, halopdf_image_codecs::ChannelLayout::Rgba, image.into_raw()).map_err(|e| e.to_string())?;
    let encoded = halopdf_image_codecs::encode(&picture, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&out, encoded).map_err(|e| e.to_string())?;
    eprintln!("u1_sheet: wrote {out} ({w}×{h})");
    Ok(())
}
