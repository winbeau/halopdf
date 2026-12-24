//! The ribbon's tabs, as Word for Mac's: the text's own controls on Home, commands and not file handling, and every control
//! within reach at any width.

use egui::Rect;
use egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::{AddedContent, AddedText, Edit, StampKind, TextAlign};
use halopdf_ui_egui::comments::CommentTool;
use halopdf_ui_egui::{HaloPdfApp, QuickTool};

use crate::support::AppHarness as _;
use crate::support::apps::new_app;
use crate::support::fixtures::numbered_pages;
use crate::support::{ribbon_tab, skip_without_catalogs, skip_without_glyphs};

type App = Harness<'static, HaloPdfApp>;

/// The roles of what the tabs are made of; the samples of the gallery are radio buttons.
const CONTROLS: [Role; 4] = [Role::Button, Role::RadioButton, Role::ComboBox, Role::EditableComboBox];
const MENU_ROWS: [Role; 3] = [Role::MenuItem, Role::MenuItemCheckBox, Role::MenuItemRadio];
/// The tabs that are always there, with their names in the options.
const TABS: [(&str, &str); 8] = [
    ("Home", "home"),
    ("Insert", "insert"),
    ("Draw", "draw"),
    ("Layout", "layout"),
    ("Forms & Sign", "forms"),
    ("Review", "review"),
    ("Convert", "convert"),
    ("View", "view"),
];
const NO_TEXT: &str = "Choose Edit text and click the text to format, or select added text";

fn harness_at(size: egui::Vec2) -> App {
    harness_with(size, 0.25)
}

/// Frames `step` seconds apart; a double click needs them close together.
fn harness_with(size: egui::Vec2, step: f32) -> App {
    let mut h = Harness::builder().with_size(size).with_step_dt(step).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, numbered_pages(3)).unwrap();
        app
    });
    h.run_steps(4);
    h
}

fn harness() -> App {
    harness_at(egui::vec2(1600.0, 900.0))
}

/// The ribbon's card: from under its tabs, as high as a large button with its two lines.
fn card(h: &App) -> Rect {
    let strip = h.get_by_role_and_label(Role::TabList, "Tools").rect();
    Rect::from_min_max(egui::pos2(0.0, strip.bottom()), egui::pos2(h.ctx.content_rect().right(), strip.bottom() + 76.0))
}

/// The control of the ribbon called `name`; `None` when it isn't on the shown tab.
fn control<'h>(h: &'h App, name: &str) -> Option<egui_kittest::Node<'h>> {
    let (card, wanted) = (card(h), name.to_owned());
    h.query_all_by(move |n| n.label().as_deref() == Some(wanted.as_str()) && CONTROLS.contains(&n.role())).find(|n| card.contains(n.rect().center()))
}

fn get<'h>(h: &'h App, name: &str) -> egui_kittest::Node<'h> {
    control(h, name).unwrap_or_else(|| panic!("the ribbon has no {name:?}: {:?}", names(h)))
}

