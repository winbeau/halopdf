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
