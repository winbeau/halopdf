//! The app's own icon set: the Lucide documents (ISC licence, see assets/icons/LICENSE-lucide.txt) that the
//! built-in catalogue has no icon for. Names the catalogue serves are drawn by the catalogue, so none of them is
//! listed here (`register_app_icons` refuses a clashing name and only logs it).

use halopdf_ui::primitives::{AppIcons, IconTone, register_app_icons};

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
    icon!("badge-check"),
    icon!("book-open"),
    icon!("bookmark-plus"),
    icon!("camera"),
    icon!("check-circle-2"),
    icon!("chevrons-down"),
    icon!("chevrons-up"),
    icon!("circle-check"),
    icon!("circle-help"),
    icon!("circle-x"),
    icon!("clipboard-paste"),
    icon!("clock-3"),
    icon!("code-xml"),
    icon!("columns-2"),
    icon!("columns-3"),
    icon!("copy-plus"),
    icon!("file-check"),
    icon!("file-code"),
    icon!("file-down"),
    icon!("file-input"),
    icon!("file-lock-2"),
    icon!("file-output"),
    icon!("file-pen-line"),
    icon!("file-plus-2"),
    icon!("file-search"),
    icon!("file-spreadsheet"),
    icon!("file-symlink"),
    icon!("file-text"),
    icon!("file-x"),
    icon!("files"),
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
    icon!("shield-check"),
    icon!("signature"),
    icon!("square-dashed-mouse-pointer"),
    icon!("sticky-note"),
    icon!("tag"),
    icon!("text-cursor-input"),
    icon!("text-select"),
    icon!("trash-2"),
    icon!("triangle-alert"),
    icon!("type"),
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
        ("fluent-home-24", fluent!("home_24_regular")),
        ("fluent-clock-24", fluent!("clock_24_regular")),
        ("fluent-folder-open-24", fluent!("folder_open_24_regular")),
        ("fluent-keyboard-24", fluent!("keyboard_24_regular")),
        ("fluent-settings-24", fluent!("settings_24_regular")),
        ("fluent-settings-32", fluent!("settings_32_regular")),
        ("fluent-color-32", fluent!("color_32_regular")),
        ("fluent-globe-32", fluent!("globe_32_regular")),
        ("fluent-eye-32", fluent!("eye_32_regular")),
        ("fluent-edit-32", fluent!("edit_32_regular")),
        ("fluent-comment-text-32", fluent!("comment_text_32_regular")),
        ("fluent-form-32", fluent!("form_32_regular")),
        ("fluent-print-32", fluent!("print_32_regular")),
        ("fluent-star", fluent!("star_16_regular")),
        ("fluent-star-filled", fluent!("star_16_filled")),
        ("fluent-more", fluent!("more_horizontal_16_regular")),
        ("fluent-chevron-right", fluent!("chevron_right_16_regular")),
        ("fluent-save", fluent!("save_16_regular")),
        ("fluent-save-24", fluent!("save_24_regular")),
        ("fluent-undo", fluent!("arrow_undo_16_regular")),
        ("fluent-redo", fluent!("arrow_redo_16_regular")),
        ("fluent-print", fluent!("print_16_regular")),
        ("fluent-search", fluent!("search_16_regular")),
        ("fluent-search-24", fluent!("search_24_regular")),
        ("fluent-chevron-down", fluent!("chevron_down_16_regular")),
        ("fluent-folder-open", fluent!("folder_open_16_regular")),
        ("fluent-info", fluent!("info_16_regular")),
        ("fluent-grid", fluent!("grid_16_regular")),
        ("fluent-grid-24", fluent!("grid_24_regular")),
        ("fluent-save-edit", fluent!("save_edit_20_regular")),
        ("fluent-clipboard-paste", fluent!("clipboard_paste_16_regular")),
        ("fluent-clipboard-paste-24", fluent!("clipboard_paste_24_regular")),
        ("fluent-cut", fluent!("cut_16_regular")),
        ("fluent-copy", fluent!("copy_16_regular")),
        ("fluent-copy-24", fluent!("copy_24_regular")),
        ("fluent-paint-brush", fluent!("paint_brush_16_regular")),
        ("fluent-text-clear-formatting", fluent!("text_clear_formatting_16_regular")),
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
        ("fluent-ruler-24", fluent!("ruler_24_regular")),
        ("fluent-panel-left", fluent!("panel_left_16_regular")),
        ("fluent-panel-left-24", fluent!("panel_left_24_regular")),
        ("fluent-split-horizontal", fluent!("split_horizontal_16_regular")),
        ("fluent-book-open", fluent!("book_open_16_regular")),
        ("fluent-book-open-24", fluent!("book_open_24_regular")),
        ("fluent-full-screen-maximize", fluent!("full_screen_maximize_16_regular")),
        ("fluent-full-screen-maximize-24", fluent!("full_screen_maximize_24_regular")),
        ("fluent-ink-stroke-24", fluent!("ink_stroke_24_regular")),
        ("fluent-eraser", fluent!("eraser_20_regular")),
        ("fluent-eraser-24", fluent!("eraser_24_regular")),
        ("fluent-line", fluent!("line_20_regular")),
        ("fluent-line-24", fluent!("line_24_regular")),
        ("fluent-arrow-up-right", fluent!("arrow_up_right_16_regular")),
        ("fluent-arrow-up-right-24", fluent!("arrow_up_right_24_regular")),
        ("fluent-rectangle-landscape", fluent!("rectangle_landscape_16_regular")),
        ("fluent-rectangle-landscape-24", fluent!("rectangle_landscape_24_regular")),
        ("fluent-oval", fluent!("oval_16_regular")),
        ("fluent-oval-24", fluent!("oval_24_regular")),
        ("fluent-pentagon", fluent!("pentagon_20_regular")),
        ("fluent-data-line", fluent!("data_line_16_regular")),
        ("fluent-cloud", fluent!("cloud_16_regular")),
        ("fluent-scale-fit", fluent!("scale_fit_16_regular")),
        ("fluent-options", fluent!("options_16_regular")),
        ("fluent-options-24", fluent!("options_24_regular")),
        ("fluent-arrow-rotate-clockwise", fluent!("arrow_rotate_clockwise_16_regular")),
        ("fluent-arrow-rotate-clockwise-24", fluent!("arrow_rotate_clockwise_24_regular")),
        ("fluent-arrow-rotate-counterclockwise", fluent!("arrow_rotate_counterclockwise_16_regular")),
        ("fluent-crop", fluent!("crop_16_regular")),
        ("fluent-crop-24", fluent!("crop_24_regular")),
        ("fluent-document-margins", fluent!("document_margins_20_regular")),
        ("fluent-document-landscape", fluent!("document_landscape_20_regular")),
        ("fluent-document-arrow-up", fluent!("document_arrow_up_16_regular")),
        ("fluent-document-arrow-up-24", fluent!("document_arrow_up_24_regular")),
        ("fluent-document-sync", fluent!("document_sync_16_regular")),
        ("fluent-document-sync-24", fluent!("document_sync_24_regular")),
        ("fluent-delete", fluent!("delete_16_regular")),
        ("fluent-delete-24", fluent!("delete_24_regular")),
        ("fluent-document-copy", fluent!("document_copy_16_regular")),
        ("fluent-arrow-sort", fluent!("arrow_sort_16_regular")),
        ("fluent-merge", fluent!("merge_16_regular")),
        ("fluent-merge-24", fluent!("merge_24_regular")),
        ("fluent-split-vertical", fluent!("split_vertical_16_regular")),
        ("fluent-split-vertical-24", fluent!("split_vertical_24_regular")),
        ("fluent-form", fluent!("form_20_regular")),
        ("fluent-form-24", fluent!("form_24_regular")),
        ("fluent-scan-dash", fluent!("scan_dash_16_regular")),
        ("fluent-scan-dash-24", fluent!("scan_dash_24_regular")),
        ("fluent-text-field", fluent!("text_field_16_regular")),
        ("fluent-checkbox-checked", fluent!("checkbox_checked_16_regular")),
        ("fluent-radio-button", fluent!("radio_button_16_regular")),
        ("fluent-button", fluent!("button_16_regular")),
        ("fluent-edit", fluent!("edit_16_regular")),
        ("fluent-edit-24", fluent!("edit_24_regular")),
        ("fluent-checkmark", fluent!("checkmark_16_regular")),
        ("fluent-dismiss", fluent!("dismiss_16_regular")),
        ("fluent-circle-small", fluent!("circle_small_20_regular")),
        ("fluent-certificate", fluent!("certificate_16_regular")),
        ("fluent-certificate-24", fluent!("certificate_24_regular")),
        ("fluent-ribbon-star", fluent!("ribbon_star_20_regular")),
        ("fluent-ribbon-star-24", fluent!("ribbon_star_24_regular")),
        ("fluent-shield-checkmark", fluent!("shield_checkmark_16_regular")),
        ("fluent-shield-checkmark-24", fluent!("shield_checkmark_24_regular")),
        ("fluent-panel-right", fluent!("panel_right_16_regular")),
        ("fluent-comment-arrow-left", fluent!("comment_arrow_left_16_regular")),
        ("fluent-comment-arrow-right", fluent!("comment_arrow_right_16_regular")),
        ("fluent-comment-multiple", fluent!("comment_multiple_16_regular")),
        ("fluent-comment-multiple-24", fluent!("comment_multiple_24_regular")),
        ("fluent-pin", fluent!("pin_16_regular")),
        ("fluent-document-split-hint", fluent!("document_split_hint_16_regular")),
        ("fluent-document-split-hint-24", fluent!("document_split_hint_24_regular")),
        ("fluent-checkmark-circle", fluent!("checkmark_circle_16_regular")),
        ("fluent-checkmark-circle-24", fluent!("checkmark_circle_24_regular")),
        ("fluent-document-search", fluent!("document_search_16_regular")),
        ("fluent-broom", fluent!("broom_16_regular")),
        ("fluent-lock-closed", fluent!("lock_closed_16_regular")),
        ("fluent-lock-closed-24", fluent!("lock_closed_24_regular")),
        ("fluent-shield-lock", fluent!("shield_lock_16_regular")),
        ("fluent-shield-lock-24", fluent!("shield_lock_24_regular")),
        ("fluent-accessibility-checkmark", fluent!("accessibility_checkmark_20_regular")),
        ("fluent-accessibility-checkmark-24", fluent!("accessibility_checkmark_24_regular")),
        ("fluent-text-word-count", fluent!("text_word_count_20_regular")),
        ("fluent-text-word-count-24", fluent!("text_word_count_24_regular")),
        ("fluent-scan-text", fluent!("scan_text_16_regular")),
        ("fluent-scan-text-24", fluent!("scan_text_24_regular")),
        ("fluent-sparkle", fluent!("sparkle_16_regular")),
        ("fluent-settings", fluent!("settings_16_regular")),
        ("fluent-image-arrow-forward", fluent!("image_arrow_forward_20_regular")),
        ("fluent-image-arrow-forward-24", fluent!("image_arrow_forward_24_regular")),
        ("fluent-group-dismiss", fluent!("group_dismiss_20_regular")),
        ("fluent-flip-horizontal", fluent!("flip_horizontal_16_regular")),
        ("fluent-flip-vertical", fluent!("flip_vertical_16_regular")),
        ("fluent-position-to-front", fluent!("position_to_front_20_regular")),
        ("fluent-position-to-front-24", fluent!("position_to_front_24_regular")),
        ("fluent-position-to-back", fluent!("position_to_back_20_regular")),
        ("fluent-position-forward", fluent!("position_forward_20_regular")),
        ("fluent-position-backward", fluent!("position_backward_20_regular")),
        ("fluent-color", fluent!("color_16_regular")),
        ("fluent-color-24", fluent!("color_24_regular")),
        ("fluent-line-thickness", fluent!("line_thickness_20_regular")),
        ("fluent-line-thickness-24", fluent!("line_thickness_24_regular")),
        ("fluent-transparency-square", fluent!("transparency_square_16_regular")),
        ("fluent-comment-text", fluent!("comment_text_16_regular")),
        ("fluent-comment-text-24", fluent!("comment_text_24_regular")),
        ("fluent-arrow-reply", fluent!("arrow_reply_16_regular")),
        ("fluent-arrow-reply-24", fluent!("arrow_reply_24_regular")),
        ("fluent-table-simple", fluent!("table_simple_16_regular")),
        ("fluent-table-simple-24", fluent!("table_simple_24_regular")),
        ("fluent-align-left", fluent!("align_left_16_regular")),
        ("fluent-align-left-24", fluent!("align_left_24_regular")),
        ("fluent-align-space-evenly-horizontal", fluent!("align_space_evenly_horizontal_20_regular")),
        ("fluent-square-multiple", fluent!("square_multiple_16_regular")),
        ("fluent-text-strikethrough", fluent!("text_strikethrough_16_regular")),
        ("fluent-text-add", fluent!("text_add_20_regular")),
        ("fluent-arrow-import", fluent!("arrow_import_16_regular")),
        ("fluent-arrow-export", fluent!("arrow_export_16_regular")),
        ("fluent-document-text", fluent!("document_text_16_regular")),
        ("fluent-layer-diagonal", fluent!("layer_diagonal_16_regular")),
        ("fluent-text-bullet-list", fluent!("text_bullet_list_16_regular")),
        ("fluent-target", fluent!("target_16_regular")),
        ("fluent-data-area", fluent!("data_area_20_regular")),
        ("fluent-pen", fluent!("pen_16_regular")),
    ],
)
.with_fills(&[
    ("fluent-home", IconTone::Fill, fluent!("home_16_filled")),
    ("fluent-home-24", IconTone::Fill, fluent!("home_24_filled")),
    ("fluent-clock-24", IconTone::Fill, fluent!("clock_24_filled")),
    ("fluent-folder-open-24", IconTone::Warm, fluent!("folder_open_24_filled")),
    ("fluent-keyboard-24", IconTone::Fill, fluent!("keyboard_24_filled")),
    ("fluent-settings-24", IconTone::Fill, fluent!("settings_24_filled")),
    ("fluent-settings-32", IconTone::Fill, fluent!("settings_32_filled")),
    ("fluent-color-32", IconTone::Warm, fluent!("color_32_filled")),
    ("fluent-globe-32", IconTone::Fill, fluent!("globe_32_filled")),
    ("fluent-eye-32", IconTone::Fill, fluent!("eye_32_filled")),
    ("fluent-edit-32", IconTone::Warm, fluent!("edit_32_filled")),
    ("fluent-comment-text-32", IconTone::Warm, fluent!("comment_text_32_filled")),
    ("fluent-form-32", IconTone::Good, fluent!("form_32_filled")),
    ("fluent-print-32", IconTone::Fill, fluent!("print_32_filled")),
    ("fluent-star", IconTone::Warm, fluent!("star_16_filled")),
    ("fluent-save", IconTone::Fill, fluent!("save_16_filled")),
    ("fluent-save-24", IconTone::Fill, fluent!("save_24_filled")),
    ("fluent-print", IconTone::Fill, fluent!("print_16_filled")),
    ("fluent-folder-open", IconTone::Warm, fluent!("folder_open_16_filled")),
    ("fluent-info", IconTone::Fill, fluent!("info_16_filled")),
    ("fluent-grid", IconTone::Fill, fluent!("grid_16_filled")),
    ("fluent-grid-24", IconTone::Fill, fluent!("grid_24_filled")),
    ("fluent-save-edit", IconTone::Fill, fluent!("save_edit_20_filled")),
    ("fluent-clipboard-paste", IconTone::Fill, fluent!("clipboard_paste_16_filled")),
    ("fluent-clipboard-paste-24", IconTone::Fill, fluent!("clipboard_paste_24_filled")),
    ("fluent-copy", IconTone::Fill, fluent!("copy_16_filled")),
    ("fluent-paint-brush", IconTone::Warm, fluent!("paint_brush_16_filled")),
    ("fluent-copy-24", IconTone::Fill, fluent!("copy_24_filled")),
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
    ("fluent-ruler-24", IconTone::Fill, fluent!("ruler_24_filled")),
    ("fluent-panel-left", IconTone::Fill, fluent!("panel_left_16_filled")),
    ("fluent-panel-left-24", IconTone::Fill, fluent!("panel_left_24_filled")),
    ("fluent-split-horizontal", IconTone::Fill, fluent!("split_horizontal_16_filled")),
    ("fluent-book-open", IconTone::Fill, fluent!("book_open_16_filled")),
    ("fluent-book-open-24", IconTone::Fill, fluent!("book_open_24_filled")),
    ("fluent-ink-stroke-24", IconTone::Fill, fluent!("ink_stroke_24_filled")),
    ("fluent-eraser", IconTone::Fill, fluent!("eraser_20_filled")),
    ("fluent-eraser-24", IconTone::Fill, fluent!("eraser_24_filled")),
    ("fluent-rectangle-landscape", IconTone::Fill, fluent!("rectangle_landscape_16_filled")),
    ("fluent-rectangle-landscape-24", IconTone::Fill, fluent!("rectangle_landscape_24_filled")),
    ("fluent-oval", IconTone::Fill, fluent!("oval_16_filled")),
    ("fluent-oval-24", IconTone::Fill, fluent!("oval_24_filled")),
    ("fluent-pentagon", IconTone::Fill, fluent!("pentagon_20_filled")),
    ("fluent-data-line", IconTone::Fill, fluent!("data_line_16_filled")),
    ("fluent-cloud", IconTone::Fill, fluent!("cloud_16_filled")),
    ("fluent-scale-fit", IconTone::Fill, fluent!("scale_fit_16_filled")),
    ("fluent-options", IconTone::Fill, fluent!("options_16_filled")),
    ("fluent-options-24", IconTone::Fill, fluent!("options_24_filled")),
    ("fluent-document-margins", IconTone::Fill, fluent!("document_margins_20_filled")),
    ("fluent-document-landscape", IconTone::Fill, fluent!("document_landscape_20_filled")),
    ("fluent-document-arrow-up", IconTone::Fill, fluent!("document_arrow_up_16_filled")),
    ("fluent-document-arrow-up-24", IconTone::Fill, fluent!("document_arrow_up_24_filled")),
    ("fluent-document-sync", IconTone::Fill, fluent!("document_sync_16_filled")),
    ("fluent-document-sync-24", IconTone::Fill, fluent!("document_sync_24_filled")),
    ("fluent-delete", IconTone::Bad, fluent!("delete_16_filled")),
    ("fluent-delete-24", IconTone::Bad, fluent!("delete_24_filled")),
    ("fluent-document-copy", IconTone::Fill, fluent!("document_copy_16_filled")),
    ("fluent-split-vertical", IconTone::Fill, fluent!("split_vertical_16_filled")),
    ("fluent-split-vertical-24", IconTone::Fill, fluent!("split_vertical_24_filled")),
    ("fluent-form", IconTone::Fill, fluent!("form_20_filled")),
    ("fluent-form-24", IconTone::Fill, fluent!("form_24_filled")),
    ("fluent-text-field", IconTone::Fill, fluent!("text_field_16_filled")),
    ("fluent-checkbox-checked", IconTone::Fill, fluent!("checkbox_checked_16_filled")),
    ("fluent-radio-button", IconTone::Fill, fluent!("radio_button_16_filled")),
    ("fluent-button", IconTone::Fill, fluent!("button_16_filled")),
    ("fluent-edit", IconTone::Fill, fluent!("edit_16_filled")),
    ("fluent-edit-24", IconTone::Fill, fluent!("edit_24_filled")),
    ("fluent-certificate", IconTone::Warm, fluent!("certificate_16_filled")),
    ("fluent-certificate-24", IconTone::Warm, fluent!("certificate_24_filled")),
    ("fluent-ribbon-star", IconTone::Warm, fluent!("ribbon_star_20_filled")),
    ("fluent-ribbon-star-24", IconTone::Warm, fluent!("ribbon_star_24_filled")),
    ("fluent-shield-checkmark", IconTone::Good, fluent!("shield_checkmark_16_filled")),
    ("fluent-shield-checkmark-24", IconTone::Good, fluent!("shield_checkmark_24_filled")),
    ("fluent-panel-right", IconTone::Fill, fluent!("panel_right_16_filled")),
    ("fluent-comment-arrow-left", IconTone::Fill, fluent!("comment_arrow_left_16_filled")),
    ("fluent-comment-arrow-right", IconTone::Fill, fluent!("comment_arrow_right_16_filled")),
    ("fluent-comment-multiple", IconTone::Fill, fluent!("comment_multiple_16_filled")),
    ("fluent-comment-multiple-24", IconTone::Fill, fluent!("comment_multiple_24_filled")),
    ("fluent-pin", IconTone::Fill, fluent!("pin_16_filled")),
    ("fluent-document-split-hint", IconTone::Fill, fluent!("document_split_hint_16_filled")),
    ("fluent-document-split-hint-24", IconTone::Fill, fluent!("document_split_hint_24_filled")),
    ("fluent-checkmark-circle", IconTone::Good, fluent!("checkmark_circle_16_filled")),
    ("fluent-checkmark-circle-24", IconTone::Good, fluent!("checkmark_circle_24_filled")),
    ("fluent-document-search", IconTone::Fill, fluent!("document_search_16_filled")),
    ("fluent-broom", IconTone::Bad, fluent!("broom_16_filled")),
    ("fluent-lock-closed", IconTone::Warm, fluent!("lock_closed_16_filled")),
    ("fluent-lock-closed-24", IconTone::Warm, fluent!("lock_closed_24_filled")),
    ("fluent-shield-lock", IconTone::Fill, fluent!("shield_lock_16_filled")),
    ("fluent-shield-lock-24", IconTone::Fill, fluent!("shield_lock_24_filled")),
    ("fluent-accessibility-checkmark", IconTone::Fill, fluent!("accessibility_checkmark_20_filled")),
    ("fluent-accessibility-checkmark-24", IconTone::Fill, fluent!("accessibility_checkmark_24_filled")),
    ("fluent-scan-text", IconTone::Fill, fluent!("scan_text_16_filled")),
    ("fluent-scan-text-24", IconTone::Fill, fluent!("scan_text_24_filled")),
    ("fluent-sparkle", IconTone::Warm, fluent!("sparkle_16_filled")),
    ("fluent-settings", IconTone::Fill, fluent!("settings_16_filled")),
    ("fluent-image-arrow-forward", IconTone::Fill, fluent!("image_arrow_forward_20_filled")),
    ("fluent-image-arrow-forward-24", IconTone::Fill, fluent!("image_arrow_forward_24_filled")),
    ("fluent-group-dismiss", IconTone::Fill, fluent!("group_dismiss_20_filled")),
    ("fluent-flip-horizontal", IconTone::Fill, fluent!("flip_horizontal_16_filled")),
    ("fluent-flip-vertical", IconTone::Fill, fluent!("flip_vertical_16_filled")),
    ("fluent-position-to-front", IconTone::Fill, fluent!("position_to_front_20_filled")),
    ("fluent-position-to-front-24", IconTone::Fill, fluent!("position_to_front_24_filled")),
    ("fluent-position-to-back", IconTone::Fill, fluent!("position_to_back_20_filled")),
    ("fluent-position-forward", IconTone::Fill, fluent!("position_forward_20_filled")),
    ("fluent-position-backward", IconTone::Fill, fluent!("position_backward_20_filled")),
    ("fluent-color", IconTone::Fill, fluent!("color_16_filled")),
    ("fluent-color-24", IconTone::Fill, fluent!("color_24_filled")),
    ("fluent-transparency-square", IconTone::Fill, fluent!("transparency_square_16_filled")),
    ("fluent-comment-text", IconTone::Fill, fluent!("comment_text_16_filled")),
    ("fluent-comment-text-24", IconTone::Fill, fluent!("comment_text_24_filled")),
    ("fluent-table-simple", IconTone::Fill, fluent!("table_simple_16_filled")),
    ("fluent-table-simple-24", IconTone::Fill, fluent!("table_simple_24_filled")),
    ("fluent-align-left", IconTone::Fill, fluent!("align_left_16_filled")),
    ("fluent-align-left-24", IconTone::Fill, fluent!("align_left_24_filled")),
    ("fluent-align-space-evenly-horizontal", IconTone::Fill, fluent!("align_space_evenly_horizontal_20_filled")),
    ("fluent-square-multiple", IconTone::Fill, fluent!("square_multiple_16_filled")),
    ("fluent-document-text", IconTone::Fill, fluent!("document_text_16_filled")),
    ("fluent-layer-diagonal", IconTone::Fill, fluent!("layer_diagonal_16_filled")),
    ("fluent-data-area", IconTone::Fill, fluent!("data_area_20_filled")),
    ("fluent-pen", IconTone::Fill, fluent!("pen_16_filled")),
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
        ("conv-blank-pdf", own!("conv-blank-pdf")),
        ("conv-clip-pdf", own!("conv-clip-pdf")),
        ("conv-compress-pdf", own!("conv-compress-pdf")),
        ("conv-excel-pdf", own!("conv-excel-pdf")),
        ("conv-file-pdf", own!("conv-file-pdf")),
        ("conv-img-pdf", own!("conv-img-pdf")),
        ("conv-pdf-html", own!("conv-pdf-html")),
        ("conv-pdf-img", own!("conv-pdf-img")),
        ("conv-pdf-ppt", own!("conv-pdf-ppt")),
        ("conv-pdf-rtf", own!("conv-pdf-rtf")),
        ("conv-pdf-text", own!("conv-pdf-text")),
        ("conv-pdf-word", own!("conv-pdf-word")),
        ("conv-pdfa", own!("conv-pdfa")),
        ("conv-ppt-pdf", own!("conv-ppt-pdf")),
        ("conv-word-pdf", own!("conv-word-pdf")),
        ("own-bates", own!("bates")),
        ("halopdf-document", include_bytes!("../../../assets/app-icon/halopdf-document.svg") as &[u8]),
        ("own-dropdown", own!("dropdown")),
        ("own-letter-spacing", own!("letter-spacing")),
        ("own-redact", own!("redact")),
        ("own-seal", own!("seal")),
        ("own-squiggly", own!("squiggly")),
        ("own-stamp", own!("stamp")),
        ("own-watermark", own!("watermark")),
    ],
)
.with_dark(&[
    ("conv-blank-pdf", own!("dark/conv-blank-pdf")),
    ("conv-clip-pdf", own!("dark/conv-clip-pdf")),
    ("conv-compress-pdf", own!("dark/conv-compress-pdf")),
    ("conv-excel-pdf", own!("dark/conv-excel-pdf")),
    ("conv-file-pdf", own!("dark/conv-file-pdf")),
    ("conv-img-pdf", own!("dark/conv-img-pdf")),
    ("conv-pdf-html", own!("dark/conv-pdf-html")),
    ("conv-pdf-img", own!("dark/conv-pdf-img")),
    ("conv-pdf-ppt", own!("dark/conv-pdf-ppt")),
    ("conv-pdf-rtf", own!("dark/conv-pdf-rtf")),
    ("conv-pdf-text", own!("dark/conv-pdf-text")),
    ("conv-pdf-word", own!("dark/conv-pdf-word")),
    ("conv-pdfa", own!("dark/conv-pdfa")),
    ("conv-ppt-pdf", own!("dark/conv-ppt-pdf")),
    ("conv-word-pdf", own!("dark/conv-word-pdf")),
    ("own-bates", own!("dark/bates")),
    ("own-dropdown", own!("dark/dropdown")),
    ("own-letter-spacing", own!("dark/letter-spacing")),
    ("own-redact", own!("dark/redact")),
    ("own-seal", own!("dark/seal")),
    ("own-squiggly", own!("dark/squiggly")),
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
    use halopdf_behavior::IconId;
    use halopdf_engine::{catalog, commands, links};
    use halopdf_ui::primitives::{has_icon, icon_names};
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