/// The names of the controls on the shown tab, from its start.
fn names(h: &App) -> Vec<String> {
    let card = card(h);
    let buttons = h.query_all_by(|n| CONTROLS.contains(&n.role()));
    let mut found: Vec<(f32, String)> =
        buttons.filter(|n| card.contains(n.rect().center())).filter_map(|n| Some((n.rect().left(), n.accesskit_node().label()?))).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

fn is_on(h: &App, name: &str) -> bool {
    get(h, name).accesskit_node().toggled() == Some(Toggled::True)
}

fn press(h: &mut App, name: &str) {
    get(h, name).click();
    h.run_steps(4);
}

/// Adds a line of text to the first page and selects it, as a click on it with Add text does.
fn select_added_text(h: &mut App) {
    let ctx = h.ctx.clone();
    let text = AddedText { rect: [20.0, 200.0, 180.0, 220.0], text: "Proof".into(), size: 12.0, ..Default::default() };
    assert!(h.state_mut().apply_edit(&ctx, Edit::AddText { page: 0, text }));
    h.state_mut().quick_tool = QuickTool::AddText;
    h.state_mut().views[0].session.content.selected = Some((0, 0));
    h.run_steps(4);
}

fn added_text(h: &App) -> AddedText {
    match &h.state().session.docs()[0].added()[0].content {
        AddedContent::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    }
}

fn undo_depth(h: &App) -> usize {
    h.state().session.docs()[0].undo_depth()
}

/// Home is for the text, not the file: opening, saving and printing are in the title bar and the File menu.
#[test]
fn the_tabs_have_words_groups_in_words_order() {
    let mut h = harness();
    let groups = |h: &App, wanted: &[&str]| -> Vec<String> {
        let card = card(h);
        let mut found: Vec<(f32, String)> = h
            .query_all_by_role(Role::Group)
            .filter(|n| card.contains(n.rect().center()))
            .filter_map(|n| Some((n.rect().left(), n.accesskit_node().label()?)))
            .filter(|(_, name)| wanted.contains(&name.as_str()))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, name)| name).collect()
    };
    for (tab, wanted) in [
        ("Home", &["Clipboard", "Font", "Paragraph", "Comments", "Tools", "Find"][..]),
        ("Insert", &["Pages", "Illustrations", "Links", "Comments", "Header and footer", "Appearance", "Sign"][..]),
        ("Draw", &["Pens", "Eraser", "Shapes", "Measure"][..]),
        ("Layout", &["Organize", "Page setup", "Pages", "Files"][..]),
        ("Forms & Sign", &["Forms", "Fill & Sign", "Certificates"][..]),
        ("Review", &["Comments", "Compare", "Redact", "Security", "Check document"][..]),
        ("Convert", &["Create PDF", "Export a PDF", "Recognize and compress"][..]),
        ("View", &["Display", "Zoom", "Show", "Window"][..]),
    ] {
        ribbon_tab(&h, tab).click();
        h.run_steps(4);
        assert_eq!(groups(&h, wanted), wanted, "{tab}");
    }
    ribbon_tab(&h, "Home").click();
    h.run_steps(4);
    for gone in ["Open", "Save", "Save as…", "Print", "Properties"] {
        assert!(control(&h, gone).is_none(), "{gone} is not on Home");
    }
}

#[test]
fn without_text_to_format_the_text_controls_are_off_and_say_what_to_do() {
    let mut h = harness();
    let controls = [
        "Font",
        "Font size",
        "Increase font size",
        "Decrease font size",
        "Bold",
        "Italic",
        "Underline",
        "Subscript",
        "Superscript",
        "Text color",
        "Align left",
        "Center",
        "Align right",
        "Justify",
        "Line spacing",
        "Paragraph spacing",
        "Character spacing",
    ];
    for name in controls {
        assert!(get(&h, name).accesskit_node().is_disabled(), "{name} has nothing to format");
    }
    h.hover_at(get(&h, "Bold").rect().center());
    h.run_steps(8);
    h.get_by_label_contains(NO_TEXT);
    // The rest of the tab works without text.
    for name in ["Edit text", "Select", "Hand", "Find", "Replace", "Yellow highlight"] {
        assert!(!get(&h, name).accesskit_node().is_disabled(), "{name}");
    }
}

/// Each control shows what the selected text has, and changes it as one step to undo.
#[test]
fn the_text_controls_show_and_change_the_selected_text() {
    let mut h = harness();
    select_added_text(&mut h);
    assert!(!is_on(&h, "Bold"));
    assert!(is_on(&h, "Align left") && !is_on(&h, "Center"));

    let depth = undo_depth(&h);
    press(&mut h, "Bold");
    assert!(added_text(&h).bold && is_on(&h, "Bold"));
    press(&mut h, "Italic");
    assert!(added_text(&h).italic && is_on(&h, "Italic"));
    press(&mut h, "Center");
    assert_eq!(added_text(&h).align, TextAlign::Center);
    assert!(is_on(&h, "Center") && !is_on(&h, "Align left"));
    press(&mut h, "Increase font size");
    assert_eq!(added_text(&h).size, 14.0, "the next size of the list");
    press(&mut h, "Decrease font size");
    press(&mut h, "Decrease font size");
    assert_eq!(added_text(&h).size, 11.0);
    assert_eq!(undo_depth(&h), depth + 6, "one step each");
    press(&mut h, "Bold");
    assert!(!added_text(&h).bold && !is_on(&h, "Bold"));

    // The title bar's Undo brings back what the control changed, and the control shows it.
    h.execute("edit.undo");
    h.run_steps(4);
    assert!(added_text(&h).bold);
}

