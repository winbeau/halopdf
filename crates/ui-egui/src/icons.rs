//! The app's own icon set: the Lucide documents (ISC licence, see assets/icons/LICENSE-lucide.txt) that the
//! built-in catalogue has no icon for. Names the catalogue serves are drawn by the catalogue, so none of them is
//! listed here (`register_app_icons` refuses a clashing name and only logs it).

use craft::ui::primitives::{AppIcons, IconTone, register_app_icons};

// PLAN: the writer round's file deletion removed every assets/icons/*.svg; the 83 files listed in `ICONS` and
// circle-check, triangle-alert and circle-x (the source of crates/sign/src/status_layers.rs's path data, entries kept
// in ATTRIBUTION.toml) must be restored from the base (`git checkout <base> -- assets/icons/<name>.svg`), byte for
// byte, so `include_bytes!` and the SHA-256 entries hold. The other 105 stay deleted.

/// One icon document of `assets/icons/`, named as its file.
macro_rules! icon {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../assets/icons/", $name, ".svg")) as &[u8])
    };
}

/// The documents, named as the engine's icon strings and `CommentTool::icon` name them.
const ICONS: &[(&str, &[u8])] = &[
    icon!("a-large-small"),
    icon!("accessibility"),
    icon!("arrow-up-right"),
    icon!("badge-check"),
    icon!("bell"),
    icon!("book-open"),
    icon!("bookmark-plus"),
    icon!("braces"),
    icon!("camera"),
    icon!("check-circle-2"),
    icon!("chevrons-down"),
    icon!("chevrons-up"),
    icon!("circle-check"),
    icon!("circle-help"),
    icon!("circle-x"),
    icon!("clipboard-paste"),
    icon!("clock-3"),
    icon!("cloud-upload"),
    icon!("code-xml"),
    icon!("columns-2"),
    icon!("columns-3"),
    icon!("conv-blank-pdf"),
    icon!("conv-clip-pdf"),
    icon!("conv-compress-pdf"),
    icon!("conv-excel-pdf"),
    icon!("conv-file-pdf"),
    icon!("conv-img-pdf"),
    icon!("conv-pdf-html"),
    icon!("conv-pdf-img"),
    icon!("conv-pdf-ppt"),
    icon!("conv-pdf-rtf"),
    icon!("conv-pdf-text"),
    icon!("conv-pdf-word"),
    icon!("conv-pdfa"),
    icon!("conv-ppt-pdf"),
    icon!("conv-word-pdf"),
    icon!("copy-plus"),
    icon!("ellipsis-vertical"),
    icon!("file-check"),
    icon!("file-code"),
    icon!("file-down"),
    icon!("file-input"),
    icon!("file-lock-2"),
    icon!("file-minus"),
    icon!("file-output"),
    icon!("file-pen-line"),
    icon!("file-plus-2"),
    icon!("file-scan"),
    icon!("file-search"),
    icon!("file-spreadsheet"),
    icon!("file-symlink"),
    icon!("file-text"),
    icon!("file-x"),
    icon!("files"),
    icon!("film"),
    icon!("filter"),
    icon!("flip-horizontal-2"),
    icon!("flip-vertical-2"),
    icon!("folder-plus"),
    icon!("freehand-highlighter"),
    icon!("git-compare"),
    icon!("hash"),
    icon!("heading"),
    icon!("highlighter"),
    icon!("image-plus"),
    icon!("languages"),
    icon!("list-checks"),
    icon!("maximize"),
    icon!("message-circle-reply"),
    icon!("message-square-plus"),
    icon!("message-square-quote"),
    icon!("message-square-text"),
    icon!("messages-square"),
    icon!("mic"),
    icon!("minimize"),
    icon!("minimize-2"),
    icon!("move-horizontal"),
    icon!("move-right"),
    icon!("panel-left"),
    icon!("panel-right"),
    icon!("paperclip"),
    icon!("pen-line"),
    icon!("pin-off"),
    icon!("presentation"),
    icon!("printer"),
    icon!("replace"),
    icon!("reply"),
    icon!("rows-3"),
    icon!("scan-text"),
    icon!("send"),
    icon!("settings-2"),
    icon!("share-2"),
    icon!("shield-check"),
    icon!("signature"),
    icon!("square-dashed-mouse-pointer"),
    icon!("square-terminal"),
    icon!("squares-subtract"),
    icon!("sticky-note"),
    icon!("tag"),
    icon!("text-cursor-input"),
    icon!("text-select"),
    icon!("trash-2"),
    icon!("triangle-alert"),
    icon!("type"),
    icon!("user-round"),
    icon!("wrench"),
];

