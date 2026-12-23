//! Switching the interface language: labels change, documents and command ids do not.

use crate::support::AppHarness as _;
use crate::support::apps::harness;
use crate::support::drive::{
    App, click_label, click_option, click_rect, click_tab, combo_showing, command_table, count_labelled, doc_facts, doc_name, run_command,
    scroll_list_to, scroll_table_to, tab_selected,
};
use crate::support::input::{press_command, type_text};
use crate::support::{shown_notice, skip_without_catalogs, skip_without_glyphs};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use halopdf_ui_egui::i18n;

/// A page-deleting edit the engine refuses, so the app answers with a translated notice around the engine's own text.
fn refused_delete_notice(h: &mut App) -> String {
    let ctx = h.ctx.clone();
    assert!(!h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::DeletePages { pages: vec![0, 1, 2, 3, 4] }));
    // A direct edit queues a notice; let the UI publish it before reading it.
    h.run_steps(3);
    shown_notice(h).expect("the refused edit is reported")
}

/// Opens the command palette, types `query`, checks that `translated` is among the hits, and closes it.
fn palette_finds(h: &mut App, query: &str, translated: &str) {
    run_command(h, "view.palette");
    type_text(h, query);
    assert!(count_labelled(h, translated) > 0, "{query}: the palette lists {translated}");
    h.key_press(Key::Escape);
    h.run_steps(2);
    // Escape cleared the query; on the empty query it closes the palette.
    h.key_press(Key::Escape);
    h.run_steps(2);
}

#[test]
fn the_comments_panel_title_follows_the_language() {
    if skip_without_catalogs("the_comments_panel_title_follows_the_language") {
        return;
    }
    let mut h = harness();
    h.set_option("panel", "comments").unwrap();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TabPanel, "Comments");
    let document = doc_facts(&h);
    h.set_option("language", "lt").unwrap();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TabPanel, "Komentarai");
    assert!(h.query_by_role_and_label(Role::TabPanel, "Comments").is_none());
    assert_eq!(doc_facts(&h), document);
    h.set_option("language", "en").unwrap();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TabPanel, "Comments");
}

