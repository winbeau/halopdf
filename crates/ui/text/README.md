# halopdf-text

- `ui::editor` (feature `ui`): `TextEditor`, the text editor on a canvas over a `TextEditorHost` the app implements;
  input methods write their marked text into the app's text, so it lays out like typed text.
- `ui::find` (features `ui` and `find`): the find bar, with a row to replace. `find`: the matches across pages.
- `ui::character`: the values and changes of font and paragraph controls.
- `quotes`: straight quotes typed into text turned into the language's own.

Hyphenation, line breaking, bidirectional text, spelling and the other text dialogs of the original crate are gone;
HaloPDF never called them.