#[test]
fn a_spacing_is_picked_from_a_menu_that_marks_the_one_in_use() {
    let mut h = harness();
    select_added_text(&mut h);
    press(&mut h, "Character spacing");
    let marked = |h: &App, name: &str| h.get_by_role_and_label(Role::MenuItemRadio, name).accesskit_node().toggled() == Some(Toggled::True);
    assert!(marked(&h, "0 pt") && !marked(&h, "2 pt"));
    h.get_by_role_and_label(Role::MenuItemRadio, "2 pt").click();
    h.run_steps(4);
    assert_eq!(added_text(&h).char_spacing, 2.0);
    press(&mut h, "Character spacing");
    assert!(marked(&h, "2 pt"));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // Added text has no line spacing yet, which its button says.
    assert!(get(&h, "Line spacing").accesskit_node().is_disabled());
    h.hover_at(get(&h, "Line spacing").rect().center());
    h.run_steps(8);
    h.get_by_label_contains("This isn't available for the selected text yet");
}

/// A sample of the gallery is a tool in its colour, or a stamp, taken in hand with one press.
#[test]
fn ready_made_comments_are_taken_in_hand() {
    let mut h = harness();
    press(&mut h, "Green highlight");
    assert_eq!(h.state().quick_tool, QuickTool::Comment(CommentTool::Highlight));
    let [r, g, b] = h.state().comment_prefs.style(CommentTool::Highlight).color;
    assert!(g > r && g > b, "green: {r} {g} {b}");
    press(&mut h, "Yellow highlight");
    let [r, _, b] = h.state().comment_prefs.style(CommentTool::Highlight).color;
    assert!(r > 0.9 && b < 0.5, "yellow");
    // More holds the rest.
    press(&mut h, "More");
    h.get_by_label("Approved stamp").click();
    h.run_steps(4);
    assert_eq!(h.state().quick_tool, QuickTool::Stamp(StampKind::Approved));
}

/// As the window narrows the gallery gives way first, then the large buttons, then whole groups; what a group no longer
/// shows is in its button's drop-down, and nothing is cut off.
#[test]
fn a_narrow_ribbon_gives_way_in_order_and_loses_nothing() {
    let wide = names(&harness());
    // A control of each group, which shows while the group is open.
    let groups = [("Clipboard", "Cut"), ("Font", "Bold"), ("Paragraph", "Justify"), ("Tools", "Select"), ("Find", "Replace")];
    // The first widths at which the gallery, a large button and a whole group have given way.
    let (mut gallery, mut large, mut group) = (0, 0, 0);
    for width in (560..=1600).rev().step_by(40) {
        let h = harness_at(egui::vec2(width as f32, 800.0));
        let ends = |name: &String| control(&h, name).map_or(0.0, |n| n.rect().right());
        let cut: Vec<String> = names(&h).into_iter().filter(|name| ends(name) > width as f32).collect();
        assert!(cut.is_empty(), "{width}: {cut:?} reach past the window");
        if gallery == 0 && control(&h, "Yellow highlight").is_none() {
            gallery = width;
        }
        if large == 0 && control(&h, "Edit text").is_none_or(|button| button.rect().height() < 40.0) {
            large = width;
        }
        if group == 0 && groups.iter().any(|(_, control_of)| control(&h, control_of).is_none()) {
            group = width;
        }
    }
    assert!(gallery >= large && large >= group && group > 0, "in order: gallery {gallery}, large buttons {large}, groups {group}");
    // At the narrowest every group opens, and together they hold every control of the wide ribbon.
    let mut h = harness_at(egui::vec2(560.0, 800.0));
    let mut found: Vec<String> = names(&h);
    for group in ["Clipboard", "Font", "Paragraph", "Comments", "Tools", "Find"] {
        let Some(button) = control(&h, group) else { continue };
        if button.accesskit_node().role() != Role::Button {
            continue;
        }
        button.click();
        h.run_steps(5);
        found.extend(h.query_all_by(|n| CONTROLS.contains(&n.role())).filter_map(|n| n.accesskit_node().label()));
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
    }
    let lost: Vec<&String> = wide.iter().filter(|name| !found.contains(name)).collect();
    assert!(lost.is_empty(), "no longer in the ribbon at 560: {lost:?}");
}

