//! What the status bar says of the document that takes time to find out: its words, which are counted in the background once
//! it has been left alone for a moment, and whether it was repaired as it opened.

use halopdf_engine::DocId;
use halopdf_engine::word_count::{self, Counts, Options, Report};
use halopdf_host::queue::{Cancel, JobQueue, Priority, QueueOptions};
use halopdf_pages::ui::TextSelection;

use crate::HaloPdfApp;

/// How long, in seconds, a document stays as it is before its words are counted: opening it and typing in it come first.
const LEFT_ALONE: f64 = 1.0;

/// A document as it is after an edit.
type State = (DocId, u64);

/// What the status bar knows, kept between passes.
#[derive(Default)]
pub(crate) struct StatusFacts {
    queue: Option<JobQueue<State, Result<Report, String>>>,
    /// The state that was counted last, or is being counted.
    asked: Option<State>,
    /// The state in front, and since when it is.
    since: Option<(State, f64)>,
    /// The words of the document in front, which stay until they are counted again.
    total: Option<(DocId, usize)>,
    /// The words of the selected text.
    selected: Option<((State, TextSelection), usize)>,
    repaired: Option<(State, bool)>,
}

/// The words of the document in front, as the status bar shows them: "1,300 words", or "24 of 1,300 words" with text selected.
/// `None` for a document whose text may not be read.
pub(super) fn words(app: &mut HaloPdfApp, ctx: &egui::Context) -> Option<String> {
    let (index, id) = app.active_ids()?;
    let doc = app.session.get(id)?;
    doc.check_copying().ok()?;
    let state = (id, doc.edit_generation());
    let facts = &mut app.status;
    let now = ctx.input(|i| i.time);
    let since = match facts.since {
        Some((of, since)) if of == state => since,
        _ => {
            facts.since = Some((state, now));
            now
        }
    };
    if facts.asked != Some(state) {
        let left = LEFT_ALONE - (now - since);
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        } else {
            let (jobs, wake) = (&app.host, &app.wake);
            let queue = facts.queue.get_or_insert_with(|| {
                JobQueue::new(jobs.jobs_shared().clone(), wake.clone(), QueueOptions { lanes: 1, name: "status-words", ..QueueOptions::default() })
            });
            // What was being counted has changed since.
            queue.reprioritize(|_, _| None);
            let source = doc.export_source();
            facts.asked = Some(state);
            queue.submit(state, Priority::BACKGROUND, move |cancel: &Cancel| {
                let pages: Vec<usize> = (0..source.pages).collect();
                word_count::count(source, &pages, Options::default(), |_| !cancel.is_cancelled())
            });
        }
    }
    while let Some(done) = facts.queue.as_ref().and_then(JobQueue::try_recv) {
        if facts.asked == Some(done.key) {
            // A page that can't be read leaves the document without a count, not with a wrong one.
            facts.total = done.result.ok().map(|report| (done.key.0, report.total.words));
        }
    }
    let total = facts.total.filter(|(of, _)| *of == id).map(|(_, words)| words);
    let selected = app.views.get(index).and_then(|view| {
        if view.all_text_active() {
            return total;
        }
        let selection = view.session.text.selection?;
        let key = (state, selection);
        if facts.selected.as_ref().is_none_or(|(of, _)| *of != key) {
            // Pages that are still being read come later.
            facts.selected = Some((key, Counts::of(&view.selected_text()?).words));
        }
        facts.selected.as_ref().map(|(_, words)| *words)
    });
    let say = |template: &str, args: &[(&str, &str)]| Some(crate::i18n::fmt(template, args));
    match (selected.filter(|words| *words > 0), total) {
        (Some(some), Some(all)) => say(tl!("{n} of {total} words"), &[("n", &some.to_string()), ("total", &all.to_string())]),
        (Some(some), None) => say(tl!("{n} words selected"), &[("n", &some.to_string())]),
        (None, Some(1)) => say(tl!("1 word"), &[]),
        (None, Some(all)) => say(tl!("{n} words"), &[("n", &all.to_string())]),
        // A count that failed leaves nothing to say.
        (None, None) => {
            let counting = facts.asked != Some(state) || facts.queue.as_ref().is_some_and(|queue| queue.contains(&state));
            counting.then(|| tl!("Counting words…").to_owned())
        }
    }
}

/// Whether the document in front was damaged and repaired as it opened.
pub(super) fn repaired(app: &mut HaloPdfApp) -> bool {
    let Some(doc) = app.active_ids().and_then(|(_, id)| app.session.get(id)) else { return false };
    let state = (doc.id, doc.edit_generation());
    match app.status.repaired {
        Some((of, repaired)) if of == state => repaired,
        _ => {
            let repaired = !doc.repair_log().is_empty();
            app.status.repaired = Some((state, repaired));
            repaired
        }
    }
}
