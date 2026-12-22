//! The crate's integration tests, linked into one test binary.

mod support {
    pub mod font_fixture;
    pub mod office;
    pub mod pdf;
}

mod accessibility;
mod actions;
mod attachments;
mod big_file_edits;
mod bookmark_position;
mod calculation_order;
mod check_box_exports;
mod clipped_image;
mod combo_values;
mod comment_groups;
mod comment_reshape;
mod comment_states;
mod compare_marks;
mod dingbat_check_box;
mod document_fonts;
mod document_info;
mod fdf_comments;
mod fill_sign;
mod find_replace;
mod form_edit_reads;
mod form_properties;
mod form_rotation;
mod hostile_edits;
mod hostile_input;
mod image_flip;
mod insert_attachments;
mod marked_content_isolation;
mod merge_data;
mod ocr_edit;
mod office_export;
mod office_export_images;
mod office_import;
mod optimize_merge;
mod page_damage;
mod page_delete_destinations;
mod page_templates;
mod print_job;
mod printer_marks;
mod private_image_resize;
mod private_page_data;
mod private_text_glyphs;
mod redact_drawings;
mod redact_losses;
mod redact_search;
mod rename_name_length;
mod save;
mod suggest_outline;
mod text_box_fill;
mod text_links;
mod text_preview;
mod text_reading;