/// The other tabs give way as Home does and lose nothing either: at the narrowest every control of the wide ribbon is on it
/// or in the drop-down of its group.
#[test]
fn every_narrow_tab_keeps_all_its_controls() {
    for (tab, option) in TABS.into_iter().skip(1) {
        let at = |width: f32| {
            let mut h = harness_at(egui::vec2(width, 800.0));
            h.set_option("ribbon-tab", option).unwrap();
            h.run_steps(4);
            h
        };
        let wide = names(&at(1900.0));
        assert!(wide.len() > 6, "{tab}: {wide:?}");
        let mut h = at(560.0);
        let cut: Vec<String> = names(&h).into_iter().filter(|name| get(&h, name).rect().right() > 560.0).collect();
        assert!(cut.is_empty(), "{tab}: {cut:?} reach past the window");
        let mut found = names(&h);
        // A group that has given way altogether is one button with the group's name, which opens it.
        for button in found.clone() {
            let node = get(&h, &button);
            let named = h.query_all_by_role_and_label(Role::Group, &button).find(|group| group.rect().contains_rect(node.rect()));
            let alone = named.is_some_and(|group| names(&h).iter().filter(|name| group.rect().contains(get(&h, name).rect().center())).count() == 1);
            if node.accesskit_node().role() != Role::Button || !alone {
                continue;
            }
            node.click();
            h.run_steps(5);
            found.extend(h.query_all_by(|n| CONTROLS.contains(&n.role())).filter_map(|n| n.accesskit_node().label()));
            h.key_press(egui::Key::Escape);
            h.run_steps(4);
        }
        let lost: Vec<&String> = wide.iter().filter(|name| !found.contains(name)).collect();
        assert!(lost.is_empty(), "{tab}: no longer in the ribbon at 560: {lost:?}");
    }
}

/// Every control that is on is reached from its tab with the Tab key and the arrows, and Enter presses it.
#[test]
fn the_keyboard_reaches_every_control_of_the_tabs() {
    let mut h = harness_at(egui::vec2(1900.0, 900.0));
    for (tab, _) in TABS {
        ribbon_tab(&h, tab).click();
        h.run_steps(4);
        let on = |h: &App| -> Vec<String> { names(h).into_iter().filter(|name| !get(h, name).accesskit_node().is_disabled()).collect() };
        let wanted = on(&h);
        assert!(wanted.len() > 4, "{tab}: {wanted:?}");
        ribbon_tab(&h, tab).focus();
        h.run_steps(2);
        let mut reached = std::collections::BTreeSet::new();
        let focused = |h: &App| {
            let card = card(h);
            let node = h.query_all_by(|n| n.is_focused()).find(|n| card.contains(n.rect().center()))?;
            Some((node.accesskit_node().role(), node.accesskit_node().label()?))
        };
        // Tab goes from one control to the next; in a gallery, which is one stop, the arrows go from sample to sample.
        ribbon_tab(&h, tab).focus();
        h.run_steps(2);
        for _ in 0..60 {
            h.key_press(egui::Key::Tab);
            h.run_steps(2);
            let Some((role, name)) = focused(&h) else {
                // Past the last control; before the first are the buttons beside the tabs.
                if reached.is_empty() { continue } else { break }
            };
            reached.insert(name);
            if role == Role::RadioButton {
                let mut moved = true;
                while moved {
                    h.key_press(egui::Key::ArrowRight);
                    h.run_steps(2);
                    moved = focused(&h).is_some_and(|(_, name)| reached.insert(name));
                }
            }
        }
        // The arrow of a button with a menu is no stop of its own: Down on the button opens the menu.
        let missed: Vec<&String> = wanted.iter().filter(|name| !reached.contains(*name) && !name.starts_with("More of ")).collect();
        assert!(missed.is_empty(), "{tab}: the keyboard does not reach {missed:?}; it reached {reached:?}");
    }
    ribbon_tab(&h, "Draw").click();
    h.run_steps(4);
    get(&h, "Rectangle").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::Comment(CommentTool::Rectangle));
    get(&h, "Distance").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(4);
    let rows = h.query_all_by(|n| MENU_ROWS.contains(&n.role())).filter_map(|n| n.accesskit_node().label()).collect::<Vec<_>>();
    assert!(rows.iter().any(|row| row == "Perimeter"), "{rows:?}");
}