/// Switching the interface language changes labels only: documents, their dirty state and the
/// command ids stay exactly the same.
#[test]
fn language_switch_preserves_document_and_command_ids() {
    if skip_without_catalogs("language_switch_preserves_document_and_command_ids") {
        return;
    }
    let mut h = harness();
    let doc = h.state().views[0].id;
    h.state_mut().session.apply(doc, halopdf_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    let document = doc_facts(&h);
    assert!(document.2, "the rotation is an unsaved change");
    let commands = command_table(&h);
    for code in ["ja", "zh-hans", "fr", "de", "uk", "lt", "en"] {
        if skip_without_glyphs(&format!("language_switch_preserves_document_and_command_ids ({code})"), code, "") {
            continue;
        }
        h.set_option("language", code).unwrap();
        h.run_steps(2);
        assert_eq!(h.state().language, code);
        assert_eq!(doc_facts(&h), document);
        assert_eq!(command_table(&h), commands);

        let lang = i18n::Lang::from_code(code).unwrap();
        // A title without an ASCII letter shows its mnemonic after it ("ファイル(F)").
        let file = i18n::tr(lang, "File");
        h.get_by(|n| n.role() == Role::MenuItem && n.label().is_some_and(|l| l.starts_with(file))).click();
        h.run_steps(2);
        // The mnemonic goes before an ellipsis: "開く(O)…".
        let open = i18n::tr(lang, "Open…").trim_end_matches('…');
        let open_row = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.role() == Role::MenuItem && n.label().is_some_and(|l| l.starts_with(open));
        assert!(h.query_all_by(open_row).next().is_some(), "File lists Open… in {code}");
        h.key_press(Key::Escape);
        h.run_steps(2);
    }
    let error = h.set_option("language", "xx").unwrap_err();
    let codes = std::iter::once(i18n::AUTO).chain(i18n::Lang::all().map(i18n::Lang::code)).collect::<Vec<_>>().join(", ");
    assert_eq!(error, format!("language must be one of {codes}"));
    assert_eq!(h.state().language, "en");
}

/// Closes Preferences from one of its pages: Escape goes back to the categories, a second one closes the window.
fn close_preferences(h: &mut App) {
    for _ in 0..2 {
        h.key_press(Key::Escape);
        h.run_steps(3);
    }
    assert!(h.query_by_role(Role::Dialog).is_none(), "Preferences is closed");
}

/// In a Japanese interface, the mode tabs and Preferences show Japanese labels, the command
/// palette finds commands by their Japanese or English names or their ids, and switching back to
/// English keeps the tabs working.
#[test]
fn japanese_controls_and_search_keep_command_ids() {
    if skip_without_catalogs("japanese_controls_and_search_keep_command_ids")
        || skip_without_glyphs("japanese_controls_and_search_keep_command_ids", "ja", "")
    {
        return;
    }
    let mut h = harness();
    h.set_option("language", "ja").unwrap();
    assert_eq!(h.state().language, "ja");
    h.run_steps(2);
    click_tab(&mut h, "変換");
    assert!(tab_selected(&h, "変換"), "the Convert tab is the one in front");

    run_command(&mut h, "app.preferences");
    h.state_mut().open_preferences_at("language");
    h.run_steps(3);
    assert!(count_labelled(&h, "表示言語") > 0, "Preferences shows the language row in Japanese");
    close_preferences(&mut h);

    for (query, translated) in [("整理", "ページを整理"), ("Split document", "文書を分割…"), ("page.split", "文書を分割…")] {
        palette_finds(&mut h, query, translated);
    }
    assert_eq!(doc_name(&h), "doc.pdf");
    h.set_option("language", "en").unwrap();
    h.run_steps(2);
    click_tab(&mut h, "Layout");
    assert!(tab_selected(&h, "Layout"), "the tabs still work in English");
    assert!(!tab_selected(&h, "Convert"));
}

/// In a German interface, the mode tabs and Preferences show German labels, the language
/// selector switches to English and back, and the command palette finds Split document by its
/// German name, its English name or its command id.
#[test]
fn german_preferences_and_search_keep_command_ids() {
    if skip_without_catalogs("german_preferences_and_search_keep_command_ids") {
        return;
    }
    let mut h = harness();
    h.set_option("language", "de").unwrap();
    h.run_steps(2);
    click_tab(&mut h, "Konvertieren");
    assert!(tab_selected(&h, "Konvertieren"), "the Convert tab is the one in front");
    run_command(&mut h, "app.preferences");
    h.state_mut().open_preferences_at("language");
    h.run_steps(3);
    assert!(count_labelled(&h, "Sprache der Oberfläche") > 0);
    let selector = combo_showing(&h, "Deutsch");
    click_rect(&mut h, selector);
    click_option(&mut h, "English");
    assert_eq!(h.state().language, "en");
    let selector = combo_showing(&h, "English");
    click_rect(&mut h, selector);
    click_option(&mut h, "Deutsch");
    assert_eq!(h.state().language, "de");
    close_preferences(&mut h);
    for query in ["Dokument teilen", "Split document", "page.split"] {
        palette_finds(&mut h, query, "Dokument teilen…");
    }
    assert_eq!(doc_name(&h), "doc.pdf");
}

/// In a Ukrainian interface, Preferences and dialogs show Ukrainian labels, the command palette
/// finds Split document by its Ukrainian name, its English name or its command id, and a refused
/// edit's notice names the command in Ukrainian.
#[test]
fn ukrainian_preferences_and_search_keep_command_ids() {
    if skip_without_catalogs("ukrainian_preferences_and_search_keep_command_ids") {
        return;
    }
    let mut h = harness();
    h.set_option("language", "uk").unwrap();
    run_command(&mut h, "app.preferences");
    h.state_mut().open_preferences_at("language");
    h.run_steps(3);
    for label in ["Мова інтерфейсу", "Українська"] {
        assert!(count_labelled(&h, label) > 0, "{label}");
    }
    close_preferences(&mut h);
    for query in ["Розділити", "Split document", "page.split"] {
        palette_finds(&mut h, query, "Розділити документ…");
    }
    for (dialog, label) in [("properties", "Властивості документа"), ("protect", "Захистити паролем"), ("about", "Учасники")]
    {
        h.set_option("dialog", dialog).unwrap();
        h.run_steps(3);
        assert!(count_labelled(&h, label) > 0, "{dialog}: {label}");
    }
    h.set_option("dialog", "none").unwrap();
    assert_eq!(refused_delete_notice(&mut h), "Помилка «Видалити сторінки»: a document must keep at least one page");
    assert_eq!(h.state().language, "uk");
    assert_eq!(doc_name(&h), "doc.pdf");
}

/// In a Japanese interface, Preferences opened from the menu bar switches the language to English,
/// Ukrainian and back, and opens again with Cmd+,; the shortcuts list then reads in Japanese and
/// the document stays open. Preferences is in Edit on Windows and Linux, and in the app menu (as
/// Settings…) on macOS.
#[test]
fn preferences_menu_and_shortcut_allow_switching_interface_languages() {
    if skip_without_catalogs("preferences_menu_and_shortcut_allow_switching_interface_languages")
        || skip_without_glyphs("preferences_menu_and_shortcut_allow_switching_interface_languages", "ja", "")
    {
        return;
    }
    let mut h = harness();
    h.set_option("language", "ja").unwrap();
    h.run_steps(3);
    // The menu bar's Edit menu holds Preferences on Windows and Linux. On macOS the in-window bar
    // takes the shell layout (`Target::of_shell`), which moves it to the app menu as Settings….
    // Titles and rows carry their mnemonic ("編集(E)", "環境設定(P)…"), so match by the start of
    // the label.
    let (menu, preferences) = if h.ctx.os() == egui::os::OperatingSystem::Mac {
        let ja = i18n::Lang::from_code("ja").unwrap();
        ("HaloPDF", i18n::tr(ja, "Settings…").trim_end_matches('…'))
    } else {
        ("編集", "環境設定")
    };
    let menu_row = |text: &'static str| {
        move |n: &egui_kittest::kittest::AccessKitNode<'_>| n.role() == Role::MenuItem && n.label().is_some_and(|l| l.starts_with(text))
    };
    h.get_by(menu_row(menu)).click();
    h.run_steps(2);
    h.get_by(menu_row(preferences)).click();
    h.run_steps(2);
    h.state_mut().open_preferences_at("language");
    h.run_steps(3);
    let chinese: Vec<_> = halopdf_fonts::ui_chinese_fonts().iter().map(|face| face.name()).collect();
    let mut switches = vec![("日本語", "English", "en"), ("English", "Українська", "uk")];
    if !chinese.is_empty() && i18n::Lang::from_code("zh-hans").is_some() {
        switches.extend([("Українська", "简体中文", "zh-hans"), ("简体中文", "日本語", "ja")]);
    } else {
        switches.push(("Українська", "日本語", "ja"));
    }
    for (current, next, code) in switches {
        let selector = combo_showing(&h, current);
        click_rect(&mut h, selector);
        scroll_list_to(&mut h, next);
        click_option(&mut h, next);
        assert_eq!(h.state().language, code);
        if code == "zh-hans" {
            h.run_steps(2);
            h.ctx.fonts(|fonts| {
                let stack = &fonts.definitions().families[&egui::FontFamily::Proportional];
                let hans = stack.iter().position(|name| chinese.contains(name)).expect("Chinese fallback");
                let jpan = stack.iter().position(|name| name.starts_with("BIZ UDPGothic")).expect("Japanese fallback");
                assert!(hans < jpan, "the new interface language leads the font fallback order: {stack:?}");
            });
        }
    }
    close_preferences(&mut h);
    press_command(&mut h, Key::Comma, Modifiers::NONE);
    h.state_mut().open_preferences_at("language");
    h.run_steps(3);
    assert!(count_labelled(&h, "表示言語") > 0, "Cmd+, opens Preferences again");
    close_preferences(&mut h);

    run_command(&mut h, "help.shortcuts");
    let expect_shown = |h: &mut App, label: &str| {
        scroll_table_to(h, label);
        assert!(count_labelled(h, label) > 0, "{label}");
    };
    for label in ["キーボードショートカット", "開く", "環境設定"] {
        expect_shown(&mut h, label);
    }
    // The keys the document view handles itself are listed under Show ▸ Fixed Keys.
    let show = combo_showing(&h, "表示:");
    click_rect(&mut h, show);
    scroll_list_to(&mut h, "Fixed Keys");
    click_option(&mut h, "Fixed Keys");
    for label in ["次／前の検索結果", "ダブルクリック", "閉じる"] {
        expect_shown(&mut h, label);
    }
    assert_eq!(count_labelled(&h, "Next / previous match"), 0);
    click_label(&mut h, "閉じる");
    assert_eq!(doc_name(&h), "doc.pdf");
}

