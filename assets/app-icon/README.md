# HaloPDF app icon

A red page with a folded corner and a darker "PDF" label across it, in soft gradients. The letters are drawn
shapes, so no font is involved. The artwork has no background; macOS sizes put it on a white tile, as other
apps there do. At 24 px and below (32 px on macOS) a version with a larger label and thicker letters is used.

| Files | What |
|---|---|
| `halopdf.svg`, `halopdf-small.svg` | the two master vectors, for normal and small sizes |
| `halopdf-1024.png`, `halopdf.icns`, `halopdf.ico`, `hicolor/` | rendered from the masters |
| `halopdf-document.svg`, `halopdf-document.ico` | the Windows PDF file icon: a Lucide document outline with our own badge |
| `halopdf-nightly*`, `nightly-provenance.json` | PdfCraft's icon; goes away with the nightly build |

After changing a master, run `packaging/icons.sh` (needs resvg), update the `sha256` values in
`ATTRIBUTION.toml` and run `cargo xtask assets --write`. The installer window also shows the icon: see
[packaging/macos/dmg](../../packaging/macos/dmg/README.md).

Drawn for the project owner with Claude. Licence: [LICENSE.txt](LICENSE.txt).

Where it shows: `apps/halopdf/src/main.rs` sets the window icon (Dock, taskbar, Alt-Tab, launcher) and the
Wayland app id `io.github.winbeau.halopdf`; `packaging/linux/io.github.winbeau.halopdf.desktop` names the
hicolor icon.

Windows PDF files use resource 2 (`"halopdf.exe",-2`) when HaloPDF is chosen as the default
reader; the app keeps resource 1. The document outline is adapted from Lucide `file-text`
1.49.0 (ISC); its badge and outlined lettering are original (`MIT OR Apache-2.0`), covered by
[LICENSE-document.txt](LICENSE-document.txt). Both icons are embedded, requiring no runtime
sidecar. This provides a file type icon; first-page thumbnails still need a thumbnail provider.