/// A pen is a drawing tool in its colour and thickness, taken in hand with one press.
#[test]
fn a_pen_is_taken_in_hand() {
    let mut h = harness();
    ribbon_tab(&h, "Draw").click();
    h.run_steps(4);
    press(&mut h, "Red pen");
    assert_eq!(h.state().quick_tool, QuickTool::Comment(CommentTool::Ink));
    let style = h.state().comment_prefs.style(CommentTool::Ink);
    assert!(style.color[0] > 0.8 && style.color[1] < 0.3 && style.width == 1.0, "{style:?}");
    assert!(is_on(&h, "Red pen") && !is_on(&h, "Black pen"));
    press(&mut h, "Yellow highlighter");
    assert_eq!(h.state().quick_tool, QuickTool::Comment(CommentTool::FreehandHighlight));
}

/// The groups take the level a width gives them, whatever widths came before: what they took is kept while a window
/// changes its width.
#[test]
fn a_width_shows_the_same_controls_however_the_window_got_there() {
    let mut h = harness();
    for (_, tab) in TABS {
        h.set_option("ribbon-tab", tab).unwrap();
        for width in [1600.0, 1000.0, 1010.0, 560.0, 1300.0, 700.0, 1440.0] {
            h.set_size(egui::vec2(width, 900.0));
            h.run_steps(4);
            let mut fresh = harness_at(egui::vec2(width, 900.0));
            fresh.set_option("ribbon-tab", tab).unwrap();
            fresh.run_steps(4);
            assert_eq!(names(&h), names(&fresh), "{tab}, {width} wide");
        }
    }
}

/// The shell measures the ribbon in every frame its page scrolls. That takes the height it has; its controls run only when
/// something they show changes.
#[test]
fn scrolling_the_pages_does_not_run_the_ribbon() {
    use craft::ui::testing::{MemoRun, last_frame_memo_runs};
    let mut h = harness_at(egui::vec2(1200.0, 700.0));
    for (tab, _) in TABS {
        ribbon_tab(&h, tab).click();
        h.state_mut().views[0].view.go_to_fraction(0, 0.0);
        h.run_steps(6);
        let at = egui::pos2(600.0, 500.0);
        h.hover_at(at);
        h.run_steps(4);
        let mut moved = false;
        for _ in 0..8 {
            let before = h.state().views[0].page_screen_rect(0);
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -2.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Unknown,
            });
            h.run_steps(1);
            moved |= h.state().views[0].page_screen_rect(0) != before;
            let ran = last_frame_memo_runs(&h.ctx).into_iter().filter(|(name, _, run)| name.contains("KeptRow") && *run == MemoRun::Ran).count();
            assert_eq!(ran, 0, "{tab}");
        }
        assert!(moved, "{tab}: the pages scroll");
    }
}

