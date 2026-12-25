# halopdf-fonts-build

Embeds the optional [craft-fonts](https://github.com/storytold/craft-fonts) faces from an app's
`build.rs`, and defines `EmbeddedFace`, the plain data type of the generated table. No
dependencies and no egui, so crates below the UI layer (text engines,
exporters) can use it.

Apps never list craft-fonts in `Cargo.toml`: Cargo would fetch the font repository for every
build. The build reads a local checkout named by `CRAFT_FONTS_DIR` instead.

| Environment | Result |
|---|---|
| `CRAFT_FONTS_DIR` unset or empty | Empty table. |
| `CRAFT_FONTS_DIR` = a craft-fonts checkout | Every selected face of `fonts/manifest.txt`, embedded with `include_bytes!`. |
| `CRAFT_FONTS_DIR` set, but no manifest or a missing font file | `cargo::warning`, empty table. |
| `CRAFT_FONTS_REQUIRED=1` (exactly `1`; other values are ignored) | Error instead when the directory is unset, unreadable, has no selected face, or has no face for a script passed to `scripts`. |

Give `CRAFT_FONTS_DIR` as an absolute path: Cargo runs build scripts in the package's directory.

## Using it

`Cargo.toml` (same `rev` as the app's other craft-libs crates).

```toml
[dependencies]
halopdf-fonts-build = { git = "https://github.com/storytold/craft-libs", rev = "…" }

[build-dependencies]
halopdf-fonts-build = { git = "https://github.com/storytold/craft-libs", rev = "…" }
```

`build.rs`:

```rust
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if let Err(e) = halopdf_fonts_build::Embed::new().write("craft_fonts.rs") {
        println!("cargo::error={e}");
    }
}
```

The crate:

```rust
use halopdf_fonts_build::EmbeddedFace;

/// craft-fonts faces; empty unless built with `CRAFT_FONTS_DIR`.
pub static CRAFT_FONTS: &[EmbeddedFace] = include!(concat!(env!("OUT_DIR"), "/craft_fonts.rs"));
```

`Embed::new()` selects every face except the sources of the interface faces (`role` `ui`, see
below), and `Embed::documents(&["Noto Sans", …])` only the families it names (see
[Document fonts](#document-fonts)). The builder narrows the set:

- `scripts(&["Jpan", "Arab", "Hant"])` keeps faces with any of these script tags. A tag matches
  itself and its region forms (`Hant` matches `Hant-HK`). With `CRAFT_FONTS_REQUIRED=1`, each tag
  must match at least one face.
- `filter(|entry| …)` keeps faces by any manifest field (family, style, licence, index).
- `for_ui()` leaves the CJK faces out (see below).
- `check_text(paths)` warns about characters in these files that no embedded face covers.
- `embedded_elsewhere(&["Noto Sans Math", …])` names families another table of the app embeds,
  so `check_text` counts their characters as covered.
- `dir(path)` and `required(bool)` override the two environment variables.

`write` returns the embedded `ManifestEntry`s, for build-time checks such as "the interface face
is present". The generated file is a slice expression of `EmbeddedFace { family, style, scripts,
index, bytes, role }` literals; any struct with those fields and that name in scope works too.
`role` is the manifest line's ninth field: `Some("ui")`, `Some("mono")`, `Some("signature")` or
`None`; halopdf-ui's font stack leads the Monospace family with the `mono` face and the signature
family (`FontRef::signature()`) with the `signature` face. `EmbeddedFace` itself has `name()`,
`has_script(tag)`, `is_cjk()` and `weight()`.

## Document fonts

An app that draws document text (titles, layouts, vector text) embeds the families its documents
use, and only those, in a table of its own:

```rust
let embedded = halopdf_fonts_build::Embed::documents(&["Noto Sans", "Shippori Mincho"])
    // The interface table holds the symbol faces.
    .embedded_elsewhere(&["Noto Sans Math", "Noto Sans Symbols 2"])
    .write("document_fonts.rs");
```

Each named family brings all its styles, as whole files: a CJK document face takes 5–17 MB, so a
release embeds exactly the faces the app's documents need. A family named here is embedded even
when it is also an interface face's source (`BIZ UDPGothic` brings its Regular too). A name the
manifest lacks is an `Error::UnknownFamilies` listing the manifest's families: a build error with
`CRAFT_FONTS_REQUIRED=1`, and a `cargo::warning` with an empty table otherwise, as for any
checkout that can't be used. `scripts` and `filter` narrow the families further, for example to
their Regular faces.

## Serving the faces (web builds)

`Embed::serve(dir, url_prefix)` copies the selected faces into `dir` instead of embedding them,
and writes a table of `ServedFace { family, style, scripts, index, url, size, integrity, coverage }`
literals for the app to fetch at run time (halopdf-ui's `fonts::UiFonts::served_faces` does). Each
font file and its licence keep their path under the checkout's `fonts/` directory, and `url` is
`url_prefix` plus that path: `serve("web/fonts", "fonts/")` copies
`fonts/noto-sans-arabic/NotoSansArabic.ttf` to `web/fonts/noto-sans-arabic/NotoSansArabic.ttf`, with
the URL `fonts/noto-sans-arabic/NotoSansArabic.ttf`. Faces of one collection share a file and a
URL. `integrity` is the manifest's SHA-256 as a Subresource Integrity value. `coverage` holds the
code points the face's `cmap` maps, as the `coverage` module encodes them (sorted ranges as LEB128
gaps and lengths; `coverage::contains` reads them), so an app fetches a face only for characters
it has: about 3 KB for a CJK face cut to some of its characters, under 1 KB for a full one.

A relative `dir` is under the package directory. Files already there with the same bytes are not
copied again, a deleted one is copied again on the next build, and files of faces no longer
selected stay.

```rust
let fonts = halopdf_fonts_build::Embed::new();
let written = if halopdf_fonts_build::target_is_wasm() {
    fonts.serve("web/fonts", "fonts/").write("craft_fonts.rs")
} else {
    fonts.write("craft_fonts.rs")
};
```

The crate includes the table as `&[ServedFace]` on wasm and `&[EmbeddedFace]` elsewhere. halopdf-ui's
README shows a whole eframe web app, Trunk copy included.

## Interface faces

The full CJK faces take 5–17 MB each, so an interface embeds none of them. craft-fonts marks one Regular face per CJK
script with the role `ui`, as a source to cut to an app's own characters; this crate does not cut faces.

- `for_ui()` drops every face with a CJK script tag (`Hans`, `Hant`, `Hant-HK`, `Jpan`, `Kore`, `Hani`), with a
  `cargo::warning` for the interface faces, and keeps the rest. Document text embeds the full faces it names with
  `Embed::documents`. Without `for_ui()`, the interface faces are left out unless `Embed::documents` names their family.
- For each file passed to `check_text` the build prints one `cargo::warning` with the count and the first few characters
  from U+2E80 up that no embedded face covers. Faces the app embeds in another table count when named with
  `embedded_elsewhere`.

## The manifest

One face per line, eight or nine fields separated by `" | "`; craft-fonts' `docs/integration.md`
defines them. Lines starting with `#` are comments. A file field ending in `#<n>` names face `n` of
a font collection (`fonts/noto-sans-cjk/NotoSansCJK.ttc#2`); without it the index is 0. The ninth
field, `role`, is `ui` on interface faces, `mono` on the monospace face, `signature` on the signature
face and absent elsewhere. Fields
after the ninth are ignored.
