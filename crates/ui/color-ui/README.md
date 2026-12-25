# halopdf-color-ui

With the `ui` feature, `halopdf_color_ui::ui` has the `ColorPickerDialog` with the `ColorPicker` it shows (an area, a strip,
the channel fields, the comparison and the warnings) and the `SwatchPalette`. Without it: `AreaMode`, `CmykModel` (CMYK
through a halopdf-cms profile) and the web-safe colours. The colour model and conversions are in `halopdf-theme`.

Gradients, harmonies, swatch files, colour wheels, samplers and the screen picker of the original crate are gone;
HaloPDF never showed them.
