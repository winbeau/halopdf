# craft-html

`standalone` writes a portable HTML document from paragraphs, headings, tables, pictures (as `data:` URIs) and page
breaks. It has no layout and no reading order: those are the caller's. The tokenizer, the character references and the
document reader were removed: HaloPDF only writes HTML.

`standalone::base64` comes from MailCraft (`crates/mime`,
[a44a450](https://github.com/UCS-Care-Group/mailcraft/commit/a44a45013d1c6396229c40ab60172d1882b368d5)).
