//! A changed paragraph of a scanned page can only be applied once the scan under it has been read, which takes up to two
//! seconds after it opens. Whatever applies it sooner doesn't hold up the interface: the paragraph stays open, the reading
//! goes on in the background, and what was asked for is done right after the paragraph has been applied.

use super::HaloPdfApp;
use crate::edit_text_ui::{Finish, take_paragraph_edit, waits_for_scan};
use crate::{Mode, QuickTool};

/// What was asked for while the scan under an open paragraph was still being read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AfterScan {
    /// A command that applies the open paragraph first, such as Save.
    Command(String),
    /// The tool in hand, in place of the one that edits text.
    Tool(QuickTool),
}

impl HaloPdfApp {
    /// Whether the open paragraph of tab `i` waits for its scan, so that the command being run has to stop: it is run
    /// again once the paragraph is applied. Outside a command there is nothing to run again, so nothing waits.
    pub(super) fn command_waits_for_scan(&mut self, i: usize) -> bool {
        let Some(command) = self.running_command.clone() else { return false };
        self.waits_for_scan(i, AfterScan::Command(command))
    }

    /// Whether the open paragraph waits for its scan, so that `was`, the tool that edits it, stays in hand until then.
    pub(crate) fn tool_waits_for_scan(&mut self, i: usize, was: QuickTool) -> bool {
        let waits = self.waits_for_scan(i, AfterScan::Tool(self.quick_tool));
        // Read mode keeps every tool down: the paragraph is applied without one.
        if waits && self.mode != Mode::Read {
            self.quick_tool = was;
        }
        waits
    }

    fn waits_for_scan(&mut self, i: usize, then: AfterScan) -> bool {
        let Some(view) = self.views.get_mut(i) else { return false };
        let waits = waits_for_scan(&mut view.session, Finish::Asked);
        let then = (view.id, then);
        if waits && !self.after_scan.contains(&then) {
            self.after_scan.push(then);
        }
        waits
    }

    /// Applies the paragraph that was left while its scan was being read, once it is, and then does what was asked for
    /// meanwhile. A paragraph that was cancelled, or can't be applied, takes that with it.
    pub(super) fn finish_read_paragraph(&mut self, ctx: &egui::Context) {
        let Some(view) = self.active.and_then(|i| self.views.get_mut(i)).filter(|view| view.session.finish_when_read != Finish::No) else { return };
        let (id, session) = (view.id, &mut view.session);
        // Heard here as well as where the page is drawn, which may be out of view.
        session.text_background.listen(ctx);
        if waits_for_scan(session, Finish::Left) {
            return;
        }
        session.finish_when_read = Finish::No;
        let open = session.line_editor.is_some();
        let edit = take_paragraph_edit(session);
        let (asked, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.after_scan).into_iter().partition(|(doc, _)| *doc == id);
        self.after_scan = others;
        if !open || edit.is_some_and(|edit| !self.apply_edit(ctx, edit)) {
            return;
        }
        for (_, asked) in asked {
            match asked {
                AfterScan::Command(id) => {
                    self.execute(ctx, &id);
                }
                AfterScan::Tool(tool) => self.quick_tool = tool,
            }
        }
    }
}