/// The app's set, registered beside the catalogue by [`register`]. Its documents are drawn as drawn: they carry
/// Lucide's own stroke width.
pub(crate) static HALOPDF: AppIcons = AppIcons::new("halopdf", None, ICONS);

/// One Fluent document of `assets/icons/fluent`.
macro_rules! fluent {
    ($file:literal) => {
        include_bytes!(concat!("../../../assets/icons/fluent/", $file, ".svg")) as &[u8]
    };
}

/// Microsoft's Fluent UI System Icons (MIT licence, see assets/icons/fluent/LICENSE.txt): the regular drawing in the
/// icon's ink, over the filled one in the theme's fill colour where the icon has a surface to fill.
pub(crate) static FLUENT: AppIcons = AppIcons::new(
    "fluent",
    None,
    &[
        ("fluent-home", fluent!("home_16_regular")),
        ("fluent-save", fluent!("save_16_regular")),
        ("fluent-undo", fluent!("arrow_undo_16_regular")),
        ("fluent-redo", fluent!("arrow_redo_16_regular")),
        ("fluent-print", fluent!("print_16_regular")),
        ("fluent-search", fluent!("search_16_regular")),
        ("fluent-search-24", fluent!("search_24_regular")),
        ("fluent-chevron-down", fluent!("chevron_down_16_regular")),
        ("fluent-folder-open", fluent!("folder_open_16_regular")),
        ("fluent-info", fluent!("info_16_regular")),
        ("fluent-grid", fluent!("grid_16_regular")),
        ("fluent-save-edit", fluent!("save_edit_20_regular")),
        ("fluent-clipboard-paste", fluent!("clipboard_paste_16_regular")),
        ("fluent-clipboard-paste-24", fluent!("clipboard_paste_24_regular")),
        ("fluent-cut", fluent!("cut_16_regular")),
        ("fluent-copy", fluent!("copy_16_regular")),
        ("fluent-font-increase", fluent!("font_increase_20_regular")),
        ("fluent-font-decrease", fluent!("font_decrease_20_regular")),
        ("fluent-text-bold", fluent!("text_bold_16_regular")),
        ("fluent-text-italic", fluent!("text_italic_16_regular")),
        ("fluent-text-underline", fluent!("text_underline_16_regular")),
        ("fluent-text-subscript", fluent!("text_subscript_16_regular")),
        ("fluent-text-superscript", fluent!("text_superscript_16_regular")),
        ("fluent-highlight", fluent!("highlight_16_regular")),
        ("fluent-highlight-24", fluent!("highlight_24_regular")),
        ("fluent-text-color", fluent!("text_color_16_regular")),
        ("fluent-text-color-24", fluent!("text_color_24_regular")),
        ("fluent-text-align-left", fluent!("text_align_left_20_regular")),
        ("fluent-text-align-center", fluent!("text_align_center_20_regular")),
        ("fluent-text-align-right", fluent!("text_align_right_20_regular")),
        ("fluent-text-align-justify", fluent!("text_align_justify_20_regular")),
        ("fluent-text-line-spacing", fluent!("text_line_spacing_16_regular")),
        ("fluent-text-paragraph", fluent!("text_paragraph_16_regular")),
        ("fluent-text-paragraph-24", fluent!("text_paragraph_24_regular")),
        ("fluent-text-edit-style", fluent!("text_edit_style_16_regular")),
        ("fluent-text-edit-style-24", fluent!("text_edit_style_24_regular")),
        ("fluent-cursor", fluent!("cursor_16_regular")),
        ("fluent-hand-left", fluent!("hand_left_16_regular")),
        ("fluent-arrow-swap", fluent!("arrow_swap_16_regular")),
        ("fluent-document-add", fluent!("document_add_16_regular")),
        ("fluent-document-add-24", fluent!("document_add_24_regular")),
        ("fluent-document-arrow-right", fluent!("document_arrow_right_16_regular")),
        ("fluent-document-arrow-right-24", fluent!("document_arrow_right_24_regular")),
        ("fluent-image", fluent!("image_16_regular")),
        ("fluent-image-24", fluent!("image_24_regular")),
        ("fluent-shapes", fluent!("shapes_16_regular")),
        ("fluent-shapes-24", fluent!("shapes_24_regular")),
        ("fluent-textbox", fluent!("textbox_16_regular")),
        ("fluent-textbox-24", fluent!("textbox_24_regular")),
        ("fluent-link", fluent!("link_16_regular")),
        ("fluent-link-24", fluent!("link_24_regular")),
        ("fluent-bookmark", fluent!("bookmark_16_regular")),
        ("fluent-attach", fluent!("attach_16_regular")),
        ("fluent-comment-add", fluent!("comment_add_16_regular")),
        ("fluent-comment-add-24", fluent!("comment_add_24_regular")),
        ("fluent-document-header-footer", fluent!("document_header_footer_16_regular")),
        ("fluent-document-header-footer-24", fluent!("document_header_footer_24_regular")),
        ("fluent-document-page-number", fluent!("document_page_number_20_regular")),
        ("fluent-color-background", fluent!("color_background_20_regular")),
        ("fluent-color-background-24", fluent!("color_background_24_regular")),
        ("fluent-signature", fluent!("signature_16_regular")),
        ("fluent-signature-24", fluent!("signature_24_regular")),
        ("fluent-calendar-date", fluent!("calendar_date_20_regular")),
        ("fluent-document-one-page", fluent!("document_one_page_16_regular")),
        ("fluent-document-one-page-24", fluent!("document_one_page_24_regular")),
        ("fluent-document-one-page-multiple", fluent!("document_one_page_multiple_16_regular")),
        ("fluent-document-one-page-multiple-24", fluent!("document_one_page_multiple_24_regular")),
        ("fluent-dual-screen-vertical-scroll", fluent!("dual_screen_vertical_scroll_20_regular")),
        ("fluent-dual-screen-vertical-scroll-24", fluent!("dual_screen_vertical_scroll_24_regular")),
        ("fluent-auto-fit-width", fluent!("auto_fit_width_20_regular")),
        ("fluent-auto-fit-width-24", fluent!("auto_fit_width_24_regular")),
        ("fluent-page-fit", fluent!("page_fit_16_regular")),
        ("fluent-page-fit-24", fluent!("page_fit_24_regular")),
        ("fluent-zoom-in", fluent!("zoom_in_16_regular")),
        ("fluent-zoom-in-24", fluent!("zoom_in_24_regular")),
        ("fluent-zoom-out", fluent!("zoom_out_16_regular")),
        ("fluent-ratio-one-to-one", fluent!("ratio_one_to_one_20_regular")),
        ("fluent-ruler", fluent!("ruler_16_regular")),
        ("fluent-panel-left", fluent!("panel_left_16_regular")),
        ("fluent-panel-left-24", fluent!("panel_left_24_regular")),
        ("fluent-split-horizontal", fluent!("split_horizontal_16_regular")),
        ("fluent-book-open", fluent!("book_open_16_regular")),
        ("fluent-book-open-24", fluent!("book_open_24_regular")),
        ("fluent-full-screen-maximize", fluent!("full_screen_maximize_16_regular")),
        ("fluent-full-screen-maximize-24", fluent!("full_screen_maximize_24_regular")),
    ],
)
.with_fills(&[
    ("fluent-home", IconTone::Fill, fluent!("home_16_filled")),
    ("fluent-save", IconTone::Fill, fluent!("save_16_filled")),
    ("fluent-print", IconTone::Fill, fluent!("print_16_filled")),
    ("fluent-folder-open", IconTone::Warm, fluent!("folder_open_16_filled")),
    ("fluent-info", IconTone::Fill, fluent!("info_16_filled")),
    ("fluent-grid", IconTone::Fill, fluent!("grid_16_filled")),
    ("fluent-save-edit", IconTone::Fill, fluent!("save_edit_20_filled")),
    ("fluent-clipboard-paste", IconTone::Fill, fluent!("clipboard_paste_16_filled")),
    ("fluent-clipboard-paste-24", IconTone::Fill, fluent!("clipboard_paste_24_filled")),
    ("fluent-copy", IconTone::Fill, fluent!("copy_16_filled")),
    ("fluent-highlight", IconTone::Warm, fluent!("highlight_16_filled")),
    ("fluent-highlight-24", IconTone::Warm, fluent!("highlight_24_filled")),
    ("fluent-text-edit-style", IconTone::Fill, fluent!("text_edit_style_16_filled")),
    ("fluent-text-edit-style-24", IconTone::Fill, fluent!("text_edit_style_24_filled")),
    ("fluent-hand-left", IconTone::Fill, fluent!("hand_left_16_filled")),
    ("fluent-document-add", IconTone::Good, fluent!("document_add_16_filled")),
    ("fluent-document-add-24", IconTone::Good, fluent!("document_add_24_filled")),
    ("fluent-document-arrow-right", IconTone::Fill, fluent!("document_arrow_right_16_filled")),
    ("fluent-document-arrow-right-24", IconTone::Fill, fluent!("document_arrow_right_24_filled")),
    ("fluent-image", IconTone::Fill, fluent!("image_16_filled")),
    ("fluent-image-24", IconTone::Fill, fluent!("image_24_filled")),
    ("fluent-shapes", IconTone::Fill, fluent!("shapes_16_filled")),
    ("fluent-shapes-24", IconTone::Fill, fluent!("shapes_24_filled")),
    ("fluent-textbox", IconTone::Fill, fluent!("textbox_16_filled")),
    ("fluent-textbox-24", IconTone::Fill, fluent!("textbox_24_filled")),
    ("fluent-bookmark", IconTone::Warm, fluent!("bookmark_16_filled")),
    ("fluent-comment-add", IconTone::Good, fluent!("comment_add_16_filled")),
    ("fluent-comment-add-24", IconTone::Good, fluent!("comment_add_24_filled")),
    ("fluent-document-header-footer", IconTone::Warm, fluent!("document_header_footer_16_filled")),
    ("fluent-document-header-footer-24", IconTone::Warm, fluent!("document_header_footer_24_filled")),
    ("fluent-document-page-number", IconTone::Warm, fluent!("document_page_number_20_filled")),
    ("fluent-color-background", IconTone::Fill, fluent!("color_background_20_filled")),
    ("fluent-color-background-24", IconTone::Fill, fluent!("color_background_24_filled")),
    ("fluent-calendar-date", IconTone::Fill, fluent!("calendar_date_20_filled")),
    ("fluent-document-one-page", IconTone::Fill, fluent!("document_one_page_16_filled")),
    ("fluent-document-one-page-24", IconTone::Fill, fluent!("document_one_page_24_filled")),
    ("fluent-document-one-page-multiple", IconTone::Fill, fluent!("document_one_page_multiple_16_filled")),
    ("fluent-document-one-page-multiple-24", IconTone::Fill, fluent!("document_one_page_multiple_24_filled")),
    ("fluent-dual-screen-vertical-scroll", IconTone::Fill, fluent!("dual_screen_vertical_scroll_20_filled")),
    ("fluent-dual-screen-vertical-scroll-24", IconTone::Fill, fluent!("dual_screen_vertical_scroll_24_filled")),
    ("fluent-page-fit", IconTone::Fill, fluent!("page_fit_16_filled")),
    ("fluent-page-fit-24", IconTone::Fill, fluent!("page_fit_24_filled")),
    ("fluent-zoom-in", IconTone::Fill, fluent!("zoom_in_16_filled")),
    ("fluent-zoom-in-24", IconTone::Fill, fluent!("zoom_in_24_filled")),
    ("fluent-zoom-out", IconTone::Fill, fluent!("zoom_out_16_filled")),
    ("fluent-ratio-one-to-one", IconTone::Fill, fluent!("ratio_one_to_one_20_filled")),
    ("fluent-ruler", IconTone::Fill, fluent!("ruler_16_filled")),
    ("fluent-panel-left", IconTone::Fill, fluent!("panel_left_16_filled")),
    ("fluent-panel-left-24", IconTone::Fill, fluent!("panel_left_24_filled")),
    ("fluent-split-horizontal", IconTone::Fill, fluent!("split_horizontal_16_filled")),
    ("fluent-book-open", IconTone::Fill, fluent!("book_open_16_filled")),
    ("fluent-book-open-24", IconTone::Fill, fluent!("book_open_24_filled")),
]);

