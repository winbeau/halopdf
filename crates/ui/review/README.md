# halopdf-review

The core is egui-free:

- `comments`: comment threads anchored to a point of a page, with messages, review statuses (Accepted, Rejected,
  Cancelled, Completed), checkmarks, sorting and search.
- `annotate`: Acrobat's annotation kinds and tools, their geometry, handles and hit tests, and the edits a drawing or
  editing gesture reports.
- `signature`: saved signatures and initials (drawn, typed, image) and the signature pad's draft.

With the `ui` feature, `halopdf_review::ui` has the `CommentsPanel`, the `CommentComposer` and the `NotePopup`, the
`AnnotateTool` (a canvas tool) with its `AnnotationOverlay`, and the `SignaturePadDialog`. Live sessions, votes, chat,
version history and tracked changes of the original crate are gone; HaloPDF never showed them.
