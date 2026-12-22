//! Forms ▸ Merge data files into spreadsheet: one row per file, one column per field name.

use halopdf_engine::{merge_data_files, merge_data_files_with_columns};

fn xfdf(name: &str) -> (String, Vec<u8>) {
    let text = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><xfdf xmlns="http://ns.adobe.com/xfdf/"><fields><field name="{name}"><value>Checked</value></field></fields></xfdf>"#
    );
    (format!("{name}.xfdf"), text.into_bytes())
}

/// A name with a comma, a quote, a line feed or a tab becomes a quoted CSV cell, still one column.
#[test]
fn merging_form_data_counts_a_quoted_header_as_one_column() {
    for (name, header) in [
        ("Shipping, notes", "\"Shipping, notes\""),
        ("Say &quot;hi&quot;, ok", "\"Say \"\"hi\"\", ok\""),
        ("Shipping notes", "Shipping notes"),
        ("a&#10;b", "\"a\nb\""),
        ("a&#9;b", "\"a\tb\""),
    ] {
        let (csv, columns) = merge_data_files_with_columns(&[xfdf(name)]).unwrap();
        assert_eq!(columns, 1, "{name}: {csv:?}");
        assert_eq!(csv, format!("{header}\nChecked\n"), "{name}");
        assert_eq!(merge_data_files(&[xfdf(name)]).unwrap(), csv, "the plain merge writes the same sheet");
    }

    // A field with an empty name is one column, not the empty header of a file without fields.
    let (csv, columns) = merge_data_files_with_columns(&[xfdf("")]).unwrap();
    assert_eq!((columns, csv.as_str()), (1, "\nChecked\n"));
    // Files without fields: no column.
    let empty = r#"<?xml version="1.0" encoding="UTF-8"?><xfdf xmlns="http://ns.adobe.com/xfdf/"><fields/></xfdf>"#;
    let (csv, columns) = merge_data_files_with_columns(&[("empty.xfdf".into(), empty.as_bytes().to_vec())]).unwrap();
    assert_eq!((columns, csv.as_str()), (0, "\n\n"));
    // Three files with different names, one of them quoted: three columns in all, a row each.
    let (csv, columns) = merge_data_files_with_columns(&[xfdf("A, B"), xfdf("C"), xfdf("D")]).unwrap();
    assert_eq!(columns, 3);
    assert_eq!(csv, "\"A, B\",C,D\nChecked,,\n,Checked,\n,,Checked\n");
}