#[test]
fn japanese_dialogs_errors_and_custom_action_names() {
    if skip_without_catalogs("japanese_dialogs_errors_and_custom_action_names")
        || skip_without_glyphs("japanese_dialogs_errors_and_custom_action_names", "ja", "")
    {
        return;
    }
    let mut h = harness();
    h.set_option("language", "ja").unwrap();
    for (dialog, label) in [
        ("properties", "文書のプロパティ"),
        ("protect", "パスワードで保護"),
        ("export-image", "画像に書き出し"),
        ("optimize", "PDF の最適化"),
        ("recognize-text", "テキストを認識"),
        ("accessibility-options", "アクセシビリティチェックのオプション"),
        ("compare-files", "ファイルを比較"),
        ("sign", "署名用のデジタル ID を設定"),
    ] {
        // Close the previous modal before opening another; a hosted dialog must not be
        // inspected through another modal's access boundary.
        h.set_option("dialog", "none").unwrap();
        h.run_steps(3);
        h.set_option("dialog", dialog).unwrap();
        // Hosted dialogs publish their access tree on a subsequent frame.
        h.run_steps(3);
        assert!(count_labelled(&h, label) > 0, "{dialog}: {label}");
    }
    h.set_option("dialog", "none").unwrap();
    // The frame is translated; the engine's own error text is shown as it is.
    assert_eq!(refused_delete_notice(&mut h), "操作「ページを削除」に失敗しました: a document must keep at least one page");
    assert_eq!(doc_name(&h), "doc.pdf");

    h.state_mut().custom_actions.push(halopdf_engine::actions::Action {
        name: "Save".to_string(),
        description: "Print".to_string(),
        steps: Vec::new(),
        builtin: false,
    });
    h.set_option("dialog", "action-wizard").unwrap();
    h.run_steps(3);
    click_label(&mut h, "Save");
    for label in ["アクションウィザード", "Save", "Print"] {
        assert!(count_labelled(&h, label) > 0, "{label}");
    }
}

