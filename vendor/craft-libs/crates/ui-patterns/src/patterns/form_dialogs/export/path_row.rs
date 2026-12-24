//! `OutputPathRow`: where a render or an export goes, as a template list and the resulting file name as a link.


craft_ui::words! {
    /// The words of the output path row.
    pub struct OutputPathWords {
        output_to: "outputPath.outputTo" = "Output To";
        templates: "outputPath.templates" = "Template";
        browse: "outputPath.browse" = "Choose File…";
        edit_template: "outputPath.editTemplate" = "Alt-click to edit the template";
    }
}

