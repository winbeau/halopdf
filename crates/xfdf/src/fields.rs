//! The field values of an XFDF file, read without applying them to a PDF. The text the names and values expand to is
//! charged before it is copied (`walk_xfdf`).

use super::DataError;
use super::common::{check_form_xml_depth, parse_form_xml, walk_xfdf};

/// Read field names and values in file order. This does not apply values to a PDF.
/// UTF-8 replacement and leading BOM/space handling retain the source app policy.
pub(crate) fn read_fields(bytes: &[u8]) -> Result<Vec<(String, Vec<String>)>, DataError> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    check_form_xml_depth(text)?;
    let root = parse_form_xml(text).map_err(|_| DataError::UnknownFormat)?;
    if root.local() != "xfdf" {
        return Err(DataError::UnknownFormat);
    }
    let mut values = Vec::new();
    if let Some(fields) = root.child(halopdf_xml::Local("fields")) {
        walk_xfdf(fields, "", &mut values, 0, &mut 0)?;
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::super::common::MAX_XFDF_TEXT;
    use super::*;

    #[test]
    fn field_order_empty_rich_and_split_values() {
        let xml = b"<xfdf><fields><field name='parent'><field name='child'><value>a<!--x-->b</value><value>c</value></field></field><field name='empty'/><field name='rich'><value-richtext>skip</value-richtext></field><field name='parent.child'><value>last</value></field></fields></xfdf>";
        assert_eq!(
            read_fields(xml).unwrap(),
            vec![("parent.child".into(), vec!["ab".into(), "c".into()]), ("empty".into(), vec![]), ("parent.child".into(), vec!["last".into()])]
        );
    }
    #[test]
    fn bounds_and_strict_xml_hardening() {
        assert_eq!(read_fields(b"<other/>"), Err(DataError::UnknownFormat));
        assert!(read_fields(b"<!DOCTYPE xfdf><xfdf/>").is_err());
        assert!(read_fields(b"<xfdf a='1' a='2'/>").is_err());
        let text = format!("<xfdf><fields>{}{}{}</fields></xfdf>", "<field name='n'>".repeat(65), "<value>x</value>", "</field>".repeat(65));
        assert!(read_fields(text.as_bytes()).is_err());
        let fields = parse_form_xml("<fields><field name='parent'><value-richtext/></field></fields>").unwrap();
        let mut out = Vec::new();
        assert!(walk_xfdf(&fields, "", &mut out, 0, &mut (MAX_XFDF_TEXT - 5)).is_err());
        assert!(out.is_empty());
        walk_xfdf(&fields, "", &mut out, 0, &mut (MAX_XFDF_TEXT - 6)).unwrap();
    }
}
