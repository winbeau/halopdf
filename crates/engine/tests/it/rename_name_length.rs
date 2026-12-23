//! A file name is limited in bytes (UTF-8 on ext4 and APFS) and UTF-16 units (NTFS), not in
//! characters, so a long name of wide characters has to be refused before the rename fails.

use std::path::Path;

use halopdf_engine::{RenameError, new_file_name};

fn name(typed: &str) -> Result<String, RenameError> {
    // Keep the component-length boundary separate from the platform's full-path limit.
    new_file_name(Path::new("report.pdf"), typed)
}

#[test]
fn a_name_over_255_bytes_is_refused() {
    // 94 characters of 3 bytes each: 282 bytes, then ".pdf" makes 286. Under 255 characters.
    let cjk = "年".repeat(94);
    assert!(cjk.chars().count() < 255);
    assert!(matches!(name(&cjk), Err(RenameError::Invalid(_))), "282 bytes of CJK must be refused");

    // 251 ASCII characters + ".pdf" is exactly 255 bytes: accepted.
    let exact = "x".repeat(251);
    assert_eq!(name(&exact), Ok(format!("{exact}.pdf")));

    // One more byte is refused.
    assert!(matches!(name(&"x".repeat(252)), Err(RenameError::Invalid(_))));

    // 80 CJK characters + ".pdf" is 244 bytes: accepted.
    let short = "年".repeat(80);
    assert_eq!(name(&short), Ok(format!("{short}.pdf")));

    // Characters outside the BMP take 2 UTF-16 units and 4 bytes: 63 + ".pdf" is 256 bytes.
    assert!(matches!(name(&"😀".repeat(63)), Err(RenameError::Invalid(_))));
}

/// Split by bookmarks names each part after the document and the bookmark. A title of more than 255
/// bytes, some eighty Chinese characters, made a name no file system takes, and the split stopped there.
#[test]
fn a_part_named_after_a_long_bookmark_can_be_written() {
    let dir = std::env::temp_dir().join(format!("halopdf-long-bookmark-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let long = "第一章 总则与适用范围".repeat(20);
    for stem in ["report", &"年".repeat(60), &"x".repeat(251)] {
        let mut s = halopdf_engine::Session::new();
        let bytes = s.create_blank(200.0, 300.0, 3).unwrap();
        let id = s.open(format!("{stem}.pdf"), None, bytes, None).unwrap();
        for (index, title) in ["Short", &long].into_iter().enumerate() {
            let mark = halopdf_engine::Edit::AddBookmark { parent: vec![], index, title: title.into(), page: index, left: None, top: None };
            s.apply(id, mark).unwrap();
        }
        let marks = s.bookmark_splits(id);
        assert_eq!(marks[0], (0, "Short".to_string()), "{stem}");
        assert!(marks[1].1.chars().count() > 4 && long.starts_with(&marks[1].1), "{stem}: {}", marks[1].1);
        if stem.len() < 200 {
            let name = format!("{stem} - {} (1000).pdf", marks[1].1);
            std::fs::write(dir.join(&name), b"").unwrap_or_else(|e| panic!("{} bytes: {e}", name.len()));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