/// One of our own colour drawings of `assets/icons/own`, and its drawing for a dark theme.
macro_rules! own {
    ($file:literal) => {
        include_bytes!(concat!("../../../assets/icons/own/", $file, ".svg")) as &[u8]
    };
}

/// What the Fluent set has no drawing for, drawn by us in the same manner: colour originals, never tinted, each with its
/// dark drawing, whose outlines are light.
pub(crate) static OWN: AppIcons = AppIcons::new(
    "own",
    None,
    &[
        ("own-bates", own!("bates")),
        ("own-dropdown", own!("dropdown")),
        ("own-letter-spacing", own!("letter-spacing")),
        ("own-redact", own!("redact")),
        ("own-stamp", own!("stamp")),
        ("own-watermark", own!("watermark")),
    ],
)
.with_dark(&[
    ("own-bates", own!("dark/bates")),
    ("own-dropdown", own!("dark/dropdown")),
    ("own-letter-spacing", own!("dark/letter-spacing")),
    ("own-redact", own!("dark/redact")),
    ("own-stamp", own!("dark/stamp")),
    ("own-watermark", own!("dark/watermark")),
])
.in_colour();

/// Makes the app's icons known to every icon lookup; runs before the first pass.
pub(crate) fn register() {
    register_app_icons(&HALOPDF);
    register_app_icons(&FLUENT);
    register_app_icons(&OWN);
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::behavior::IconId;
    use craft::ui::primitives::{has_icon, icon_names};
    use halopdf_engine::{catalog, commands, links};
    use std::borrow::Cow;

    /// Every icon string the engine carries: groups, items, commands and links.
    fn engine_icons() -> Vec<(String, &'static str)> {
        let mut names = Vec::new();
        for group in catalog::TOOL_GROUPS {
            names.push((format!("group {}", group.id), group.icon));
            for section in group.sections {
                for item in section.items {
                    names.push((format!("item {}", item.label), item.icon));
                }
            }
        }
        for command in commands::COMMANDS {
            names.push((format!("command {}", command.id), command.icon));
        }
        for link in links::LINKS {
            names.push((format!("link {}", link.command), link.icon));
        }
        names
    }

    /// The icon of every command in the app's catalog, which menus and command bars draw beside the command: the
    /// engine's commands and the UI's own.
    fn command_icons() -> Vec<(String, Cow<'static, str>)> {
        let catalog = crate::commands::catalog::catalog(false).expect("the command catalog builds");
        catalog.defs().iter().filter_map(|def| Some((format!("command {}", def.command.id), def.icon.clone()?))).collect()
    }

    /// Every `IconId::new("…")` literal in the UI source outside inline test modules, with its file. A name that
    /// reaches `IconId::new` in a variable isn't seen.
    fn literal_icons() -> Vec<(String, Cow<'static, str>)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![root.clone()];
        let mut names = Vec::new();
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).expect("UI source directory") {
                let path = entry.expect("UI source entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let source = std::fs::read_to_string(&path).expect("UI source file").replace("\r\n", "\n");
                    let code = source.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
                    let file = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
                    for call in code.split("IconId::new(").skip(1) {
                        if let Some((name, _)) = call.trim_start().strip_prefix('"').and_then(|rest| rest.split_once('"')) {
                            names.push((file.clone(), Cow::Owned(name.to_owned())));
                        }
                    }
                }
            }
        }
        names
    }

    /// A name neither the catalogue nor the app set has draws nothing, silently. The catalogue names its icons by
    /// meaning (`chevron_down`), not by the file a set draws for them (`chevron-down`).
    #[test]
    fn every_icon_the_app_names_resolves() {
        register();
        let literals = literal_icons();
        assert!(!literals.is_empty(), "the UI source names icons with IconId::new");
        let named = engine_icons().into_iter().map(|(owner, name)| (owner, Cow::Borrowed(name))).chain(command_icons()).chain(literals);
        let missing: Vec<String> =
            named.filter(|(_, name)| !has_icon(&IconId::from(name.clone()))).map(|(owner, name)| format!("{owner}: {name}")).collect();
        assert!(missing.is_empty(), "icons nobody has: {missing:?}");
        assert!(has_icon(&IconId::new(crate::chrome::HOME_ICON)), "the title bar Home icon resolves");
        for name in ["circle-check", "circle-x", "triangle-alert"] {
            assert!(has_icon(&IconId::new(name)), "signature notice icon {name}");
        }
        // The eight documents the comment tools name stay served.
        for name in
            ["message-square-plus", "type", "highlighter", "move-right", "message-square-quote", "message-square-text", "replace", "paperclip"]
        {
            assert!(has_icon(&IconId::new(name)), "comment tool icon {name}");
        }
    }

    /// `register_app_icons` keeps the catalogue's glyph and only logs a clash, so a shadowing name would draw the
    /// wrong icon without a failure.
    #[test]
    fn the_app_set_never_shadows_a_catalogue_icon() {
        let catalogue = icon_names();
        let shadowing: Vec<&str> =
            HALOPDF.icons.iter().chain(FLUENT.icons).chain(OWN.icons).map(|(name, _)| *name).filter(|name| catalogue.contains(name)).collect();
        assert!(shadowing.is_empty(), "the catalogue already has {shadowing:?}");
    }
}
