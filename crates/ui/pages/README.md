# halopdf-pages

The geometry and the widgets around the pages of a document. The document, its layout and its rendering stay in the app.

| Module | Feature | Provides |
| --- | --- | --- |
| `layout` | | Page rectangles (single, two-up with a cover, as many as fit; continuous or one row), fit width, page and height, view defaults |
| `range` | | "1-3, 5" page ranges and Acrobat's From/To/Subset ranges |
| `ui` | `ui` | `PageView`, `PageThumbnails`, `PageRangeField` and `PageRangeOptions`, `TextSelectTool`, `PagePreview`, `ColumnBar`, `SyncedViews` and the description of the page text for assistive technology |

The widgets read the document through small traits (`PageSource`, `PageTextSource`) or plain values, and report what the
user did as actions or edit gestures. Page setup, margins, headers and footers, tables and the reading view of the
original crate are gone; HaloPDF never showed them.
