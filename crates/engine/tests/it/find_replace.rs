//! Replace across pages when the text of one page can't be read for the find bar.

use std::collections::BTreeMap;
use std::sync::Arc;

use halopdf_engine::Session;
use halopdf_engine::find_replace::{Replace, Skip, Which};

use crate::support::pdf;

/// A page whose text can't be read is named and counted as refused, in the plan, and the readable
/// pages are still replaced. Replacing the first match stops at an unreadable page before it:
/// nothing is replaced.
#[test]
fn replace_all_reports_a_page_whose_text_cannot_be_read() {
    let mut s = Session::new();
    let id = s.open("synthetic.pdf", None, Arc::new(pdf::pages(3, "")), None).unwrap();
    let doc = s.get(id).unwrap();
    let query = Replace { find: "Page".into(), with: "Sheet".into(), ..Default::default() };

    // The find bar read pages 1 and 3, one match each; page 2 failed.
    let found = BTreeMap::from([(0, 1), (2, 1)]);
    let mut plan = doc.plan_replace(&[0, 1, 2], &query, Which::All, Some(&found)).unwrap();
    assert_eq!((plan.replaced, plan.skipped_total()), (3, 0), "the planner reads the pages itself: {plan:?}");
    plan.unreadable_page(1, "synthetic page 2 failure");
    assert_eq!(plan.replaced, 3, "{plan:?}");
    assert_eq!((plan.skipped_total(), plan.skipped.get(&Skip::Refused).copied()), (1, Some(1)), "{plan:?}");
    assert_eq!(plan.refusals.len(), 1, "{plan:?}");
    let why = &plan.refusals[0];
    assert!(why.starts_with("page 2:") && why.contains("its text could not be read") && why.contains("synthetic page 2 failure"), "{why}");
    assert!(plan.edit.is_some(), "the readable pages are replaced");

    // The first match: the search stopped at page 2, so there is nothing to replace.
    let mut none = doc.plan_replace(&[], &query, Which::All, None).unwrap();
    none.unreadable_page(1, "synthetic page 2 failure");
    assert_eq!((none.replaced, none.edit.is_some(), none.skipped.get(&Skip::Refused).copied()), (0, false, Some(1)), "{none:?}");
    assert!(none.refusals[0].starts_with("page 2:"), "{none:?}");
}

/// A replacement is written as the word it takes the place of, as in Word: in capitals, with a capital first, or as typed.
/// Where the case is to match, always as typed.
#[test]
fn a_replacement_has_the_case_of_the_word_it_replaces() {
    let replaced = |line: &str, query: Replace| {
        let content = format!("BT /F1 12 Tf 40 700 Td ({line}) Tj ET");
        let bytes = halopdf_testkit::Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 595 842] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
            .stream("", content.as_bytes())
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
            .build();
        let mut s = Session::new();
        let id = s.open("case.pdf", None, Arc::new(bytes), None).unwrap();
        let plan = s.get(id).unwrap().plan_replace(&[0], &query, Which::All, None).unwrap();
        s.apply(id, plan.edit.expect("something to replace")).unwrap();
        s.get(id).unwrap().text_blocks(0)[0].editor_text.clone()
    };
    let query = |find: &str, with: &str| Replace { find: find.into(), with: with.into(), ..Default::default() };
    assert_eq!(replaced("Format the FORMAT of a format, Formats", query("format", "layout")), "Layout the LAYOUT of a layout, Layouts");
    // What was typed with capitals of its own keeps them.
    assert_eq!(replaced("Phone and phone and PHONE", query("phone", "iPhone")), "IPhone and iPhone and IPHONE");
    assert_eq!(replaced("Paris, paris", query("paris", "New York")), "New York, New York");
    // One capital alone begins a word, and words of several letters are taken together.
    assert_eq!(replaced("A cat, a cat", query("a", "the")), "The cthet, the cthet");
    assert_eq!(replaced("The Old Way", query("the old way", "our new one")), "Our new one");
    let exact = Replace { case_sensitive: true, ..query("Format", "layout") };
    assert_eq!(replaced("Format and format", exact), "layout and format");
    // Nothing to tell by.
    assert_eq!(replaced("Room 12", query("12", "twelve")), "Room twelve");
}
