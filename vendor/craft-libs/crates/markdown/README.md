# craft-markdown

Markdown written from extracted text: `extracted::Writer` takes paragraphs and headings of styled runs, tables and
page separators, and escapes what they hold. Reading Markdown and converting it to and from a word processor's
document were removed: HaloPDF only writes extracted text.

The writer comes from PDFCraft; the escaping is shared with WordCraft's `crates/formats/src/markdown` (`07f97737`).