/// Everything of the tabs is in the interface's language, menus with it. File formats keep their names.
#[test]
fn the_tabs_are_all_in_chinese() {
    // The names of file formats stay as they are.
    let chinese = |text: &str| {
        let left =
            ["Word", "Excel", "PPT", "HTML", "RTF", "PDF/A", "PDF", "CSV"].iter().fold(text.to_owned(), |text, format| text.replace(format, ""));
        !left.contains(|c: char| c.is_ascii_alphabetic())
    };
    let name = "the_tabs_are_all_in_chinese";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let mut h = harness();
    h.set_option("language", "zh-hans").unwrap();
    h.run_steps(4);
    let strip = |h: &App| h.query_all_by_role(Role::TabList).map(|n| n.rect()).min_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    for (tab, some) in [
        ("开始", "粗体"),
        ("插入", "空白页"),
        ("绘图", "橡皮擦"),
        ("布局", "旋转"),
        ("表单与签名", "自动检测"),
        ("审阅", "比较"),
        ("转换", "识别文本"),
        ("视图", "适合宽度"),
    ] {
        h.query_all_by_role_and_label(Role::Tab, tab).next().expect("the tab").click();
        h.run_steps(4);
        let strip = strip(&h);
        let card = Rect::from_min_max(egui::pos2(0.0, strip.top()), egui::pos2(1600.0, strip.bottom() + 76.0));
        let shown: Vec<String> = h
            .query_all_by(|n| CONTROLS.contains(&n.role()) || matches!(n.role(), Role::Group | Role::Tab))
            .filter(|n| card.contains(n.rect().center()))
            .filter_map(|n| n.accesskit_node().label())
            .collect();
        assert!(shown.iter().any(|name| name == some), "{tab}: {shown:?}");
        for text in shown {
            assert!(chinese(&text), "{tab}: {text:?} is not in Chinese");
        }
    }
    // The rows of the buttons' menus.
    let rows = |h: &App| -> Vec<String> { h.query_all_by(|n| MENU_ROWS.contains(&n.role())).filter_map(|n| n.accesskit_node().label()).collect() };
    for (tab, opener, row) in [
        ("插入", "形状", "画直线"),
        ("插入", "更多：批注", ""),
        ("插入", "更多：签名", ""),
        ("绘图", "更多：距离", "周长"),
        ("绘图", "选项", ""),
        ("布局", "更多：旋转", ""),
        ("表单与签名", "更多字段", "列表框"),
        ("表单与签名", "更多：认证", ""),
        ("审阅", "标记", ""),
        ("审阅", "更多", ""),
        ("审阅", "选项", "涂黑页面…"),
        ("视图", "更多：导航", "书签"),
    ] {
        h.query_all_by_role_and_label(Role::Tab, tab).next().expect("the tab").click();
        h.run_steps(4);
        let closed = rows(&h);
        h.get_by_role_and_label(Role::Button, opener).click();
        h.run_steps(4);
        let opened: Vec<String> = rows(&h).into_iter().filter(|name| !closed.contains(name)).collect();
        assert!(!opened.is_empty() && (row.is_empty() || opened.iter().any(|name| name == row)), "{opener}: {opened:?}");
        for text in opened {
            assert!(chinese(&text), "{opener}: {text:?} is not in Chinese");
        }
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
    }
}

/// Tab goes from control to control round the whole window and back to the first; it hides nothing.
#[test]
fn tab_goes_round_the_window_and_hides_nothing() {
    let mut h = harness_at(egui::vec2(1400.0, 900.0));
    h.get_by_role_and_label(Role::Slider, "Zoom").focus();
    h.run_steps(2);
    // Past the last control the first one is next: 90 presses are more than once round.
    let mut names = std::collections::BTreeSet::new();
    for _ in 0..90 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        assert!(h.query_by_role_and_label(Role::TabList, "Tools").is_some(), "the ribbon is still there after {names:?}");
        let focused: Vec<_> = h.query_all_by(|n| n.is_focused()).filter_map(|n| n.accesskit_node().label()).collect();
        names.extend(focused);
    }
    for name in ["Paste", "Current page", "Zoom", "Save"] {
        assert!(names.contains(name), "{name}: {names:?}");
    }
}