#[test]
fn simplified_chinese_signature_prompts_and_errors_keep_document_state() {
    if skip_without_catalogs("simplified_chinese_signature_prompts_and_errors_keep_document_state")
        || skip_without_glyphs("simplified_chinese_signature_prompts_and_errors_keep_document_state", "zh-hans", "")
    {
        return;
    }
    let mut h = harness();
    let document = doc_facts(&h);
    h.set_option("language", "zh-hans").unwrap();
    h.run_steps(3);
    h.set_option("dialog", "signature").unwrap();
    h.run_steps(3);
    assert!(count_labelled(&h, "输入文本") > 0);
    h.get_by_role_and_label(Role::TextInput, "输入文本");
    // The shell also has a Draw control; the modal's button is the last of the name.
    click_label(&mut h, "绘制");
    h.get_by_role_and_label(Role::Image, "绘制");
    assert!(h.query_by_role_and_label(Role::TextInput, "输入文本").is_none(), "Draw replaces the translated type field");
    click_label(&mut h, "取消");
    assert_eq!(refused_delete_notice(&mut h), "删除页面失败：a document must keep at least one page");
    assert_eq!(doc_facts(&h), document, "a language change and failed edit must preserve the document");
}

/// Text a page shows in a fixed area only, which has no room for larger letters: the change is refused in Chinese, whether
/// the letters are changed or the paragraph is moved, and nothing changes.
#[test]
fn simplified_chinese_says_that_a_change_would_hide_text() {
    let name = "simplified_chinese_says_that_a_change_would_hide_text";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let content = "0 690 612 30 re W n BT /F1 12 Tf 72 700 Td (Words in a fixed area) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let offsets: Vec<usize> = objects
        .iter()
        .enumerate()
        .map(|(i, object)| {
            let at = bytes.len();
            bytes.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
            at
        })
        .collect();
    let xref = bytes.len();
    bytes.extend(b"xref\n0 6\n0000000000 65535 f \n");
    offsets.iter().for_each(|at| bytes.extend(format!("{at:010} 00000 n \n").bytes()));
    bytes.extend(format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes());

    let mut h = harness();
    h.set_option("language", "zh-hans").unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "fixed.pdf", None, bytes).unwrap();
    h.run_steps(4);
    let larger = halopdf_engine::BlockStyle { size: Some(60.0), ..Default::default() };
    let changes = [
        halopdf_engine::Edit::EditTextBlock { page: 0, block: 0, text: "Words in a fixed area".into(), style: larger },
        halopdf_engine::Edit::MoveObjects {
            page: 0,
            objects: vec![halopdf_engine::ObjectTarget { kind: halopdf_engine::ObjectKind::Text, index: 0 }],
            offset: [0.0, -200.0],
        },
    ];
    for change in changes {
        let label = format!("{change:?}");
        assert!(!h.state_mut().apply_edit(&ctx, change), "{label}");
        h.run_steps(3);
        let said = shown_notice(&h).expect("the refused edit is reported");
        assert!(said.ends_with("：这一页只在固定的范围里显示这段文字，这样改以后会有一部分看不见"), "{label}: {said}");
    }
}
