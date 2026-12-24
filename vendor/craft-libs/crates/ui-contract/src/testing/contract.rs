//! What the contract trials read: the decision records and findings of the pipeline.

/// Whether `response` reports a click, by pointer or by keyboard activation.
pub fn clicked(response: &egui::Response) -> bool {
    crate::runtime::egui::fixture::clicked(response)
}

thread_local! {
    static PARTS_CHECK: std::cell::RefCell<Option<Vec<&'static str>>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn checking_parts() -> bool {
    PARTS_CHECK.with(|check| check.borrow().is_some())
}

pub(crate) fn bad_parts(component: &'static str) {
    PARTS_CHECK.with(|check| {
        if let Some(bad) = check.borrow_mut().as_mut() {
            bad.push(component);
        }
    });
}
