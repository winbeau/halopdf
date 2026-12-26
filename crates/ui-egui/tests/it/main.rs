//! The crate's integration tests, linked into one test binary. `perf.rs` keeps its own process:
//! its frame-time budgets would charge each measurement for the other tests running beside it.

mod support;

/// Tests that render pixels (`h.render()`) take this first, so only one wgpu device exists at a
/// time. Lavapipe crashes when another test creates its Vulkan instance meanwhile (segfault in
/// `vkCreateSampler` during a concurrent `vkCreateInstance`). On machines without a GPU, wgpu falls
/// back to Microsoft's WARP, whose ARM64 pixel-shader JIT crashes (access violation in
/// `d3d10warp!PixelJitProgram::ClassifyVars`) when two devices compile at once, as on GitHub's
/// Windows 11 ARM64 runner. Hold it for the whole test (declared before the harness, so it's
/// released after the device is dropped).
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn gpu() -> std::sync::MutexGuard<'static, ()> {
    // A test that panicked while holding it leaves nothing to clean up.
    GPU.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

mod accessibility;
mod actions;
mod animate;
mod attach_picker_target;
mod attachment_row;
mod autoscroll;
mod bates_files;
mod bookmark_position;
mod bookmarks;
mod bulk_fields;
mod buttons;
mod camera;
mod column_select;
mod combine_grid;
mod commands;
mod commands_and_quit;
mod comment_pin;
mod comments;
mod compare;
mod content;
mod context_menus;
mod contrast;
mod create;
mod date_format;
mod dialog_chrome;
mod dialog_options;
mod docking;
mod document_links;
mod edit;
mod editing;
mod editor_taps;
mod embedded_links;
mod english_left;
mod everyday;
mod export;
mod fill_sign;
mod find_replace;
mod first_tabs;
mod folders;
mod fonts;
mod form_reminder;
mod format_painter;
mod format_room;
mod forms;
mod guide;
mod home;
mod identity;
mod javascript;
mod languages;
mod layer_actions;
mod left_signatures;
mod legacy_settings;
mod links;
mod lost_bookmarks;
mod lost_combine;
mod lost_comments;
mod lost_forms;
mod lost_layout;
mod lost_organize;
mod lost_print;
mod lost_save_prompt;
mod lost_signatures;
mod lost_text_select;
mod lost_view;
mod marks;
mod measuring;
mod min_window;
mod missing_pages;
mod navigation;
mod object_selection;
mod object_tabs;
mod ocr;
mod office_look;
mod open_action;
mod open_errors;
mod optimize;
mod organize_drag;
mod over_text;
mod page_damage;
mod page_interactions;
mod page_view;
mod pageboxes;
mod panel_snapshots;
mod paragraph_spacing;
mod paste_ownership;
mod pdf_links;
mod phone_photos;
mod pickers;
mod pinned_tools;
mod pointer;
mod portfolio;
mod preferences;
mod preferences_pages;
mod prepare;
mod print;
mod print_custom_paper_names;
mod print_dialog;
mod print_late_printer_list;
mod properties_session;
mod protect;
mod reading_colors;
mod recent_files;
mod recovery;
mod redact;
mod reload;
mod save_refusals;
mod saved_settings;
mod scan_clean;
mod script_noop;
mod scrollbars;
mod seals;
mod search_position;
mod selection_bar;
mod show_boxes;
mod side_panels;
mod signing;
mod slanted_text;
mod snapshot_tabs;
mod split_view;
mod split_view_edits;
mod split_view_find;
mod split_view_render;
mod stamps;
mod startup_options;
mod status_layers;
mod text_choice;
mod text_dialogs;
mod text_format;
mod text_press;
mod text_select;
mod theme;
mod title_bar;
mod tool_dialogs;
mod trust_signer;
mod ui;
mod view;
mod viewer;
mod viewer_prefs;
mod xfa;
