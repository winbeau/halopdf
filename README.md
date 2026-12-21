# HaloPDF

A desktop PDF editor written in Rust: view, edit page content, comment and measure, organize and create
pages, compare, fill and author forms, sign, redact, OCR, print, export, optimize, and check documents
against PDF/A and accessibility rules.

## Build

```bash
cargo run --release -p halopdf
```

[docs/development.md](docs/development.md) covers building and the environment variables the app reads;
[docs/architecture.md](docs/architecture.md) the crates and their layers.

## Origin and licence

HaloPDF is based on [PdfCraft](https://github.com/storytold/pdfcraft) and
[craft-libs](https://github.com/storytold/craft-libs) by the ArtCraft Team and contributors, and is not
affiliated with them. It is licensed, like them, under MIT or Apache-2.0 at your option. Third-party material
is listed in [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md).
