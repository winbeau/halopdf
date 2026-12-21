# HaloPDF app icon

There are two pictures in this folder at the moment:

| Files | Picture | Origin |
|---|---|---|
| `halopdf-1024.png`, `halopdf.icns`, `halopdf.ico`, `hicolor/<n>x<n>/` | a red tile with a PDF page: the icon the app shows | AI-generated for the project owner, without a vector master |
| `halopdf.svg`, `halopdf-small.svg`, `hicolor/scalable/`, `halopdf-nightly*` | PdfCraft's lion | PdfCraft's project owner, drawn in ArtCraft and vectorised |
| `halopdf-document.svg`, `halopdf-document.ico` | the Windows PDF file icon | a Lucide document outline with our own badge |

Do not run `packaging/icons.sh` until the red tile has a vector master: it renders every file from
`halopdf.svg` and would bring the lion back.

The ribbon on the page resembles Adobe Acrobat's mark. Replace it before a public release.

Licence: [LICENSE.txt](LICENSE.txt).

Where it shows: `apps/halopdf/src/main.rs` sets the window icon (Dock, taskbar, Alt-Tab, launcher) and the
Wayland app id `io.github.winbeau.halopdf`; `packaging/linux/io.github.winbeau.halopdf.desktop` names the
hicolor icon.

Windows PDF files use resource 2 (`"halopdf.exe",-2`) when HaloPDF is chosen as the default
reader; the app keeps resource 1. The document outline is adapted from Lucide `file-text`
1.49.0 (ISC); its badge and outlined lettering are original (`MIT OR Apache-2.0`), covered by
[LICENSE-document.txt](LICENSE-document.txt). Both icons are embedded, requiring no runtime
sidecar. This provides a file type icon; first-page thumbnails still need a thumbnail provider.
