# halopdf-imaging

`ui::transform_preview`, behind the `ui` feature: the pixels of a picture while it is moved or resized, drawn through a
quad under the guides and the box. The app reads the pixels once into `PreviewPixels` and uploads them as
`PreviewTextures`, a chain of smaller levels built off the UI thread. The image editors of the original crate are gone;
HaloPDF never showed them.