/// A double click on a tab, or the shortcut, leaves only the tabs; a click on one then opens it for one command.
#[test]
fn a_collapsed_ribbon_opens_for_one_command() {
    let mut h = harness_with(egui::vec2(1600.0, 900.0), 1.0 / 60.0);
    let shows = |h: &App| control(h, "Fit page").is_some() || control(h, "Blank page").is_some();
    let click = |h: &mut App, tab: &str, times: usize| {
        let at = ribbon_tab(h, tab).rect().center();
        h.hover_at(at);
        h.run_steps(1);
        for pressed in [true, false].repeat(times) {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
        h.run_steps(3);
    };
    // Apart from each other, as presses that are no double click.
    let apart = |h: &mut App| h.run_steps(60);
    click(&mut h, "View", 1);
    apart(&mut h);
    assert!(shows(&h) && !h.state().ribbon_minimised);
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    click(&mut h, "View", 2);
    assert!(!shows(&h) && h.state().ribbon_minimised, "only the tabs are left");
    assert!(h.state().views[0].page_screen_rect(0).unwrap().top() < page.top(), "the pages have its room");
    apart(&mut h);

    click(&mut h, "View", 1);
    assert!(shows(&h) && h.state().ribbon_minimised, "open for one command");
    apart(&mut h);
    press(&mut h, "Fit page");
    assert!(!shows(&h), "the command has run");
    apart(&mut h);
    // The open tab closes it again, another one stays, and so does a press on the page.
    click(&mut h, "View", 1);
    apart(&mut h);
    click(&mut h, "Insert", 1);
    assert!(shows(&h) && ribbon_tab(&h, "Insert").accesskit_node().is_selected() == Some(true));
    apart(&mut h);
    click(&mut h, "Insert", 1);
    assert!(!shows(&h));
    apart(&mut h);
    click(&mut h, "Insert", 1);
    assert!(shows(&h));
    let at = h.state().views[0].page_screen_rect(0).unwrap().center();
    h.hover_at(at);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(3);
    assert!(!shows(&h), "a press on the page");

    // Kept with the settings, and shown again for good.
    let mut again = new_app();
    again.apply_settings(&h.state().settings_snapshot());
    assert!(again.ribbon_minimised);
    apart(&mut h);
    click(&mut h, "View", 2);
    assert!(shows(&h) && !h.state().ribbon_minimised);
    h.execute("view.collapse_ribbon");
    h.run_steps(3);
    assert!(!shows(&h));
}

/// While a dialog is open every control of the ribbon is off, whether it runs a command or something of the ribbon's own
/// (Markup, Pin, More and Shapes, the galleries), and comes back when the dialog closes.
#[test]
fn an_open_dialog_turns_the_whole_ribbon_off() {
    let mut h = harness();
    for (tab, some) in [("Home", "Paste"), ("Insert", "Shapes"), ("Draw", "Options"), ("Review", "Pin")] {
        ribbon_tab(&h, tab).click();
        h.run_steps(4);
        let on = |h: &App| -> Vec<String> {
            let card = card(h);
            let shown = h.query_all_by(|n| CONTROLS.contains(&n.role())).filter(|n| card.contains(n.rect().center()));
            shown.filter(|n| !n.accesskit_node().is_disabled()).filter_map(|n| n.accesskit_node().label()).collect()
        };
        let before = on(&h);
        assert!(before.iter().any(|name| name == some), "{tab}: {before:?}");
        assert!(h.execute("edit.watermark"));
        h.run_steps(4);
        assert_eq!(on(&h), Vec::<String>::new(), "{tab} under a dialog");
        h.key_press(egui::Key::Escape);
        h.run_steps(6);
        assert_eq!(on(&h), before, "{tab} after the dialog");
    }
}

/// A tooltip says the name with its shortcut and what the button does; one that is off says why as well.
#[test]
fn the_tooltips_say_what_a_button_does_and_why_it_is_off() {
    let mut h = harness();
    let tip = |h: &mut App, name: &str| {
        let at = get(h, name).rect().center();
        h.hover_at(at);
        h.run_steps(80);
        let mut said: Vec<String> =
            h.query_all_by(|n| n.role() == Role::Tooltip || n.role() == Role::Label).filter_map(|n| n.accesskit_node().label()).collect();
        said.extend(get(h, name).accesskit_node().description());
        h.hover_at(egui::pos2(800.0, 700.0));
        h.run_steps(20);
        said.join("|")
    };
    let find = tip(&mut h, "Find");
    assert!(find.contains("Find (") && find.contains("F)\nFinds words in the document."), "the shortcut follows the name: {find}");
    ribbon_tab(&h, "Review").click();
    h.run_steps(4);
    let next = tip(&mut h, "Next comment");
    assert!(next.contains("Goes to the comment after this one.") && next.contains("The document has no comments"), "{next}");
    let apply = tip(&mut h, "Apply");
    let (_, why) = apply.split_once("Removes what is marked for good.\n").unwrap_or_else(|| panic!("why it is off: {apply}"));
    assert!(why.starts_with("There are no redaction marks"), "{why}");
}
