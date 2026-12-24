# halopdf-docx

DOCX (ECMA-376 / ISO/IEC 29500 WordprocessingML) read and written, on the `halopdf-wordmodel`
document model.

It is WordCraft's DOCX crate, moved onto the shared crates: `halopdf-opc` for the package,
`halopdf-xml` for parsing, `halopdf-wordmodel` for the model.

```rust
use halopdf_wordmodel::Document;

let doc = Document::from_text("Hello\nWorld");
let bytes = halopdf_docx::write(&doc).unwrap();
let back = halopdf_docx::read(&bytes).unwrap();
assert_eq!(back.plain_text(halopdf_wordmodel::StoryRef::Body), doc.plain_text(halopdf_wordmodel::StoryRef::Body));
```

## Reading

- `read(bytes)`, `read_with(bytes, &ReadOptions { chunks })`.

The reader is lenient (unknown markup is skipped, bad numbers fall back to defaults) and bounded:

| Limit | Value |
| --- | --- |
| ZIP entries | 20,000 (checked before the archive is indexed) |
| One part | 256 MiB |
| All parts | 512 MiB, counting entries that fail their checksum |
| XML nesting | 256 open elements |
| XML elements | 8,000,000 in one part |
| Attributes | 1,024 on one element |

Markup the model does not hold is kept in `Document::passthrough` and the `kept` markup, and
written back as it was read.

## Writing

`write(doc)`.

Equations (OMML) are read and written by `halopdf_math::omml`.

## Not here yet

- DrawingML (`a:`) shape fills, lines, custom geometry and colours are still read with this
  crate's own code; they move to `halopdf-drawingml`.
