# halopdf-draw

Two canvas controls, behind the `ui` feature:

- `ui::transform::TransformBox`: the box around an object with its handles and reference point. It moves, resizes, turns
  and, where the rules allow it, skews and distorts; `BoxRules`, `RotateZone` and `inside_moves` set which. One Tab
  stop; Page keys pick a part and the arrows move it. The host owns the value and commits the edits it reports.
- `ui::crop::PerspectiveCropQuad`: the four corners of a page seen at an angle, with a perspective grid and the dimmed
  outside.

Both sense through `halopdf_ui::canvas`. The rest of the drawing tools of the original crate are gone; HaloPDF never
showed them.
