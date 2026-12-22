# 框架 crate 用途清点（W0）

对象：`vendor/craft-libs/crates` 下的 80 个目录。依据：[30-framework.md](30-framework.md) 的 W0 节。

## 方法

- 依赖者：`cargo metadata --format-version 1 --offline`（经 `docs/refactor/tools/quiet.py` 运行，不编译）的解析图，等同于 `cargo tree -i -p <name>`；工作区成员按 `crates/`、`apps/`、`xtask` 区分，其余为框架 crate 或其他 vendor 包。
- 直接引用：在 `crates/`、`apps/`、`xtask` 的 `.rs` 文件中，用正则找 `craft_<x>::`、`craft::<模块>::` 两种路径，并展开 `use` 的花括号。`craft_ui::<模块>` 与 `craft::ui::<模块>` 按 `craft-ui` 的再导出（`vendor/craft-libs/crates/ui/src/lib.rs`）归到实际拥有它的 crate。`craft_cms_v2`（crates/preflight 的别名）已计入 `craft-cms`。
- 文件计数是“至少引用一次该 crate 符号的文件数”，符号次数是文本出现次数，不是编译器结果。
- 不能确定的部分见文末“未能确定”。

## 汇总

| crate | 组 | 去向 | HaloPDF 引用文件数 | 框架内依赖者数 | 工作区依赖者数 |
|---|---|---|---:|---:|---:|
| `craft-atomic` | 小 crate | MERGE → crates/platform | 8 | 9 | 0 |
| `craft-behavior` | D | MERGE → crates/ui-kit | 110 | 21 | 0 |
| `craft-browse` | A | DELETE | 0 | 2 | 0 |
| `craft-cfb` | B | REPLACE → cfb（官方） | 0 | 1 | 0 |
| `craft-cloud-ui` | A | DELETE | 0 | 1 | 0 |
| `craft-cms` | C | REPLACE → moxcms（官方） | 5 | 1 | 4 |
| `craft-codepage` | B | REPLACE → encoding_rs（官方） | 0 | 3 | 0 |
| `craft-color-ui` | A | MERGE → crates/ui-egui | 2 | 3 | 0 |
| `craft` | 小 crate | DELETE | 0 | 0 | 4 |
| `craft-csv` | B | REPLACE → csv（官方） | 1 | 0 | 1 |
| `craft-dds` | C | DELETE | 0 | 1 | 0 |
| `craft-dialogs` | A | MERGE → crates/platform | 5 | 1 | 0 |
| `craft-docpath` | 小 crate | MERGE → crates/platform | 10 | 3 | 1 |
| `craft-docx` | B | MERGE → crates/office | 3 | 0 | 2 |
| `craft-draw` | A | MERGE → crates/ui-egui | 5 | 1 | 0 |
| `craft-drawingml` | B | MERGE → crates/office | 0 | 2 | 0 |
| `craft-flow` | B | MERGE → crates/office | 0 | 2 | 0 |
| `craft-font-catalog` | 小 crate | MERGE → crates/fonts | 3 | 4 | 1 |
| `craft-font-manager` | A | MERGE → crates/ui-egui | 1 | 2 | 0 |
| `craft-font-store` | 小 crate | DELETE | 0 | 1 | 0 |
| `craft-fonts-build` | 小 crate | MERGE → crates/fonts | 2 | 2 | 1 |
| `craft-host` | D | MERGE → crates/platform | 110 | 24 | 0 |
| `craft-html` | B | MERGE → crates/office | 2 | 1 | 1 |
| `craft-i18n` | D | MERGE → crates/i18n | 17 | 18 | 1 |
| `craft-image-codecs` | C | REPLACE → image、png 等（官方） | 34 | 0 | 8 |
| `craft-imaging` | A | MERGE → crates/ui-egui | 1 | 1 | 0 |
| `craft-jpeg` | C | REPLACE → zune-jpeg（官方） | 2 | 1 | 2 |
| `craft-keymap` | D | MERGE → crates/ui-kit | 21 | 15 | 1 |
| `craft-markdown` | B | MERGE → crates/office | 1 | 0 | 1 |
| `craft-math` | B | MERGE → crates/office | 0 | 2 | 0 |
| `craft-media-testkit` | 小 crate | DELETE | 0 | 0 | 0 |
| `craft-menu` | D | MERGE → crates/ui-kit | 8 | 1 | 1 |
| `craft-metadata` | C | MERGE → crates/pdf | 0 | 1 | 0 |
| `craft-metafile` | B | MERGE → crates/office | 0 | 1 | 0 |
| `craft-mime` | B | REPLACE → base64（官方） | 0 | 1 | 1 |
| `craft-offcrypto` | B | MERGE → crates/office | 0 | 1 | 0 |
| `craft-opc` | B | MERGE → crates/office | 0 | 2 | 0 |
| `craft-pages` | A | MERGE → crates/ui-egui | 73 | 2 | 0 |
| `craft-pdf` | C | MERGE → crates/pdf | 15 | 1 | 6 |
| `craft-pkcs7` | C | MERGE → crates/sign | 6 | 0 | 1 |
| `craft-platform` | D | MERGE → crates/platform | 43 | 8 | 0 |
| `craft-pptx` | B | MERGE → crates/office | 1 | 0 | 1 |
| `craft-print` | A | MERGE → crates/print | 13 | 1 | 1 |
| `craft-quit` | 小 crate | MERGE → crates/platform | 7 | 4 | 1 |
| `craft-review` | A | MERGE → crates/ui-egui | 28 | 1 | 0 |
| `craft-rtf` | B | MERGE → crates/office | 3 | 0 | 1 |
| `craft-settings` | D | MERGE → crates/platform | 4 | 6 | 0 |
| `craft-stream-codecs` | C | REPLACE → miniz_oxide、weezl（官方） | 0 | 1 | 0 |
| `craft-svg` | C | MERGE → crates/ui-kit 与 crates/sign | 0 | 3 | 0 |
| `craft-testkit` | 小 crate | DELETE | 0 | 0 | 0 |
| `craft-text` | A | MERGE → crates/ui-egui | 13 | 2 | 0 |
| `craft-theme` | D | MERGE → crates/ui-kit | 66 | 22 | 0 |
| `craft-theme-store` | A | MERGE → crates/ui-kit | 4 | 1 | 0 |
| `craft-tiff` | C | REPLACE → tiff（官方） | 4 | 2 | 2 |
| `craft-tracked` | 小 crate | MERGE → crates/ui-kit | 0 | 4 | 0 |
| `craft-ui` | 小 crate | DELETE | 1 | 15 | 1 |
| `craft-ui-canvas` | D | MERGE → crates/ui-kit | 96 | 1 | 0 |
| `craft-ui-contract` | D | MERGE → crates/ui-kit | 168 | 2 | 0 |
| `craft-ui-macros` | 小 crate | MERGE → crates/ui-macros | 0 | 9 | 0 |
| `craft-ui-panels` | D | MERGE → crates/ui-kit | 27 | 4 | 0 |
| `craft-ui-patterns` | D | MERGE → crates/ui-kit | 58 | 1 | 0 |
| `craft-ui-shell` | D | MERGE → crates/ui-kit | 22 | 1 | 0 |
| `craft-ui-test-kit` | 小 crate | DELETE | 0 | 0 | 0 |
| `craft-ui-widgets` | D | MERGE → crates/ui-kit | 86 | 2 | 0 |
| `craft-web-api` | 小 crate | DELETE | 0 | 0 | 0 |
| `craft-web-host` | 小 crate | DELETE | 0 | 1 | 0 |
| `craft-win32` | 小 crate | MERGE → crates/platform | 0 | 1 | 0 |
| `craft-window` | D | MERGE → crates/platform | 18 | 5 | 0 |
| `craft-wordmodel` | B | MERGE → crates/office | 6 | 4 | 2 |
| `craft-xfdf` | 其他（不在计划分组内） | MERGE → crates/xfdf | 3 | 0 | 1 |
| `craft-xml` | B | REPLACE → quick-xml 或 roxmltree（官方） | 13 | 9 | 5 |
| `craft-zip` | B | REPLACE → zip（官方） | 2 | 2 | 1 |
| `craft-prc` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-xfa` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-update` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-control` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-automation` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-mcp-server` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-jsonrpc` | F3 | 跳过（F3 删除中） | — | — | — |
| `craft-flags` | F3 | 跳过（F3 删除中） | — | — | — |

### 按去向计数

| 去向 | 数量 |
|---|---:|
| MERGE | 50 |
| REPLACE | 11 |
| DELETE | 11 |
| F3 跳过 | 8 |
| 合计 | 80 |

## 分组 A 界面组件（偏应用）

### `craft-browse`

- **组**：A 界面组件（偏应用）　**去向**：DELETE
- **理由**：没有 HaloPDF 引用，只被 craft 门面与 dialogs 依赖；应用内文件浏览器不在保留功能内。
- **被依赖**：工作区 无；框架内 craft, craft-dialogs
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-cloud-ui`

- **组**：A 界面组件（偏应用）　**去向**：DELETE
- **理由**：HaloPDF 没有直接引用（经 `craft::ui::cloud/share/esign` 也没有）；云、分享、电子签不在保留功能内。
- **被依赖**：工作区 无；框架内 craft-ui
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-color-ui`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：颜色选择对话框（ColorPickerDialog、ColorPickerResult、SwatchPalette），2 个文件。
- **被依赖**：工作区 无；框架内 craft, craft-draw, craft-imaging
- **HaloPDF 直接使用的符号**（2 个文件，按次数）：`ui::ColorPickerDialog`×1；`ui::ColorPickerResult`×1；`ui::SwatchPalette`×1
<details><summary>使用的文件（2）</summary>

- `crates/ui-egui/src/colour_picker.rs`
- `crates/ui-egui/src/tools/comments/colours.rs`

</details>

### `craft-dialogs`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/platform
- **理由**：打开、保存文件的流程（SaveFlow、FileService、FilePanels 等），5 个文件。
- **官方候选库**：rfd 0.18.0 · MIT
- **注意**：原生文件对话框的部分可考虑换官方库 rfd，由 W4 决定。
- **被依赖**：工作区 无；框架内 craft
- **HaloPDF 直接使用的符号**（5 个文件，按次数）：`save::SaveTarget`×2；`service::FilePanels`×1；`save::SaveFlow`×1；`service::FileService`×1；`save::is_mail_temp_copy`×1；`save::SaveDocument`×1；`save::SaveStep`×1
<details><summary>使用的文件（5）</summary>

- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/editing.rs`
- `crates/ui-egui/src/editing/save.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/platform/updates.rs`

</details>

### `craft-draw`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：HaloPDF 只用变换框、透视裁剪四边形和 transform 三个符号，属于裁剪工具界面。
- **注意**：其余约 2.6 万行死代码由 W1 删除。
- **被依赖**：工作区 无；框架内 craft
- **HaloPDF 直接使用的符号**（5 个文件，按次数）：`ui::transform`×4；`ui::TransformBox`×1；`ui::PerspectiveCropQuad`×1
<details><summary>使用的文件（5）</summary>

- `crates/ui-egui/src/tools/camera_ui.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui/image.rs`
- `crates/ui-egui/src/tools/prepare/tool.rs`

</details>

### `craft-font-manager`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：字体选择器（HostFontGroup、HostFontRow），1 个文件。
- **注意**：字体来源由 A1（字体由 HaloPDF 管理）决定。
- **被依赖**：工作区 无；框架内 craft, craft-text
- **HaloPDF 直接使用的符号**（1 个文件，按次数）：`picker::HostFontGroup`×1；`picker::HostFontRow`×1
<details><summary>使用的文件（1）</summary>

- `crates/ui-egui/src/panels/format_text_ui.rs`

</details>

### `craft-imaging`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：只有 `ui::transform_preview` 一处引用。
- **注意**：其余约 3.8 万行死代码由 W1 删除；关闭的功能约 1.2 万行。
- **被依赖**：工作区 无；框架内 craft
- **HaloPDF 直接使用的符号**（1 个文件，按次数）：`ui::transform_preview`×4
<details><summary>使用的文件（1）</summary>

- `crates/ui-egui/src/tools/edit_text_ui/image.rs`

</details>

### `craft-pages`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：页面整理界面（PageRange、PageDisplay、thumbnails、view），73 个文件。
- **注意**：页面整理与创建是保留功能。
- **被依赖**：工作区 无；框架内 craft, craft-review
- **HaloPDF 直接使用的符号**（73 个文件，按次数）：`ui::PlacedPage`×23；`PageRange`×17；`PageDisplay`×12；`ui::PageBody`×12；`ui::PageRangeOptions`×11；`PageScope`×10；`ui::GoTo`×9；`ui::PageRangeChoices`×9；`ui::view`×6；`ui::range`×6；`Subset`×4；`ui::PageRevision`×4；`Fit`×4；`ui::thumbnails`×4；另有 39 项
<details><summary>使用的文件（73）</summary>

- `apps/halopdf/src/startup.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/control.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/bars.rs`
- `crates/ui-egui/src/canvas/crop.rs`
- `crates/ui-egui/src/canvas/find.rs`
- `crates/ui-egui/src/canvas/image_pick.rs`
- `crates/ui-egui/src/canvas/navigation.rs`
- `crates/ui-egui/src/canvas/organize.rs`
- `crates/ui-egui/src/canvas/page_box_drag.rs`
- `crates/ui-egui/src/canvas/page_overlays.rs`
- `crates/ui-egui/src/canvas/page_select.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/pictures.rs`
- `crates/ui-egui/src/canvas/presenter.rs`
- `crates/ui-egui/src/canvas/rulers.rs`
- `crates/ui-egui/src/canvas/selection.rs`
- `crates/ui-egui/src/canvas/tests.rs`
- `crates/ui-egui/src/canvas/xform.rs`
- `crates/ui-egui/src/canvas/zoom.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/chrome/view_rail.rs`
- `crates/ui-egui/src/commands.rs`
- `crates/ui-egui/src/commands/catalog.rs`
- `crates/ui-egui/src/dialogs/convert_colours_ui.rs`
- `crates/ui-egui/src/dialogs/duplicate_field.rs`
- `crates/ui-egui/src/dialogs/hairlines_ui.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/pageboxes.rs`
- `crates/ui-egui/src/dialogs/printer_marks_ui.rs`
- `crates/ui-egui/src/editing.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/panels/organize_panel.rs`
- `crates/ui-egui/src/panels/pages.rs`
- `crates/ui-egui/src/state.rs`
- `crates/ui-egui/src/tools/calc_order_ui.rs`
- `crates/ui-egui/src/tools/camera_ui.rs`
- `crates/ui-egui/src/tools/comments/bridge.rs`
- `crates/ui-egui/src/tools/comments/overlay.rs`
- `crates/ui-egui/src/tools/comments/tests.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_tool.rs`
- `crates/ui-egui/src/tools/edit_text_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui/image.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/fill_sign/type_box.rs`
- `crates/ui-egui/src/tools/forms_ui/editor.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/object_ui.rs`
- `crates/ui-egui/src/tools/prepare/tool.rs`
- `crates/ui-egui/src/tools/redact_ui/dialogs.rs`
- `crates/ui-egui/src/tools/redact_ui/tool.rs`
- `crates/ui-egui/src/tools/sign_ui/tool.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/combine_grid/card.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/export_ui.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/src/workflows/scan_clean_ui.rs`
- `crates/ui-egui/tests/it/compare.rs`
- `crates/ui-egui/tests/it/content.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/marks.rs`
- `crates/ui-egui/tests/it/preferences.rs`
- `crates/ui-egui/tests/it/reload.rs`
- `crates/ui-egui/tests/it/scan_clean.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/it/view.rs`
- `crates/ui-egui/tests/it/viewer_prefs.rs`
- `crates/ui-egui/tests/perf.rs`

</details>

### `craft-print`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/print
- **理由**：系统打印机接口（Printer、HostedPrint、Job、parse_ppd 等），13 个文件；与已有的 crates/print 合并。
- **注意**：`rgb` 模块含 Windows DevMode 代码，cfg(windows) 本机不编译，保留并列出。
- **被依赖**：工作区 halopdf-print；框架内 craft
- **HaloPDF 直接使用的符号**（13 个文件，按次数）：`ui::Printer`×9；`ui::HostedPrint`×7；`rgb::default_settings`×3；`rgb::DevMode`×3；`ui::Destination`×3；`parse_ppd`×2；`two_sided`×2；`rgb::page`×2；`AUTO_SELECT`×1；`Duplex`×1；`HANDLED_OPTIONS`×1；`HAS_PRINTER_PREFERENCES`×1；`Job`×1；`Printer`×1；另有 29 项
<details><summary>使用的文件（13）</summary>

- `crates/print/src/spool.rs`
- `crates/print/src/spool/windows_duplex.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/workflows/print_ui.rs`
- `crates/ui-egui/src/workflows/print_ui/body.rs`
- `crates/ui-egui/src/workflows/print_ui/dialog.rs`
- `crates/ui-egui/src/workflows/print_ui/draft.rs`
- `crates/ui-egui/src/workflows/print_ui/sheet.rs`
- `crates/ui-egui/tests/it/buttons.rs`
- `crates/ui-egui/tests/it/print.rs`
- `crates/ui-egui/tests/it/print_late_printer_list.rs`
- `crates/ui-egui/tests/it/snapshot_tabs.rs`
- `crates/ui-egui/tests/it/viewer.rs`

</details>

### `craft-review`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：批注与签名界面（annotate、signature、comments、thread），28 个文件；批注是保留功能。
- **注意**：数据模型部分可随 crates/annot 一起整理。
- **被依赖**：工作区 无；框架内 craft
- **HaloPDF 直接使用的符号**（28 个文件，按次数）：`ui::annotate`×19；`ui::signature`×11；`SavedSignature`×9；`ui::thread`×8；`SignatureImage`×5；`AnnotationKind`×5；`AnnotationEdit`×5；`ui::comments`×5；`Annotation`×4；`AnnotationId`×4；`SavedSignature::Typed`×3；`AnnotationTool`×3；`annotate::pick_at`×3；`ui::AnnotateTool`×3；另有 24 项
<details><summary>使用的文件（28）</summary>

- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/app/settings.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/signature_drag.rs`
- `crates/ui-egui/src/dialogs/host.rs`
- `crates/ui-egui/src/dialogs/signature.rs`
- `crates/ui-egui/src/editing/tests.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/panels/comments_panel.rs`
- `crates/ui-egui/src/tools/comments.rs`
- `crates/ui-egui/src/tools/comments/bridge.rs`
- `crates/ui-egui/src/tools/comments/composer.rs`
- `crates/ui-egui/src/tools/comments/menu.rs`
- `crates/ui-egui/src/tools/comments/overlay.rs`
- `crates/ui-egui/src/tools/comments/popups.rs`
- `crates/ui-egui/src/tools/comments/state.rs`
- `crates/ui-egui/src/tools/comments/tests.rs`
- `crates/ui-egui/src/tools/comments/tool.rs`
- `crates/ui-egui/src/tools/fill_sign.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/sign_ui.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/tests/it/comments.rs`
- `crates/ui-egui/tests/it/control.rs`
- `crates/ui-egui/tests/it/fill_sign.rs`
- `crates/ui-egui/tests/it/signing.rs`

</details>

### `craft-text`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-egui
- **理由**：文字编辑界面 `ui::editor` 等，13 个文件引用，是改文字功能的界面部分。
- **注意**：与 U5（改文字的体验）一起决定去向，不要先删。
- **被依赖**：工作区 无；框架内 craft, craft-pages
- **HaloPDF 直接使用的符号**（13 个文件，按次数）：`ui::editor`×41；`ui::character`×12；`ui::find`×4；`find::FindMatches`×3；`find::FindOptions`×1
<details><summary>使用的文件（13）</summary>

- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/cache.rs`
- `crates/ui-egui/src/canvas/find.rs`
- `crates/ui-egui/src/editing.rs`
- `crates/ui-egui/src/panels/format_text_ui.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui.rs`
- `crates/ui-egui/src/tools/fill_sign/type_box.rs`
- `crates/ui-egui/src/tools/forms_ui.rs`
- `crates/ui-egui/src/tools/forms_ui/editor.rs`
- `crates/ui-egui/tests/it/content.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/find_replace.rs`

</details>

### `craft-theme-store`

- **组**：A 界面组件（偏应用）　**去向**：MERGE → crates/ui-kit
- **理由**：外观设置页（AppearancePage）和 SelectionChange；SuiteClient 部分属于云功能。
- **注意**：SuiteClient 一类代码应随云功能删除。
- **被依赖**：工作区 无；框架内 craft
- **HaloPDF 直接使用的符号**（4 个文件，按次数）：`SelectionChange`×2；`SuiteClient`×1；`SuiteClient::memory`×1；`SuiteView`×1；`ui::AppearancePage`×1
<details><summary>使用的文件（4）</summary>

- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/lib.rs`

</details>

## 分组 B 办公文档

### `craft-cfb`

- **组**：B 办公文档　**去向**：REPLACE → cfb（官方）
- **理由**：老式复合文件容器（.doc/.ppt 等），只被 offcrypto 依赖。
- **官方候选库**：cfb 0.17.0 · MIT
- **注意**：若 offcrypto 删除，这个 crate 也删除。
- **被依赖**：工作区 无；框架内 craft-offcrypto
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-codepage`

- **组**：B 办公文档　**去向**：REPLACE → encoding_rs（官方）
- **理由**：代码页与编码表，被 mime、rtf、ui-contract 依赖，没有 HaloPDF 直接引用。
- **官方候选库**：encoding_rs 0.8.44 · (Apache-2.0 OR MIT) AND BSD-3-Clause
- **被依赖**：工作区 无；框架内 craft-mime, craft-rtf, craft-ui-contract
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-csv`

- **组**：B 办公文档　**去向**：REPLACE → csv（官方）
- **理由**：CSV 写入，只在 crates/xfdf 中用到 push_field 一次（2 处）。
- **官方候选库**：csv 1.4.0 · Unlicense/MIT
- **注意**：csv 的许可证字段为 Unlicense/MIT，见“未能确定”第 5 条。
- **被依赖**：工作区 halopdf-xfdf；框架内 无
- **HaloPDF 直接使用的符号**（1 个文件，按次数）：`push_field`×2
<details><summary>使用的文件（1）</summary>

- `crates/xfdf/src/lib.rs`

</details>

### `craft-docx`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：Word 读写，export 与 automation 使用 read/write。
- **注意**：有 2 万多行测试，测试要一起保留（W2）。
- **被依赖**：工作区 halopdf-automation, halopdf-export；框架内 无
- **HaloPDF 直接使用的符号**（3 个文件，按次数）：`read`×16；`set_application_name`×1；`write`×1
<details><summary>使用的文件（3）</summary>

- `crates/automation/tests/it/automation.rs`
- `crates/export/src/as_docx.rs`
- `crates/export/src/tests.rs`

</details>

### `craft-drawingml`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：OOXML 形状与图形模型，没有 HaloPDF 直接引用，随 docx/pptx 保留。
- **注意**：docx 与 pptx 删减后可再删。
- **被依赖**：工作区 无；框架内 craft-docx, craft-pptx
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-flow`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：文字流模型，被 markdown 与 rtf 依赖，没有 HaloPDF 直接引用。
- **被依赖**：工作区 无；框架内 craft-markdown, craft-rtf
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-html`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：网页导出的 standalone 模块（HtmlBlock、HtmlTable 等），2 个文件。
- **被依赖**：工作区 halopdf-export；框架内 craft-markdown
- **HaloPDF 直接使用的符号**（2 个文件，按次数）：`standalone::allowed`×2；`standalone::self`×1；`standalone::HtmlBlock`×1；`standalone::HtmlCell`×1；`standalone::HtmlRun`×1；`standalone::HtmlTable`×1；`standalone::esc`×1；`standalone::base64`×1
<details><summary>使用的文件（2）</summary>

- `crates/export/src/as_html.rs`
- `crates/export/src/lib.rs`

</details>

### `craft-markdown`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：Markdown 导出（extracted::Writer、TableCell），1 个文件。
- **官方候选库**：pulldown-cmark 0.13.6 · MIT
- **被依赖**：工作区 halopdf-export；框架内 无
- **HaloPDF 直接使用的符号**（1 个文件，按次数）：`extracted::TableCell`×1；`extracted::Writer`×1；`extracted::emphasis`×1；`extracted::paragraph`×1；`extracted::MAX_SPAN`×1
<details><summary>使用的文件（1）</summary>

- `crates/export/src/as_markdown.rs`

</details>

### `craft-math`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：OMML 公式模型，没有 HaloPDF 直接引用，随 docx 保留。
- **注意**：若 docx 不再导入公式则可删。
- **被依赖**：工作区 无；框架内 craft-docx, craft-wordmodel
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-metafile`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：WMF/EMF 图元文件，只被 rtf 依赖，没有 HaloPDF 直接引用。
- **注意**：若 rtf 不导入图片可删除。
- **被依赖**：工作区 无；框架内 craft-rtf
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-mime`

- **组**：B 办公文档　**去向**：REPLACE → base64（官方）
- **理由**：共享 Base64 编码器，export 使用（crates/export 的 Cargo.toml 中依赖）。
- **官方候选库**：base64 0.23.1 · MIT OR Apache-2.0
- **注意**：源码注释写明是 Base64 编码器，符号引用为 0，需 W1 确认是否可直接用 base64。
- **被依赖**：工作区 halopdf-export；框架内 craft-html
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-offcrypto`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：加密 Office 文件的解密，没有 HaloPDF 直接引用，只被 docx 依赖。
- **注意**：若 W2 确认不读加密文件则删除。
- **被依赖**：工作区 无；框架内 craft-docx
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-opc`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：OOXML 包结构，没有 HaloPDF 直接引用，随 docx/pptx 保留。
- **注意**：包的压缩层可改用 zip 官方库。
- **被依赖**：工作区 无；框架内 craft-docx, craft-pptx
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-pptx`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：PPT 表格、文本、形状模型，只被 export 使用。
- **被依赖**：工作区 halopdf-export；框架内 无
- **HaloPDF 直接使用的符号**（1 个文件，按次数）：`table::Cell`×1；`table::Table`×1；`text::Paragraph`×1；`text::Run`×1；`text::RunKind`×1；`text::RunProps`×1；`text::TextBody`×1；`ColorBase`×1；`ColorRef`×1；`Fill`×1；`Geom`×1；`Line`×1；`MediaId`×1；`MediaItem`×1；另有 13 项
<details><summary>使用的文件（1）</summary>

- `crates/export/src/pptx.rs`

</details>

### `craft-rtf`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：RTF 导入与导出（doc::import、doc::export_with_generator），export 使用。
- **被依赖**：工作区 halopdf-export；框架内 无
- **HaloPDF 直接使用的符号**（3 个文件，按次数）：`doc::import`×5；`read`×3；`doc::export_with_generator`×2；`Block::Table`×2；`Block::Para`×1
<details><summary>使用的文件（3）</summary>

- `crates/export/src/as_rtf.rs`
- `crates/export/src/as_word/pictures.rs`
- `crates/export/src/tests.rs`

</details>

### `craft-wordmodel`

- **组**：B 办公文档　**去向**：MERGE → crates/office
- **理由**：Word 文档模型（Document、Block、InlineObject 等），export 与 automation 使用。
- **被依赖**：工作区 halopdf-automation, halopdf-export；框架内 craft-docx, craft-flow, craft-markdown, craft-rtf
- **HaloPDF 直接使用的符号**（6 个文件，按次数）：`Block::Para`×12；`InlineObject::Image`×8；`Document`×7；`InlineObject`×5；`para::Wrap`×5；`InlineObject::Shape`×5；`Block::Table`×4；`para::Float`×3；`props::Border`×3；`props::BorderStyle`×3；`Table`×3；`para_block`×3；`para::PAGE_BREAK`×2；`para::Anchor`×2；另有 17 项
<details><summary>使用的文件（6）</summary>

- `crates/automation/tests/it/automation.rs`
- `crates/export/src/as_docx.rs`
- `crates/export/src/as_rtf.rs`
- `crates/export/src/as_word.rs`
- `crates/export/src/as_word/pictures.rs`
- `crates/export/src/tests.rs`

</details>

### `craft-xml`

- **组**：B 办公文档　**去向**：REPLACE → quick-xml 或 roxmltree（官方）
- **理由**：XML 解析与写出，被 forms、preflight、redact、export、xfdf 等 5 个 HaloPDF crate 直接使用。
- **官方候选库**：quick-xml 0.43.0 · MIT；roxmltree 0.21.3 · MIT OR Apache-2.0
- **注意**：XML 规范化输出（Canonical）和大小限制是自有行为，换库后保留为自有模块（见计划 W2）。
- **被依赖**：工作区 halopdf-export, halopdf-forms, halopdf-preflight, halopdf-redact, halopdf-xfdf；框架内 craft-docx, craft-drawingml, craft-keymap, craft-math, craft-offcrypto, craft-opc, craft-pptx, craft-svg, craft-xfdf
- **HaloPDF 直接使用的符号**（13 个文件，按次数）：`El`×22；`Local`×17；`Doctype::Reject`×3；`Node::Text`×3；`Options::local`×2；`to_utf8`×2；`Options::default`×2；`Options`×2；`Canonical`×2；`Canonical::new`×2；`Options::canonical`×2；`Limits`×2；`parse`×2；`Event`×1；另有 5 项
<details><summary>使用的文件（13）</summary>

- `crates/export/src/pptx/tests.rs`
- `crates/export/src/tests.rs`
- `crates/forms/src/xfa.rs`
- `crates/forms/src/xfa/tests.rs`
- `crates/preflight/src/xmp.rs`
- `crates/preflight/src/xmp_extension.rs`
- `crates/preflight/src/xmp_types.rs`
- `crates/redact/src/identification.rs`
- `crates/redact/src/tests/identification.rs`
- `crates/xfdf/src/appearance.rs`
- `crates/xfdf/src/common.rs`
- `crates/xfdf/src/tests.rs`
- `crates/xfdf/src/xfdf.rs`

</details>

### `craft-zip`

- **组**：B 办公文档　**去向**：REPLACE → zip（官方）
- **理由**：ZIP 写入（Writer、Compression），export 使用。
- **官方候选库**：zip 9.10.0 · MIT
- **被依赖**：工作区 halopdf-export；框架内 craft, craft-opc
- **HaloPDF 直接使用的符号**（2 个文件，按次数）：`Writer::new`×1；`Compression::Deflated`×1；`Compression`×1；`Writer`×1
<details><summary>使用的文件（2）</summary>

- `crates/export/src/zip.rs`
- `crates/ui-egui/src/platform/open_worker/tests.rs`

</details>

## 分组 C PDF 与图像

### `craft-cms`

- **组**：C PDF 与图像　**去向**：REPLACE → moxcms（官方）
- **理由**：ICC 色彩管理（Profile、Intent、TransformOptions、builtin::srgb_v2），engine、print、preflight 等使用。
- **官方候选库**：moxcms 0.9.3 · BSD-3-Clause OR Apache-2.0
- **注意**：W3 先试 moxcms 并比较数值。
- **被依赖**：工作区 halopdf-automation, halopdf-engine, halopdf-preflight, halopdf-print；框架内 craft-color-ui
- **HaloPDF 直接使用的符号**（5 个文件，按次数）：`Builtin::AdobeRgbCompat`×4；`Intent`×1；`Builtin`×1；`ColorSpace`×1；`Profile`×1；`TransformOptions`×1；`cached`×1；`Curve`×1；`Builtin::CoatedCmyk`×1；`builtin::srgb_v2`×1
<details><summary>使用的文件（5）</summary>

- `crates/automation/tests/it/automation.rs`
- `crates/automation/tests/it/automation_roots.rs`
- `crates/engine/src/tests.rs`
- `crates/preflight/src/icc.rs`
- `crates/print/src/colour.rs`

</details>

### `craft-dds`

- **组**：C PDF 与图像　**去向**：DELETE
- **理由**：DDS 纹理格式，只被 image-codecs 依赖，HaloPDF 不读写 DDS。
- **注意**：W3：只为图像应用服务就删除。
- **被依赖**：工作区 无；框架内 craft-image-codecs
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-image-codecs`

- **组**：C PDF 与图像　**去向**：REPLACE → image、png 等（官方）
- **理由**：图像编解码门面（Image::from_u8、encode、decode），34 个文件使用，是 C 组最大用户。
- **官方候选库**：image 0.25.10 · MIT OR Apache-2.0；png 0.18.1 · MIT OR Apache-2.0
- **注意**：W3 先试官方库，逐项比对 CMYK、TIFF、损坏图片的行为。
- **被依赖**：工作区 halopdf-automation, halopdf-cli, halopdf-create, halopdf-engine, halopdf-ocr, halopdf-optimize, halopdf-ui-egui, xtask；框架内 无
- **HaloPDF 直接使用的符号**（34 个文件，按次数）：`Image::from_u8`×75；`encode`×74；`ChannelLayout::Rgb`×71；`Format::Png`×57；`EncodeOptions::default`×57；`Format::Jpeg`×25；`ChannelLayout::Rgba`×24；`EncodeOptions`×16；`decode`×16；`ChannelLayout::Gray`×12；`decode_as_with`×11；`DecodeOptions::default`×7；`DecodeOptions`×6；`Limits`×6；另有 27 项
<details><summary>使用的文件（34）</summary>

- `apps/halopdf-cli/tests/it/option_operands.rs`
- `apps/halopdf-cli/tests/it/owner_password.rs`
- `crates/automation/tests/it/automation.rs`
- `crates/automation/tests/it/backdrop.rs`
- `crates/automation/tests/it/model_3d.rs`
- `crates/automation/tests/it/model_render.rs`
- `crates/automation/tests/it/optimize_content_boundaries.rs`
- `crates/create/src/extract.rs`
- `crates/create/src/lib.rs`
- `crates/create/src/tests.rs`
- `crates/create/src/upright_image.rs`
- `crates/engine/src/camera.rs`
- `crates/engine/src/copy_image.rs`
- `crates/engine/src/export.rs`
- `crates/engine/src/mark_picture.rs`
- `crates/engine/src/pictures.rs`
- `crates/engine/src/signature_image.rs`
- `crates/engine/src/tests.rs`
- `crates/engine/tests/it/fill_sign.rs`
- `crates/engine/tests/it/image_flip.rs`
- `crates/ocr/src/tesseract.rs`
- `crates/optimize/src/images.rs`
- `crates/optimize/tests/it/jpeg_color_transform.rs`
- `crates/optimize/tests/it/optimize.rs`
- `crates/optimize/tests/it/tiles.rs`
- `crates/ui-egui/examples/shot.rs`
- `crates/ui-egui/src/workflows/combine_ui/tests.rs`
- `crates/ui-egui/src/workflows/create_ui.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/tests/it/content.rs`
- `crates/ui-egui/tests/it/create.rs`
- `crates/ui-egui/tests/it/javascript.rs`
- `crates/ui-egui/tests/it/reading_colors.rs`
- `xtask/src/demo_pdf/raster.rs`

</details>

### `craft-jpeg`

- **组**：C PDF 与图像　**去向**：REPLACE → zune-jpeg（官方）
- **理由**：JPEG 解码（decode、Samples、Limits），create 与 optimize 使用。
- **官方候选库**：zune-jpeg 0.5.17 · MIT OR Apache-2.0 OR Zlib
- **注意**：CMYK JPEG 与损坏图片要逐项比对现有测试。
- **被依赖**：工作区 halopdf-create, halopdf-optimize；框架内 craft-image-codecs
- **HaloPDF 直接使用的符号**（2 个文件，按次数）：`Samples::U8`×4；`Limits::default`×3；`decode`×3；`Decoded`×1
<details><summary>使用的文件（2）</summary>

- `crates/create/src/extract.rs`
- `crates/optimize/src/images.rs`

</details>

### `craft-metadata`

- **组**：C PDF 与图像　**去向**：MERGE → crates/pdf
- **理由**：XMP 元数据，只被 image-codecs 依赖，没有 HaloPDF 直接引用。
- **注意**：仅在写入 XMP 时保留。
- **被依赖**：工作区 无；框架内 craft-image-codecs
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-pdf`

- **组**：C PDF 与图像　**去向**：MERGE → crates/pdf
- **理由**：PDF 对象层与解释器（interpret、fonts、syntax 等），被 content、cos、crypt、filters、fonts、render 直接使用。
- **注意**：与 crates/cos crypt filters content 合并（W3）。
- **被依赖**：工作区 halopdf-content, halopdf-cos, halopdf-crypt, halopdf-filters, halopdf-fonts, halopdf-render；框架内 craft-ui-patterns
- **HaloPDF 直接使用的符号**（15 个文件，按次数）：`interpret::font`×9；`fonts::wire`×8；`interpret::hayro_cmap`×6；`(module path)`×4；`syntax::page`×4；`interpret::InterpreterSettings`×3；`syntax::Pdf`×3；`OpenError::Load`×3；`raster::Options`×2；`raster::ColorReplacement`×2；`OpenOptions`×2；`interpret::InterpreterWarning`×2；`syntax::DecryptionError`×1；`syntax::LoadPdfError`×1；另有 29 项
<details><summary>使用的文件（15）</summary>

- `crates/content/src/lib.rs`
- `crates/cos/src/lib.rs`
- `crates/crypt/src/lib.rs`
- `crates/filters/src/lib.rs`
- `crates/fonts/src/embedding.rs`
- `crates/fonts/src/lib.rs`
- `crates/render/src/backend.rs`
- `crates/render/src/inspect/core.rs`
- `crates/render/src/raster.rs`
- `crates/render/src/reading.rs`
- `crates/render/src/system_font.rs`
- `crates/render/src/text.rs`
- `crates/render/src/text/device.rs`
- `crates/render/src/text/tests.rs`
- `crates/render/tests/it/open_type_cff_simple_font.rs`

</details>

### `craft-pkcs7`

- **组**：C PDF 与图像　**去向**：MERGE → crates/sign
- **理由**：PKCS#7 签名（cms::sign_with、keys、x509），sign crate 使用 30 处。
- **注意**：W3 指定并入 sign。
- **被依赖**：工作区 halopdf-sign；框架内 无
- **HaloPDF 直接使用的符号**（6 个文件，按次数）：`DigestAlg`×3；`keys::Scheme`×3；`PublicKey`×2；`keys::PssParams`×2；`x509::Certificate`×2；`cms::SigningCertificate`×1；`cms::SigningInput`×1；`cms::sign_with`×1；`keys::PublicKey`×1；`der`×1；`Error`×1；`Error::Malformed`×1；`Error::Unsupported`×1；`Error::WrongPassword`×1；另有 16 项
<details><summary>使用的文件（6）</summary>

- `crates/sign/src/cms.rs`
- `crates/sign/src/der.rs`
- `crates/sign/src/keys.rs`
- `crates/sign/src/revocation.rs`
- `crates/sign/src/timestamp.rs`
- `crates/sign/src/x509.rs`

</details>

### `craft-stream-codecs`

- **组**：C PDF 与图像　**去向**：REPLACE → miniz_oxide、weezl（官方）
- **理由**：PDF 流编解码（Flate、LZW 等），只被 craft-pdf 依赖。
- **官方候选库**：miniz_oxide 0.9.1 · MIT OR Zlib OR Apache-2.0；weezl 0.2.1 · MIT OR Apache-2.0
- **注意**：两者已在工作区 Cargo.toml 的依赖表中。
- **被依赖**：工作区 无；框架内 craft-pdf
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-svg`

- **组**：C PDF 与图像　**去向**：MERGE → crates/ui-kit 与 crates/sign
- **理由**：SVG 只被界面框架（ui-contract、ui-shell、ui-widgets）依赖，图标渲染。
- **注意**：W3：只保留图标与签名外观用到的部分。
- **被依赖**：工作区 无；框架内 craft-ui-contract, craft-ui-shell, craft-ui-widgets
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-tiff`

- **组**：C PDF 与图像　**去向**：REPLACE → tiff（官方）
- **理由**：TIFF 读写（IFD、Strips、tags），engine 与 create 使用 23 处。
- **官方候选库**：tiff 0.11.3 · MIT
- **注意**：带色彩配置的 TIFF 要比对。
- **被依赖**：工作区 halopdf-create, halopdf-engine；框架内 craft-image-codecs, craft-metadata
- **HaloPDF 直接使用的符号**（4 个文件，按次数）：`Value::Short`×18；`Value::Long`×8；`tags::BITS_PER_SAMPLE`×5；`tags::COMPRESSION`×5；`ByteOrder::Little`×4；`IfdBuilder::new`×4；`tags::IMAGE_WIDTH`×4；`tags::IMAGE_LENGTH`×4；`tags::PHOTOMETRIC`×4；`tags::SAMPLES_PER_PIXEL`×4；`ImageData::Strips`×4；`ByteOrder::Big`×2；`parse_ifd_at`×2；`ParseOptions::default`×2；另有 9 项
<details><summary>使用的文件（4）</summary>

- `crates/create/src/lib.rs`
- `crates/create/src/tests.rs`
- `crates/create/src/upright_image.rs`
- `crates/engine/src/tests.rs`

</details>

## 分组 D 界面框架

### `craft-behavior`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：交互行为（IconId、Selection、CursorIcon、CanvasView 等），经 craft::behavior 被 110 个文件使用。
- **被依赖**：工作区 无；框架内 craft, craft-automation, craft-browse, craft-color-ui, craft-dialogs, craft-draw, craft-font-manager, craft-imaging, craft-menu, craft-pages, craft-print, craft-review, craft-text, craft-theme-store, craft-ui-canvas, craft-ui-contract, craft-ui-panels, craft-ui-patterns, craft-ui-shell, craft-ui-widgets, craft-window
- **HaloPDF 直接使用的符号**（110 个文件，按次数）：`IconId`×42；`kurbo::Point`×27；`Selection`×22；`DisplayOrder`×22；`ItemSource`×22；`CursorIcon`×20；`CancelReason`×16；`Cursor`×16；`CanvasView`×13；`SelectionChange`×13；`kurbo::Rect`×12；`IconId::new`×11；`EditEvent`×9；`Input`×9；另有 97 项
<details><summary>使用的文件（110）</summary>

- `apps/halopdf/src/desktop_monitors.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/keys.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/bars.rs`
- `crates/ui-egui/src/canvas/crop.rs`
- `crates/ui-egui/src/canvas/find.rs`
- `crates/ui-egui/src/canvas/image_pick.rs`
- `crates/ui-egui/src/canvas/navigation.rs`
- `crates/ui-egui/src/canvas/organize.rs`
- `crates/ui-egui/src/canvas/page_menu.rs`
- `crates/ui-egui/src/canvas/page_overlays.rs`
- `crates/ui-egui/src/canvas/page_parts.rs`
- `crates/ui-egui/src/canvas/page_select.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/pictures.rs`
- `crates/ui-egui/src/canvas/selection.rs`
- `crates/ui-egui/src/canvas/signature_drag.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/cards.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/chrome/doc_tabs.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/chrome/status_bar.rs`
- `crates/ui-egui/src/chrome/view_rail.rs`
- `crates/ui-egui/src/commands.rs`
- `crates/ui-egui/src/dialogs/about.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/pin_tools.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/dialogs/prompts.rs`
- `crates/ui-egui/src/dialogs/properties.rs`
- `crates/ui-egui/src/dialogs/signature.rs`
- `crates/ui-egui/src/editing.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/editing/tests.rs`
- `crates/ui-egui/src/home.rs`
- `crates/ui-egui/src/hotbar.rs`
- `crates/ui-egui/src/icons.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/panels.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/panels/attachments.rs`
- `crates/ui-egui/src/panels/bookmarks.rs`
- `crates/ui-egui/src/panels/comments_panel.rs`
- `crates/ui-egui/src/panels/edit.rs`
- `crates/ui-egui/src/panels/fields.rs`
- `crates/ui-egui/src/panels/format_text_ui.rs`
- `crates/ui-egui/src/panels/layers.rs`
- `crates/ui-egui/src/panels/organize_panel.rs`
- `crates/ui-egui/src/panels/pages.rs`
- `crates/ui-egui/src/panels/search_ui.rs`
- `crates/ui-egui/src/panels/side_panels.rs`
- `crates/ui-egui/src/panels/tools.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/calc_order_ui.rs`
- `crates/ui-egui/src/tools/camera_ui.rs`
- `crates/ui-egui/src/tools/comments/bridge.rs`
- `crates/ui-egui/src/tools/comments/colours.rs`
- `crates/ui-egui/src/tools/comments/menu.rs`
- `crates/ui-egui/src/tools/comments/overlay.rs`
- `crates/ui-egui/src/tools/comments/tests.rs`
- `crates/ui-egui/src/tools/comments/tool.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_tool.rs`
- `crates/ui-egui/src/tools/edit_text_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui/draft.rs`
- `crates/ui-egui/src/tools/edit_text_ui/image.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/fill_sign.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/fill_sign/type_box.rs`
- `crates/ui-egui/src/tools/forms_ui.rs`
- `crates/ui-egui/src/tools/forms_ui/choice_list.rs`
- `crates/ui-egui/src/tools/forms_ui/editor.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/object_ui.rs`
- `crates/ui-egui/src/tools/prepare.rs`
- `crates/ui-egui/src/tools/prepare/properties.rs`
- `crates/ui-egui/src/tools/prepare/tabs.rs`
- `crates/ui-egui/src/tools/prepare/tool.rs`
- `crates/ui-egui/src/tools/redact_ui/tool.rs`
- `crates/ui-egui/src/tools/sign_ui/cert_viewer.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/sign_ui/panel.rs`
- `crates/ui-egui/src/tools/sign_ui/tool.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/tools/tags_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/combine_grid.rs`
- `crates/ui-egui/src/workflows/combine_grid/card.rs`
- `crates/ui-egui/src/workflows/combine_ui.rs`
- `crates/ui-egui/src/workflows/combine_ui/actions.rs`
- `crates/ui-egui/src/workflows/combine_ui/session.rs`
- `crates/ui-egui/src/workflows/combine_ui/table.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/js_dialogs.rs`
- `crates/ui-egui/src/workflows/ocr_verify/panes.rs`
- `crates/ui-egui/src/workflows/ocr_verify/screen.rs`
- `crates/ui-egui/src/workflows/ocr_verify/source.rs`
- `crates/ui-egui/src/workflows/optimize_ui.rs`
- `crates/ui-egui/src/workflows/print_ui/body.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/fill_sign.rs`
- `crates/ui-egui/tests/it/print.rs`
- `crates/ui-egui/tests/it/ui.rs`

</details>

### `craft-host`

- **组**：D 界面框架　**去向**：MERGE → crates/platform
- **理由**：宿主接口（Host、AppInfo、ManualJobs、ScriptedFiles、Wake 等），110 个文件使用；其中大量是测试替身。
- **注意**：测试替身跟着测试走。
- **被依赖**：工作区 无；框架内 craft, craft-automation, craft-behavior, craft-browse, craft-color-ui, craft-dialogs, craft-draw, craft-font-manager, craft-imaging, craft-keymap, craft-menu, craft-platform, craft-print, craft-review, craft-settings, craft-text, craft-ui-contract, craft-ui-panels, craft-ui-patterns, craft-ui-shell, craft-ui-widgets, craft-update, craft-web-host, craft-window
- **HaloPDF 直接使用的符号**（110 个文件，按次数）：`Picked`×43；`ScriptedFiles`×38；`Wake`×37；`ManualJobs`×35；`Host`×34；`AppInfo`×32；`PickRequest`×25；`queue::Priority`×25；`queue::JobQueue`×16；`ManualJobs::new`×14；`Wake::none`×14；`Host::builder`×13；`WriteIntent`×13；`queue::QueueOptions`×11；另有 28 项
<details><summary>使用的文件（110）</summary>

- `apps/halopdf/src/main.rs`
- `apps/halopdf/src/single_instance.rs`
- `apps/halopdf/src/startup.rs`
- `apps/halopdf/src/tests.rs`
- `crates/ui-egui/examples/shot.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/clipboard.rs`
- `crates/ui-egui/src/app/commands.rs`
- `crates/ui-egui/src/app/files.rs`
- `crates/ui-egui/src/app/links.rs`
- `crates/ui-egui/src/app/picks.rs`
- `crates/ui-egui/src/app/reload.rs`
- `crates/ui-egui/src/app/window.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/cache.rs`
- `crates/ui-egui/src/canvas/image_pick.rs`
- `crates/ui-egui/src/canvas/page_menu.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/pictures.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/chrome/doc_tabs.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/confined_files.rs`
- `crates/ui-egui/src/dialogs/bates_files_ui.rs`
- `crates/ui-egui/src/dialogs/comment_props.rs`
- `crates/ui-egui/src/dialogs/marks_picture.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/editing/save.rs`
- `crates/ui-egui/src/editing/tests.rs`
- `crates/ui-egui/src/fonts.rs`
- `crates/ui-egui/src/frame_guard.rs`
- `crates/ui-egui/src/home.rs`
- `crates/ui-egui/src/home/folders_ui.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/menus/tab_context.rs`
- `crates/ui-egui/src/persist/recent_check.rs`
- `crates/ui-egui/src/persist/recovery.rs`
- `crates/ui-egui/src/platform/open_worker.rs`
- `crates/ui-egui/src/platform/open_worker/tests.rs`
- `crates/ui-egui/src/state.rs`
- `crates/ui-egui/src/tab_group.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/sign_ui.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/workflows/actions_ui.rs`
- `crates/ui-egui/src/workflows/combine_grid/source.rs`
- `crates/ui-egui/src/workflows/combine_grid/tests.rs`
- `crates/ui-egui/src/workflows/combine_ui/session.rs`
- `crates/ui-egui/src/workflows/create_multiple_ui.rs`
- `crates/ui-egui/src/workflows/create_ui.rs`
- `crates/ui-egui/src/workflows/export_ui.rs`
- `crates/ui-egui/src/workflows/files.rs`
- `crates/ui-egui/src/workflows/job_count.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify.rs`
- `crates/ui-egui/src/workflows/ocr_web.rs`
- `crates/ui-egui/src/workflows/optimize_ui.rs`
- `crates/ui-egui/src/workflows/print_ui.rs`
- `crates/ui-egui/src/workflows/web_print.rs`
- `crates/ui-egui/tests/it/accessibility.rs`
- `crates/ui-egui/tests/it/actions.rs`
- `crates/ui-egui/tests/it/agents.rs`
- `crates/ui-egui/tests/it/attach_picker_target.rs`
- `crates/ui-egui/tests/it/attachment_row.rs`
- `crates/ui-egui/tests/it/bates_files.rs`
- `crates/ui-egui/tests/it/commands.rs`
- `crates/ui-egui/tests/it/comments.rs`
- `crates/ui-egui/tests/it/compare.rs`
- `crates/ui-egui/tests/it/content.rs`
- `crates/ui-egui/tests/it/control.rs`
- `crates/ui-egui/tests/it/create.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/export.rs`
- `crates/ui-egui/tests/it/fill_sign.rs`
- `crates/ui-egui/tests/it/folders.rs`
- `crates/ui-egui/tests/it/forms.rs`
- `crates/ui-egui/tests/it/javascript.rs`
- `crates/ui-egui/tests/it/marks.rs`
- `crates/ui-egui/tests/it/ocr.rs`
- `crates/ui-egui/tests/it/optimize.rs`
- `crates/ui-egui/tests/it/pickers.rs`
- `crates/ui-egui/tests/it/pinned_tools.rs`
- `crates/ui-egui/tests/it/pointer.rs`
- `crates/ui-egui/tests/it/portfolio.rs`
- `crates/ui-egui/tests/it/prepare.rs`
- `crates/ui-egui/tests/it/print.rs`
- `crates/ui-egui/tests/it/recovery.rs`
- `crates/ui-egui/tests/it/redact.rs`
- `crates/ui-egui/tests/it/reload.rs`
- `crates/ui-egui/tests/it/scan_clean.rs`
- `crates/ui-egui/tests/it/signing.rs`
- `crates/ui-egui/tests/it/snapshot_tabs.rs`
- `crates/ui-egui/tests/it/split_view_edits.rs`
- `crates/ui-egui/tests/it/support/mod.rs`
- `crates/ui-egui/tests/it/trust_signer.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/it/updates.rs`
- `crates/ui-egui/tests/it/view.rs`
- `crates/ui-egui/tests/it/viewer.rs`
- `crates/ui-egui/tests/page_shadows.rs`
- `crates/ui-egui/tests/perf.rs`
- `crates/ui-egui/tests/play.rs`
- `crates/ui-egui/tests/support/mod.rs`

</details>

### `craft-i18n`

- **组**：D 界面框架　**去向**：MERGE → crates/i18n
- **理由**：界面翻译、区域与日期格式（I18n、Lang、DateFormat 等），17 个文件使用。
- **注意**：计划 W4 表：移入 crates/i18n。
- **被依赖**：工作区 halopdf-ui-egui；框架内 craft, craft-browse, craft-color-ui, craft-dialogs, craft-draw, craft-font-manager, craft-host, craft-imaging, craft-keymap, craft-menu, craft-platform, craft-review, craft-ui-canvas, craft-ui-contract, craft-ui-panels, craft-ui-patterns, craft-ui-shell, craft-ui-widgets
- **HaloPDF 直接使用的符号**（17 个文件，按次数）：`WordSet`×4；`DateFormat::new`×3；`Region::from_tag`×3；`Region::system`×3；`Lang::EN`×3；`Embedded`×2；`CalendarDate::new`×2；`DateTime`×1；`DateStyle`×1；`DateLength::Long`×1；`Format::new`×1；`Digits::Locale`×1；`Han`×1；`I18n`×1；另有 15 项
<details><summary>使用的文件（17）</summary>

- `crates/ui-egui/build.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/frame.rs`
- `crates/ui-egui/src/dialogs/prompts.rs`
- `crates/ui-egui/src/editing.rs`
- `crates/ui-egui/src/fonts.rs`
- `crates/ui-egui/src/home/folders_ui.rs`
- `crates/ui-egui/src/i18n.rs`
- `crates/ui-egui/src/menus/tab_context.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/persist/paper.rs`
- `crates/ui-egui/src/persist/units.rs`
- `crates/ui-egui/src/tools/forms_ui/calendar.rs`
- `crates/ui-egui/src/workflows/combine_ui/table.rs`
- `crates/ui-egui/tests/it/find_replace.rs`
- `crates/ui-egui/tests/it/forms.rs`
- `crates/ui-egui/tests/it/support/mod.rs`

</details>

### `craft-keymap`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：快捷键（CommandRef、Mods、Key、Chord），21 个文件使用。
- **被依赖**：工作区 halopdf-ui-egui；框架内 craft, craft-automation, craft-behavior, craft-color-ui, craft-draw, craft-imaging, craft-menu, craft-pages, craft-review, craft-text, craft-ui-canvas, craft-ui-contract, craft-ui-panels, craft-ui-patterns, craft-ui-widgets
- **HaloPDF 直接使用的符号**（21 个文件，按次数）：`CommandRef`×11；`Mods`×8；`Key`×5；`Chord`×2；`Key::M`×1；`CommandDef`×1；`Keymap`×1；`Platform`×1；`Scopes`×1
<details><summary>使用的文件（21）</summary>

- `crates/ui-egui/src/canvas/organize.rs`
- `crates/ui-egui/src/canvas/page_parts.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/presenter.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/commands/catalog.rs`
- `crates/ui-egui/src/dialogs/shortcuts.rs`
- `crates/ui-egui/src/hotbar.rs`
- `crates/ui-egui/src/menus.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/panels/bookmarks.rs`
- `crates/ui-egui/src/panels/layers.rs`
- `crates/ui-egui/src/panels/pages.rs`
- `crates/ui-egui/src/panels/side_panels.rs`
- `crates/ui-egui/src/tools/comments/tool.rs`
- `crates/ui-egui/src/tools/fill_sign.rs`
- `crates/ui-egui/src/tools/forms_ui.rs`
- `crates/ui-egui/src/tools/object_ui.rs`
- `crates/ui-egui/tests/it/commands.rs`
- `crates/ui-egui/tests/it/support/mod.rs`

</details>

### `craft-menu`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：菜单定义（MenuBar、Ribbon、Chord、mac_layout、NativeMenu），8 个文件使用。
- **注意**：U3（标题栏、菜单、快捷键）会改这里。
- **被依赖**：工作区 halopdf-ui-egui；框架内 craft
- **HaloPDF 直接使用的符号**（8 个文件，按次数）：`MenuBar`×2；`Chord`×2；`mac_layout`×2；`layout`×2；`Ribbon`×2；`Chord::new`×1；`CommandRef::with_params`×1；`NativeMenu`×1；`CommandRef`×1；`Document`×1；`Gate`×1；`Item`×1；`ItemRole`×1；`ItemState`×1；另有 22 项
<details><summary>使用的文件（8）</summary>

- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/commands/catalog.rs`
- `crates/ui-egui/src/dialogs/shortcuts.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/menus.rs`
- `crates/ui-egui/tests/it/commands.rs`
- `crates/ui-egui/tests/it/comments.rs`

</details>

### `craft-platform`

- **组**：D 界面框架　**去向**：MERGE → crates/platform
- **理由**：系统接口：剪贴板、文件打开与监视、自动保存、会话，43 个文件使用。
- **官方候选库**：arboard 3.7.0 · MIT OR Apache-2.0；notify 9.0.1 · CC0-1.0
- **注意**：剪贴板与文件监视的官方库候选见下，是否替换由 W4 决定。notify 的许可证字段为 CC0-1.0，见“未能确定”第 5 条。
- **被依赖**：工作区 无；框架内 craft, craft-automation, craft-browse, craft-color-ui, craft-dialogs, craft-ui-contract, craft-ui-shell, craft-web-host
- **HaloPDF 直接使用的符号**（43 个文件，按次数）：`clipboard::Clipboard`×31；`open::FileIntake`×30；`watch::FileWatch`×29；`clipboard::EventClipboard`×15；`clipboard::SystemClipboard`×14；`open::IntakeSender`×6；`autosave::RecoveryEntry`×6；`watch::FileStamp`×6；`session::Session`×6；`clipboard::Flavor`×5；`clipboard::ClipboardImage`×5；`clipboard::TEXT`×5；`autosave::RecoveryStore`×4；`clipboard::ClipboardError`×3；另有 26 项
<details><summary>使用的文件（43）</summary>

- `apps/halopdf/src/apple_events.rs`
- `apps/halopdf/src/main.rs`
- `apps/halopdf/src/single_instance.rs`
- `apps/halopdf/src/startup.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/clipboard.rs`
- `crates/ui-egui/src/app/clipboard/wayland.rs`
- `crates/ui-egui/src/app/files.rs`
- `crates/ui-egui/src/app/input.rs`
- `crates/ui-egui/src/app/links.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/app/reload.rs`
- `crates/ui-egui/src/app/settings.rs`
- `crates/ui-egui/src/canvas/image_pick.rs`
- `crates/ui-egui/src/canvas/pictures.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/chrome/doc_tabs.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/editing/tests.rs`
- `crates/ui-egui/src/frame_guard.rs`
- `crates/ui-egui/src/i18n.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/menus/tab_context.rs`
- `crates/ui-egui/src/persist/last_session.rs`
- `crates/ui-egui/src/persist/recovery.rs`
- `crates/ui-egui/src/platform/open_worker/tests.rs`
- `crates/ui-egui/src/state.rs`
- `crates/ui-egui/src/tools/comments/popups.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/sign_ui.rs`
- `crates/ui-egui/src/workflows/create_ui.rs`
- `crates/ui-egui/tests/it/attach_picker_target.rs`
- `crates/ui-egui/tests/it/control.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/pickers.rs`
- `crates/ui-egui/tests/it/pointer.rs`
- `crates/ui-egui/tests/it/recovery.rs`
- `crates/ui-egui/tests/it/reload.rs`
- `crates/ui-egui/tests/it/support/mod.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/it/viewer.rs`
- `crates/ui-egui/tests/support/mod.rs`

</details>

### `craft-settings`

- **组**：D 界面框架　**去向**：MERGE → crates/platform
- **理由**：设置存储（SettingsStore、Location、paths），4 个文件。
- **被依赖**：工作区 无；框架内 craft, craft-browse, craft-color-ui, craft-draw, craft-ui-contract, craft-window
- **HaloPDF 直接使用的符号**（4 个文件，按次数）：`Resolved`×5；`Location::Dir`×3；`OpenOptions::new`×3；`SettingsStore`×2；`paths::self`×2；`paths::Portable`×2；`paths::Probe`×2；`Location::Auto`×2；`Rule::Portable`×2；`Location`×1；`OpenOptions`×1；`LegacyFile`×1；`SectionError`×1；`Settings`×1；另有 7 项
<details><summary>使用的文件（4）</summary>

- `apps/halopdf-cli/src/agents.rs`
- `apps/halopdf/src/main.rs`
- `crates/ui-egui/src/app/settings.rs`
- `crates/ui-egui/tests/it/legacy_settings.rs`

</details>

### `craft-theme`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：主题令牌（Tone、Srgba、ModeChoice 等），66 个文件使用；AGENTS 规定颜色、字号、字体来自主题令牌。
- **被依赖**：工作区 无；框架内 craft, craft-automation, craft-behavior, craft-browse, craft-color-ui, craft-draw, craft-font-manager, craft-imaging, craft-menu, craft-pages, craft-platform, craft-print, craft-review, craft-text, craft-theme-store, craft-ui-canvas, craft-ui-contract, craft-ui-panels, craft-ui-patterns, craft-ui-shell, craft-ui-widgets, craft-update
- **HaloPDF 直接使用的符号**（66 个文件，按次数）：`variant::Tone`×35；`Srgba`×10；`ModeChoice`×8；`TypeRole`×8；`Variant`×5；`MotionChoice`×4；`selection::MotionChoice`×3；`ModeChoice::Dark`×3；`ModeChoice::System`×3；`ModeChoice::Light`×2；`variant::Variant`×2；`color::Rgba`×2；`format::parse`×2；`variant::Emphasis`×2；另有 13 项
<details><summary>使用的文件（66）</summary>

- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/control.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/app/settings.rs`
- `crates/ui-egui/src/canvas/bars.rs`
- `crates/ui-egui/src/canvas/organize.rs`
- `crates/ui-egui/src/canvas/page_overlays.rs`
- `crates/ui-egui/src/canvas/rulers.rs`
- `crates/ui-egui/src/cards.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/chrome/status_bar.rs`
- `crates/ui-egui/src/chrome/view_rail.rs`
- `crates/ui-egui/src/colour_picker.rs`
- `crates/ui-egui/src/commands.rs`
- `crates/ui-egui/src/commands/catalog.rs`
- `crates/ui-egui/src/dialogs/bates_files_ui.rs`
- `crates/ui-egui/src/dialogs/comment_props.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/dialogs/prompts.rs`
- `crates/ui-egui/src/dialogs/protect.rs`
- `crates/ui-egui/src/dialogs/rename_ui.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/hotbar.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/notices.rs`
- `crates/ui-egui/src/panels.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/panels/bookmarks.rs`
- `crates/ui-egui/src/panels/format_text_ui.rs`
- `crates/ui-egui/src/panels/tools.rs`
- `crates/ui-egui/src/tab_group.rs`
- `crates/ui-egui/src/theme.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/calc_order_ui.rs`
- `crates/ui-egui/src/tools/comments/colours.rs`
- `crates/ui-egui/src/tools/comments/tests.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/prepare/dialog.rs`
- `crates/ui-egui/src/tools/prepare/properties.rs`
- `crates/ui-egui/src/tools/prepare/tabs.rs`
- `crates/ui-egui/src/tools/redact_ui/dialogs.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/sign_ui/panel.rs`
- `crates/ui-egui/src/tools/tags_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/combine_grid/card.rs`
- `crates/ui-egui/src/workflows/combine_ui/table.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify/panes.rs`
- `crates/ui-egui/src/workflows/ocr_verify/screen.rs`
- `crates/ui-egui/src/workflows/ocr_verify/source.rs`
- `crates/ui-egui/tests/it/javascript.rs`
- `crates/ui-egui/tests/it/legacy_settings.rs`
- `crates/ui-egui/tests/it/preferences.rs`
- `crates/ui-egui/tests/it/theme.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/it/view.rs`
- `crates/ui-egui/tests/it/viewer.rs`

</details>

### `craft-ui-canvas`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：画布与对话栈（dialog、canvas::ToolContext、CanvasTool），96 个文件。
- **被依赖**：工作区 无；框架内 craft-ui
- **HaloPDF 直接使用的符号**（96 个文件，按次数）：`ui::dialog::dialog_id`×38；`ui::dialog::DialogResult`×27；`ui::dialog::DialogId`×24；`ui::canvas::ToolContext`×18；`ui::dialog::StackDialog`×16；`ui::canvas::CanvasTool`×16；`ui::canvas::ToolAction`×16；`ui::canvas::ToolPath`×16；`ui::canvas::ToolPointer`×16；`ui::dialog::DialogStack`×12；`ui::canvas::ToolKey`×9；`ui::testing::windows`×7；`ui::canvas::ToolClaims`×6；`ui::canvas_controls::TaskBar`×6；另有 52 项
<details><summary>使用的文件（96）</summary>

- `crates/ui-egui/examples/properties_scenarios.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/crop.rs`
- `crates/ui-egui/src/canvas/find.rs`
- `crates/ui-egui/src/canvas/image_pick.rs`
- `crates/ui-egui/src/canvas/page_box_drag.rs`
- `crates/ui-egui/src/canvas/page_menu.rs`
- `crates/ui-egui/src/canvas/page_select.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/presenter.rs`
- `crates/ui-egui/src/canvas/selection.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/colour_picker.rs`
- `crates/ui-egui/src/dialogs/attachment_description.rs`
- `crates/ui-egui/src/dialogs/bates_files_ui.rs`
- `crates/ui-egui/src/dialogs/bookmark_styles_ui.rs`
- `crates/ui-egui/src/dialogs/comment_props.rs`
- `crates/ui-egui/src/dialogs/convert_colours_ui.rs`
- `crates/ui-egui/src/dialogs/hairlines_ui.rs`
- `crates/ui-egui/src/dialogs/host.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/page_props.rs`
- `crates/ui-egui/src/dialogs/pageboxes.rs`
- `crates/ui-egui/src/dialogs/pin_tools.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/dialogs/printer_marks_ui.rs`
- `crates/ui-egui/src/dialogs/prompts.rs`
- `crates/ui-egui/src/dialogs/properties.rs`
- `crates/ui-egui/src/dialogs/protect.rs`
- `crates/ui-egui/src/dialogs/rename_ui.rs`
- `crates/ui-egui/src/dialogs/signature.rs`
- `crates/ui-egui/src/dialogs/standards_ui.rs`
- `crates/ui-egui/src/dialogs/summarize.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/editing.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/editing/save.rs`
- `crates/ui-egui/src/editing/tests.rs`
- `crates/ui-egui/src/frame_guard.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/menus/tab_context.rs`
- `crates/ui-egui/src/panes.rs`
- `crates/ui-egui/src/persist/recovery.rs`
- `crates/ui-egui/src/platform/ui_scale.rs`
- `crates/ui-egui/src/platform/updates.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/camera_ui.rs`
- `crates/ui-egui/src/tools/comments/overlay.rs`
- `crates/ui-egui/src/tools/comments/tool.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_tool.rs`
- `crates/ui-egui/src/tools/edit_text_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui/image.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/fill_sign.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/object_ui.rs`
- `crates/ui-egui/src/tools/prepare/dialog.rs`
- `crates/ui-egui/src/tools/prepare/tool.rs`
- `crates/ui-egui/src/tools/redact_ui/dialogs.rs`
- `crates/ui-egui/src/tools/redact_ui/tool.rs`
- `crates/ui-egui/src/tools/sign_ui/cert_viewer.rs`
- `crates/ui-egui/src/tools/sign_ui/tool.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/actions_ui.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/create_ui.rs`
- `crates/ui-egui/src/workflows/export_ui.rs`
- `crates/ui-egui/src/workflows/js_dialogs.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify/source.rs`
- `crates/ui-egui/src/workflows/optimize_ui.rs`
- `crates/ui-egui/src/workflows/scan_clean_ui.rs`
- `crates/ui-egui/tests/it/bulk_fields.rs`
- `crates/ui-egui/tests/it/control.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/fill_sign.rs`
- `crates/ui-egui/tests/it/marks.rs`
- `crates/ui-egui/tests/it/prepare.rs`
- `crates/ui-egui/tests/it/print.rs`
- `crates/ui-egui/tests/it/properties_session.rs`
- `crates/ui-egui/tests/it/scan_clean.rs`
- `crates/ui-egui/tests/it/support/mod.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/it/updates.rs`
- `crates/ui-egui/tests/it/viewer.rs`
- `crates/ui-egui/tests/perf.rs`

</details>

### `craft-ui-contract`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：组件契约与运行时（Bind、Show、Props、runtime::env 等），经 craft_ui 被 168 个文件使用。
- **注意**：依赖 inventory 注册命令集，见“注意事项”；计划说它最值得简化。
- **被依赖**：工作区 无；框架内 craft-ui, craft-ui-widgets
- **HaloPDF 直接使用的符号**（168 个文件，按次数）：`ui::contract::Bind`×83；`ui::contract::Show`×80；`ui::primitives::textures`×74；`ui::runtime::env`×73；`ui::contract::Props`×66；`ui::contract::ShowContainer`×53；`ui::contract::ShowCollection`×33；`ui::runtime::commands`×31；`ui::contract::CollectionEvent`×28；`ui::contract::Entry`×27；`ui::contract::SelectMode`×27；`ui::primitives::Draw`×22；`ui::style::DataColor`×21；`ui::primitives::IconSpec`×19；另有 120 项
<details><summary>使用的文件（168）</summary>

- `apps/halopdf/src/main.rs`
- `apps/halopdf/src/tests.rs`
- `crates/ui-egui/examples/properties_scenarios.rs`
- `crates/ui-egui/examples/shot.rs`
- `crates/ui-egui/src/agents.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/clipboard.rs`
- `crates/ui-egui/src/app/control.rs`
- `crates/ui-egui/src/app/files.rs`
- `crates/ui-egui/src/app/frame.rs`
- `crates/ui-egui/src/app/input.rs`
- `crates/ui-egui/src/app/keys.rs`
- `crates/ui-egui/src/app/settings.rs`
- `crates/ui-egui/src/app/window.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/bars.rs`
- `crates/ui-egui/src/canvas/cache.rs`
- `crates/ui-egui/src/canvas/crop.rs`
- `crates/ui-egui/src/canvas/image_pick.rs`
- `crates/ui-egui/src/canvas/organize.rs`
- `crates/ui-egui/src/canvas/page_menu.rs`
- `crates/ui-egui/src/canvas/page_overlays.rs`
- `crates/ui-egui/src/canvas/page_parts.rs`
- `crates/ui-egui/src/canvas/page_select.rs`
- `crates/ui-egui/src/canvas/page_tools.rs`
- `crates/ui-egui/src/canvas/pictures.rs`
- `crates/ui-egui/src/canvas/presenter.rs`
- `crates/ui-egui/src/canvas/rulers.rs`
- `crates/ui-egui/src/canvas/selection.rs`
- `crates/ui-egui/src/canvas/signature_drag.rs`
- `crates/ui-egui/src/canvas/tests.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/cards.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/chrome/doc_tabs.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/chrome/status_bar.rs`
- `crates/ui-egui/src/chrome/view_rail.rs`
- `crates/ui-egui/src/colour_picker.rs`
- `crates/ui-egui/src/commands.rs`
- `crates/ui-egui/src/commands/catalog.rs`
- `crates/ui-egui/src/control.rs`
- `crates/ui-egui/src/control/host.rs`
- `crates/ui-egui/src/control/requests.rs`
- `crates/ui-egui/src/dialogs/attachment_description.rs`
- `crates/ui-egui/src/dialogs/bates_files_ui.rs`
- `crates/ui-egui/src/dialogs/bookmark_styles_ui.rs`
- `crates/ui-egui/src/dialogs/comment_props.rs`
- `crates/ui-egui/src/dialogs/convert_colours_ui.rs`
- `crates/ui-egui/src/dialogs/duplicate_field.rs`
- `crates/ui-egui/src/dialogs/hairlines_ui.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/page_props.rs`
- `crates/ui-egui/src/dialogs/pageboxes.rs`
- `crates/ui-egui/src/dialogs/pin_tools.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/dialogs/printer_marks_ui.rs`
- `crates/ui-egui/src/dialogs/properties.rs`
- `crates/ui-egui/src/dialogs/protect.rs`
- `crates/ui-egui/src/dialogs/rename_ui.rs`
- `crates/ui-egui/src/dialogs/standards_ui.rs`
- `crates/ui-egui/src/dialogs/summarize.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/fonts.rs`
- `crates/ui-egui/src/home.rs`
- `crates/ui-egui/src/home/folders_ui.rs`
- `crates/ui-egui/src/hotbar.rs`
- `crates/ui-egui/src/icons.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/menus.rs`
- `crates/ui-egui/src/menus/tab_context.rs`
- `crates/ui-egui/src/notices.rs`
- `crates/ui-egui/src/panels.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/panels/attachments.rs`
- `crates/ui-egui/src/panels/bookmarks.rs`
- `crates/ui-egui/src/panels/comments_panel.rs`
- `crates/ui-egui/src/panels/edit.rs`
- `crates/ui-egui/src/panels/fields.rs`
- `crates/ui-egui/src/panels/format_text_ui.rs`
- `crates/ui-egui/src/panels/layers.rs`
- `crates/ui-egui/src/panels/organize_panel.rs`
- `crates/ui-egui/src/panels/pages.rs`
- `crates/ui-egui/src/panels/right.rs`
- `crates/ui-egui/src/panels/search_ui.rs`
- `crates/ui-egui/src/panels/side_panels.rs`
- `crates/ui-egui/src/panels/tools.rs`
- `crates/ui-egui/src/panes.rs`
- `crates/ui-egui/src/tab_group.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/calc_order_ui.rs`
- `crates/ui-egui/src/tools/camera_ui.rs`
- `crates/ui-egui/src/tools/comments/colours.rs`
- `crates/ui-egui/src/tools/comments/menu.rs`
- `crates/ui-egui/src/tools/comments/overlay.rs`
- `crates/ui-egui/src/tools/comments/popups.rs`
- `crates/ui-egui/src/tools/comments/tests.rs`
- `crates/ui-egui/src/tools/comments/tool.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_tool.rs`
- `crates/ui-egui/src/tools/edit_text_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui/background.rs`
- `crates/ui-egui/src/tools/edit_text_ui/draft.rs`
- `crates/ui-egui/src/tools/edit_text_ui/image.rs`
- `crates/ui-egui/src/tools/edit_text_ui/layout.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/fill_sign.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/fill_sign/type_box.rs`
- `crates/ui-egui/src/tools/forms_ui.rs`
- `crates/ui-egui/src/tools/forms_ui/calendar.rs`
- `crates/ui-egui/src/tools/forms_ui/choice_list.rs`
- `crates/ui-egui/src/tools/forms_ui/editor.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/object_ui.rs`
- `crates/ui-egui/src/tools/prepare/dialog.rs`
- `crates/ui-egui/src/tools/prepare/properties.rs`
- `crates/ui-egui/src/tools/prepare/tabs.rs`
- `crates/ui-egui/src/tools/prepare/tool.rs`
- `crates/ui-egui/src/tools/redact_ui/dialogs.rs`
- `crates/ui-egui/src/tools/redact_ui/tool.rs`
- `crates/ui-egui/src/tools/sign_ui/cert_viewer.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/sign_ui/panel.rs`
- `crates/ui-egui/src/tools/sign_ui/tool.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/tools/tags_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/actions_ui.rs`
- `crates/ui-egui/src/workflows/combine_grid.rs`
- `crates/ui-egui/src/workflows/combine_grid/card.rs`
- `crates/ui-egui/src/workflows/combine_grid/source.rs`
- `crates/ui-egui/src/workflows/combine_grid/tests.rs`
- `crates/ui-egui/src/workflows/combine_ui/table.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/create_ui.rs`
- `crates/ui-egui/src/workflows/export_ui.rs`
- `crates/ui-egui/src/workflows/files.rs`
- `crates/ui-egui/src/workflows/js_dialogs.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify/panes.rs`
- `crates/ui-egui/src/workflows/ocr_verify/screen.rs`
- `crates/ui-egui/src/workflows/ocr_verify/source.rs`
- `crates/ui-egui/src/workflows/optimize_ui.rs`
- `crates/ui-egui/src/workflows/print_ui/body.rs`
- `crates/ui-egui/src/workflows/print_ui/dialog.rs`
- `crates/ui-egui/src/workflows/print_ui/sheet.rs`
- `crates/ui-egui/tests/it/combine_grid.rs`
- `crates/ui-egui/tests/it/commands.rs`
- `crates/ui-egui/tests/it/control.rs`
- `crates/ui-egui/tests/it/editing.rs`
- `crates/ui-egui/tests/it/forms.rs`
- `crates/ui-egui/tests/it/javascript.rs`
- `crates/ui-egui/tests/it/prepare.rs`
- `crates/ui-egui/tests/it/split_view.rs`
- `crates/ui-egui/tests/it/split_view_render.rs`
- `crates/ui-egui/tests/it/support/mod.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/it/view.rs`
- `crates/ui-egui/tests/it/xfa.rs`
- `crates/ui-egui/tests/page_shadows.rs`
- `crates/ui-egui/tests/perf.rs`
- `crates/ui-egui/tests/play.rs`

</details>

### `craft-ui-panels`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：面板与停靠（sections、docking、rails），27 个文件。
- **被依赖**：工作区 无；框架内 craft-ui, craft-ui-canvas, craft-ui-patterns, craft-ui-shell
- **HaloPDF 直接使用的符号**（27 个文件，按次数）：`ui::sections::DialogRole`×11；`ui::sections::FooterButton`×9；`ui::sections::Section`×7；`ui::sections::Panel`×4；`ui::docking::DockSizes`×2；`ui::sections::HeaderStrength`×2；`ui::docking::PanelKey`×2；`ui::docking::PanelSpec`×2；`ui::docking::DockWords`×1；`ui::docking::DockGrid`×1；`ui::rails::DrawerGroup`×1；`ui::rails::DrawerKind`×1；`ui::rails::LastUsed`×1；`ui::rails::RailTool`×1；另有 15 项
<details><summary>使用的文件（27）</summary>

- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/pin_tools.rs`
- `crates/ui-egui/src/dialogs/signature.rs`
- `crates/ui-egui/src/dialogs/standards_ui.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/editing/save.rs`
- `crates/ui-egui/src/home.rs`
- `crates/ui-egui/src/hotbar.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/panels/edit.rs`
- `crates/ui-egui/src/panels/format_text_ui.rs`
- `crates/ui-egui/src/panels/side_panels.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/sign_ui/cert_viewer.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/js_dialogs.rs`
- `crates/ui-egui/src/workflows/ocr_verify/screen.rs`
- `crates/ui-egui/src/workflows/print_ui/body.rs`
- `crates/ui-egui/tests/it/control.rs`
- `crates/ui-egui/tests/it/layer_actions.rs`

</details>

### `craft-ui-patterns`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：对话框模式（form_dialogs 等），58 个文件使用，form_dialogs 最多。
- **被依赖**：工作区 无；框架内 craft-ui
- **HaloPDF 直接使用的符号**（58 个文件，按次数）：`ui::patterns::form_dialogs`×198；`ui::patterns::preferences`×12；`ui::patterns::panels`×2；`ui::patterns::dock`×1
<details><summary>使用的文件（58）</summary>

- `crates/ui-egui/examples/properties_scenarios.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/control.rs`
- `crates/ui-egui/src/app/files.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/commands.rs`
- `crates/ui-egui/src/credits_data.rs`
- `crates/ui-egui/src/dialogs/about.rs`
- `crates/ui-egui/src/dialogs/attachment_description.rs`
- `crates/ui-egui/src/dialogs/bates_files_ui.rs`
- `crates/ui-egui/src/dialogs/bookmark_styles_ui.rs`
- `crates/ui-egui/src/dialogs/comment_props.rs`
- `crates/ui-egui/src/dialogs/convert_colours_ui.rs`
- `crates/ui-egui/src/dialogs/duplicate_field.rs`
- `crates/ui-egui/src/dialogs/hairlines_ui.rs`
- `crates/ui-egui/src/dialogs/host.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/page_props.rs`
- `crates/ui-egui/src/dialogs/pageboxes.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/dialogs/printer_marks_ui.rs`
- `crates/ui-egui/src/dialogs/properties.rs`
- `crates/ui-egui/src/dialogs/protect.rs`
- `crates/ui-egui/src/dialogs/rename_ui.rs`
- `crates/ui-egui/src/dialogs/standards_ui.rs`
- `crates/ui-egui/src/dialogs/summarize.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/panels/side_panels.rs`
- `crates/ui-egui/src/properties_session.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/prepare/dialog.rs`
- `crates/ui-egui/src/tools/redact_ui/dialogs.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/actions_ui.rs`
- `crates/ui-egui/src/workflows/combine_ui/files.rs`
- `crates/ui-egui/src/workflows/combine_ui/session.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/create_ui.rs`
- `crates/ui-egui/src/workflows/export_ui.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify/panes.rs`
- `crates/ui-egui/src/workflows/optimize_ui.rs`
- `crates/ui-egui/src/workflows/print_ui/body.rs`
- `crates/ui-egui/src/workflows/print_ui/dialog.rs`
- `crates/ui-egui/src/workflows/print_ui/sheet.rs`
- `crates/ui-egui/src/workflows/scan_clean_ui.rs`
- `crates/ui-egui/tests/it/comments.rs`
- `crates/ui-egui/tests/it/marks.rs`
- `crates/ui-egui/tests/it/ocr.rs`
- `crates/ui-egui/tests/it/scan_clean.rs`
- `crates/ui-egui/tests/it/view.rs`
- `crates/ui-egui/tests/it/viewer.rs`

</details>

### `craft-ui-shell`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：应用外壳（embed、ScreenMode、RecentView），22 个文件。
- **被依赖**：工作区 无；框架内 craft-ui
- **HaloPDF 直接使用的符号**（22 个文件，按次数）：`ui::shell::embed`×19；`ui::shell::ScreenMode`×5；`ui::shell::RecentView`×2；`ui::shell::RecentSort`×2；`ui::shell::PINNED_FILES_SHOWN`×1；`ui::shell::RecentFile`×1；`ui::shell::StartAction`×1；`ui::shell::StartLink`×1；`ui::shell::StartPlace`×1；`ui::shell::StartScreen`×1；`ui::shell::AppShell`×1；`ui::shell::Slot`×1；`ui::shell::SlotSize`×1；`ui::shell::TitleBar`×1；另有 3 项
<details><summary>使用的文件（22）</summary>

- `apps/halopdf/src/main.rs`
- `apps/halopdf/src/tests.rs`
- `crates/ui-egui/examples/shot.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/frame.rs`
- `crates/ui-egui/src/app/window.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/commands/catalog.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/frame_guard.rs`
- `crates/ui-egui/src/home.rs`
- `crates/ui-egui/src/home/folders_ui.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify.rs`
- `crates/ui-egui/tests/it/commands.rs`
- `crates/ui-egui/tests/it/folders.rs`
- `crates/ui-egui/tests/it/support/mod.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/page_shadows.rs`
- `crates/ui-egui/tests/perf.rs`
- `crates/ui-egui/tests/play.rs`

</details>

### `craft-ui-widgets`

- **组**：D 界面框架　**去向**：MERGE → crates/ui-kit
- **理由**：基础组件（Button、Text、List、Table 等），经 craft_ui 被 86 个文件使用。
- **被依赖**：工作区 无；框架内 craft-ui, craft-ui-panels
- **HaloPDF 直接使用的符号**（86 个文件，按次数）：`ui::display::Text`×47；`ui::buttons::Button`×36；`ui::text::TextField`×27；`ui::list::ListRow`×27；`ui::display::Shade`×25；`ui::list::List`×24；`ui::layout_components::Stack`×22；`ui::layout_components::Row`×22；`ui::buttons::IconButton`×21；`ui::menu::Menu`×18；`ui::form::Field`×18；`ui::notices::Notice`×17；`ui::choice::Checkbox`×15；`ui::pickers::Select`×12；另有 97 项
<details><summary>使用的文件（86）</summary>

- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/control.rs`
- `crates/ui-egui/src/canvas.rs`
- `crates/ui-egui/src/canvas/bars.rs`
- `crates/ui-egui/src/canvas/organize.rs`
- `crates/ui-egui/src/canvas/page_menu.rs`
- `crates/ui-egui/src/canvas/selection.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/cards.rs`
- `crates/ui-egui/src/chrome.rs`
- `crates/ui-egui/src/chrome/doc_tabs.rs`
- `crates/ui-egui/src/chrome/ribbon.rs`
- `crates/ui-egui/src/chrome/status_bar.rs`
- `crates/ui-egui/src/chrome/view_rail.rs`
- `crates/ui-egui/src/dialogs/bates_files_ui.rs`
- `crates/ui-egui/src/dialogs/comment_props.rs`
- `crates/ui-egui/src/dialogs/marks_ui.rs`
- `crates/ui-egui/src/dialogs/merge_dialog.rs`
- `crates/ui-egui/src/dialogs/page_dialogs.rs`
- `crates/ui-egui/src/dialogs/pageboxes.rs`
- `crates/ui-egui/src/dialogs/pin_tools.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/dialogs/printer_marks_ui.rs`
- `crates/ui-egui/src/dialogs/properties.rs`
- `crates/ui-egui/src/dialogs/protect.rs`
- `crates/ui-egui/src/dialogs/rename_ui.rs`
- `crates/ui-egui/src/dialogs/standards_ui.rs`
- `crates/ui-egui/src/dialogs/word_count_ui.rs`
- `crates/ui-egui/src/home.rs`
- `crates/ui-egui/src/hotbar.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/notices.rs`
- `crates/ui-egui/src/panels.rs`
- `crates/ui-egui/src/panels/all_tools_ui.rs`
- `crates/ui-egui/src/panels/attachments.rs`
- `crates/ui-egui/src/panels/bookmarks.rs`
- `crates/ui-egui/src/panels/comments_panel.rs`
- `crates/ui-egui/src/panels/edit.rs`
- `crates/ui-egui/src/panels/fields.rs`
- `crates/ui-egui/src/panels/layers.rs`
- `crates/ui-egui/src/panels/organize_panel.rs`
- `crates/ui-egui/src/panels/pages.rs`
- `crates/ui-egui/src/panels/right.rs`
- `crates/ui-egui/src/panels/search_ui.rs`
- `crates/ui-egui/src/panels/side_panels.rs`
- `crates/ui-egui/src/panels/tools.rs`
- `crates/ui-egui/src/tab_group.rs`
- `crates/ui-egui/src/tools/bulk_fields.rs`
- `crates/ui-egui/src/tools/calc_order_ui.rs`
- `crates/ui-egui/src/tools/camera_ui.rs`
- `crates/ui-egui/src/tools/comments/colours.rs`
- `crates/ui-egui/src/tools/comments/menu.rs`
- `crates/ui-egui/src/tools/content_ui.rs`
- `crates/ui-egui/src/tools/edit_text_ui/image.rs`
- `crates/ui-egui/src/tools/field_table_ui.rs`
- `crates/ui-egui/src/tools/fill_sign.rs`
- `crates/ui-egui/src/tools/fill_sign/scan.rs`
- `crates/ui-egui/src/tools/forms_ui/calendar.rs`
- `crates/ui-egui/src/tools/forms_ui/choice_list.rs`
- `crates/ui-egui/src/tools/link_ui.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/prepare/properties.rs`
- `crates/ui-egui/src/tools/prepare/tabs.rs`
- `crates/ui-egui/src/tools/redact_ui/dialogs.rs`
- `crates/ui-egui/src/tools/sign_ui/cert_viewer.rs`
- `crates/ui-egui/src/tools/sign_ui/dialog.rs`
- `crates/ui-egui/src/tools/sign_ui/panel.rs`
- `crates/ui-egui/src/tools/stamps_ui.rs`
- `crates/ui-egui/src/tools/tags_ui.rs`
- `crates/ui-egui/src/workflows/a11y_ui.rs`
- `crates/ui-egui/src/workflows/actions_ui.rs`
- `crates/ui-egui/src/workflows/combine_grid.rs`
- `crates/ui-egui/src/workflows/combine_grid/card.rs`
- `crates/ui-egui/src/workflows/combine_ui/table.rs`
- `crates/ui-egui/src/workflows/combine_ui/view.rs`
- `crates/ui-egui/src/workflows/compare_ui.rs`
- `crates/ui-egui/src/workflows/export_ui.rs`
- `crates/ui-egui/src/workflows/js_dialogs.rs`
- `crates/ui-egui/src/workflows/ocr_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify/panes.rs`
- `crates/ui-egui/src/workflows/ocr_verify/screen.rs`
- `crates/ui-egui/src/workflows/ocr_verify/source.rs`
- `crates/ui-egui/src/workflows/optimize_ui.rs`
- `crates/ui-egui/src/workflows/print_ui/body.rs`
- `crates/ui-egui/src/workflows/scan_clean_ui.rs`
- `crates/ui-egui/tests/it/combine_grid.rs`

</details>

### `craft-window`

- **组**：D 界面框架　**去向**：MERGE → crates/platform
- **理由**：窗口策略（TitleBarPref、Os、Frame 等），18 个文件使用。
- **注意**：计划 W4 表把 window 归到 platform。
- **被依赖**：工作区 无；框架内 craft, craft-color-ui, craft-menu, craft-ui-contract, craft-ui-shell
- **HaloPDF 直接使用的符号**（18 个文件，按次数）：`policy::TitleBarPref`×10；`system::NoWindows`×9；`policy::Os`×3；`system::WindowSystem`×3；`policy::Frame`×3；`policy::self`×2；`policy::Backend`×2；`system::SystemWindows`×2；`policy::Decision`×2；`policy::Desktop`×1；`policy::Runtime`×1；`policy::WindowKind`×1；`system::FakeSystem`×1；`Prefix`×1；另有 3 项
<details><summary>使用的文件（18）</summary>

- `apps/halopdf/src/desktop_monitors.rs`
- `apps/halopdf/src/main.rs`
- `apps/halopdf/src/tests.rs`
- `crates/ui-egui/examples/shot.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/app/control.rs`
- `crates/ui-egui/src/app/prefs.rs`
- `crates/ui-egui/src/app/settings.rs`
- `crates/ui-egui/src/app/window.rs`
- `crates/ui-egui/src/chrome/doc_tabs.rs`
- `crates/ui-egui/src/dialogs/preferences.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/tests/it/print.rs`
- `crates/ui-egui/tests/it/support/mod.rs`
- `crates/ui-egui/tests/it/ui.rs`
- `crates/ui-egui/tests/page_shadows.rs`
- `crates/ui-egui/tests/perf.rs`
- `crates/ui-egui/tests/play.rs`

</details>

## 分组 小 crate

### `craft-atomic`

- **组**：小 crate　**去向**：MERGE → crates/platform
- **理由**：原子写文件（atomic_write），8 个文件使用。
- **官方候选库**：tempfile 3.27.0 · MIT OR Apache-2.0
- **被依赖**：工作区 无；框架内 craft, craft-control, craft-dialogs, craft-flags, craft-font-store, craft-platform, craft-settings, craft-theme-store, craft-window
- **HaloPDF 直接使用的符号**（8 个文件，按次数）：`atomic_write`×12
<details><summary>使用的文件（8）</summary>

- `apps/halopdf-cli/src/batch.rs`
- `apps/halopdf-cli/src/commands.rs`
- `crates/automation/src/paths.rs`
- `crates/ui-egui/src/canvas/zoom_snap.rs`
- `crates/ui-egui/src/platform/macos_association.rs`
- `crates/ui-egui/src/tools/measure_ui.rs`
- `crates/ui-egui/src/tools/sign_ui.rs`
- `crates/ui-egui/src/workflows/ocr_verify.rs`

</details>

### `craft`

- **组**：小 crate　**去向**：DELETE
- **理由**：框架门面，281 个文件里有 2206 处 `craft::<模块>::` 路径；计划 W4 删除门面，用脚本改成直接的 crate 路径。
- **注意**：删除时间点：W4 完成之后。
- **被依赖**：工作区 halopdf, halopdf-automation, halopdf-cli, halopdf-ui-egui；框架内 无
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-docpath`

- **组**：小 crate　**去向**：MERGE → crates/platform
- **理由**：路径安全检查（safe_file_name、resolve_absolute 等），engine 的 GoToR 目标检查使用。
- **被依赖**：工作区 halopdf-engine；框架内 craft, craft-browse, craft-platform
- **HaloPDF 直接使用的符号**（10 个文件，按次数）：`names::safe_file_name`×3；`Refused::Invalid`×3；`names::CopyNumbering`×2；`names::safe_file_stem`×2；`names::unique_file_name`×2；`names::natural_cmp`×2；`resolve_absolute`×2；`names::is_plain_file_name`×1；`Refused`×1；`Refused::Url`×1；`resolve`×1
<details><summary>使用的文件（10）</summary>

- `crates/engine/src/links.rs`
- `crates/engine/src/links/tests.rs`
- `crates/ui-egui/src/app/files.rs`
- `crates/ui-egui/src/app/links.rs`
- `crates/ui-egui/src/tools/sign_ui.rs`
- `crates/ui-egui/src/workflows/actions_ui.rs`
- `crates/ui-egui/src/workflows/combine_ui/parts.rs`
- `crates/ui-egui/src/workflows/combine_ui/session.rs`
- `crates/ui-egui/src/workflows/create_multiple_ui.rs`
- `crates/ui-egui/src/workflows/files.rs`

</details>

### `craft-font-catalog`

- **组**：小 crate　**去向**：MERGE → crates/fonts
- **理由**：已安装字体目录（Catalog、font_dirs），engine 使用。
- **官方候选库**：fontdb 0.24.0 · MIT
- **注意**：字体归 A1 管理。
- **被依赖**：工作区 halopdf-engine；框架内 craft, craft-font-manager, craft-font-store, craft-ui-contract
- **HaloPDF 直接使用的符号**（3 个文件，按次数）：`Catalog`×2；`Catalog::of_files`×2；`font_dirs`×1；`FontEnv::from_process`×1
<details><summary>使用的文件（3）</summary>

- `crates/engine/src/text_fonts.rs`
- `crates/ui-egui/src/panels/format_text_ui.rs`
- `crates/ui-egui/src/workflows/files.rs`

</details>

### `craft-font-store`

- **组**：小 crate　**去向**：DELETE
- **理由**：没有 HaloPDF 直接引用，只被 font-manager 依赖。
- **注意**：字体由 A1 管理后不再需要。
- **被依赖**：工作区 无；框架内 craft-font-manager
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-fonts-build`

- **组**：小 crate　**去向**：MERGE → crates/fonts
- **理由**：craft-fonts 清单解析（parse_manifest、EmbeddedFace），crates/fonts 使用。
- **被依赖**：工作区 halopdf-fonts；框架内 craft-font-manager, craft-ui-contract
- **HaloPDF 直接使用的符号**（2 个文件，按次数）：`parse_manifest`×1；`EmbeddedFace`×1
<details><summary>使用的文件（2）</summary>

- `crates/fonts/build.rs`
- `crates/fonts/src/craft.rs`

</details>

### `craft-media-testkit`

- **组**：小 crate　**去向**：DELETE
- **理由**：不在解析后的依赖图中。引用只在 image-codecs 与 cfb 的测试中（5 个文件），HaloPDF 没有引用。
- **注意**：image-codecs 替换为官方库后，其测试也随之删除。
- **依赖图**：不在解析后的依赖图中（`cargo metadata --offline` 没有它），没有工作区成员或框架 crate 实际依赖它；只有 vendor 内的 optional 声明。
- **被依赖**：工作区 无；框架内 无
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-quit`

- **组**：小 crate　**去向**：MERGE → crates/platform
- **理由**：退出流程（on_menu_event、CloseGuard、QUIT_MENU_ID），7 个文件使用。
- **注意**：计划 W4 表：quit 归 platform。
- **被依赖**：工作区 halopdf-ui-egui；框架内 craft, craft-menu, craft-ui-contract, craft-ui-panels
- **HaloPDF 直接使用的符号**（7 个文件，按次数）：`on_menu_event`×2；`QUIT_MENU_ID`×2；`CloseScope`×2；`CloseGuard`×2；`web::hold_leave`×1；`CloseScope::Close`×1；`CloseAnswer`×1；`GuardStep`×1
<details><summary>使用的文件（7）</summary>

- `apps/halopdf/src/apple_events.rs`
- `crates/ui-egui/src/app.rs`
- `crates/ui-egui/src/editing/close.rs`
- `crates/ui-egui/src/lib.rs`
- `crates/ui-egui/src/panes.rs`
- `crates/ui-egui/src/tab_group.rs`
- `crates/ui-egui/tests/it/ui.rs`

</details>

### `craft-testkit`

- **组**：小 crate　**去向**：DELETE
- **理由**：不在解析后的依赖图中。源码引用只在框架自己的测试与 media-testkit 中（7 个文件），HaloPDF 没有引用。
- **依赖图**：不在解析后的依赖图中（`cargo metadata --offline` 没有它），没有工作区成员或框架 crate 实际依赖它；只有 vendor 内的 optional 声明。
- **被依赖**：工作区 无；框架内 无
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-tracked`

- **组**：小 crate　**去向**：MERGE → crates/ui-kit
- **理由**：变更跟踪，没有 HaloPDF 直接引用，被 behavior、keymap、theme、ui-contract 依赖。
- **注意**：计划 W4 表：归 ui-kit。
- **被依赖**：工作区 无；框架内 craft-behavior, craft-keymap, craft-theme, craft-ui-contract
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-ui`

- **组**：小 crate　**去向**：DELETE
- **理由**：界面门面，只再导出各 ui-* crate。HaloPDF 经 `craft_ui::` 与 `craft::ui::` 引用，按再导出归到实际 crate 后约 200 个文件；由 W4 改成直接路径后删除。
- **被依赖**：工作区 halopdf-ui-egui；框架内 craft, craft-automation, craft-browse, craft-color-ui, craft-dialogs, craft-draw, craft-font-manager, craft-imaging, craft-menu, craft-pages, craft-print, craft-review, craft-text, craft-theme-store, craft-update
- **HaloPDF 直接使用的符号**（1 个文件，按次数）：`(module path)`×1
<details><summary>使用的文件（1）</summary>

- `crates/ui-egui/src/panels/pages.rs`

</details>

### `craft-ui-macros`

- **组**：小 crate　**去向**：MERGE → crates/ui-macros
- **理由**：过程宏（CommandSet、Component、Props 等）；HaloPDF 的 ui-egui 有 27 处 derive 使用。
- **注意**：过程宏必须是独立 crate（计划 W4），整体搬入。
- **被依赖**：工作区 无；框架内 craft-behavior, craft-keymap, craft-theme, craft-ui-canvas, craft-ui-contract, craft-ui-panels, craft-ui-patterns, craft-ui-shell, craft-ui-widgets
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-ui-test-kit`

- **组**：小 crate　**去向**：DELETE
- **理由**：不在解析后的依赖图中。81 处引用全部在框架内 ui-* 的测试里，HaloPDF 没有引用。
- **依赖图**：不在解析后的依赖图中（`cargo metadata --offline` 没有它），没有工作区成员或框架 crate 实际依赖它；只有 vendor 内的 optional 声明。
- **被依赖**：工作区 无；框架内 无
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-web-api`

- **组**：小 crate　**去向**：DELETE
- **理由**：不在解析后的依赖图中。只被 craft 门面的 web-api 功能和它自己的测试引用，HaloPDF 没有引用。
- **依赖图**：不在解析后的依赖图中（`cargo metadata --offline` 没有它），没有工作区成员或框架 crate 实际依赖它；只有 vendor 内的 optional 声明。
- **被依赖**：工作区 无；框架内 无
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-web-host`

- **组**：小 crate　**去向**：DELETE
- **理由**：没有引用，只被 craft 门面依赖。
- **被依赖**：工作区 无；框架内 craft
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

### `craft-win32`

- **组**：小 crate　**去向**：MERGE → crates/platform
- **理由**：Windows 窗口接口，只被 window 依赖；HaloPDF 没有直接引用。
- **注意**：cfg(windows) 本机不编译，保留并列出，未验证。
- **被依赖**：工作区 无；框架内 craft-window
- **HaloPDF 直接使用的符号**：无直接引用（只经框架内其他 crate 或门面使用，或完全未用）。

## 分组 其他（不在计划分组内）

### `craft-xfdf`

- **组**：其他（不在计划分组内）　**去向**：MERGE → crates/xfdf
- **理由**：XFDF 读写（read_fields、grammar 等），3 个文件使用。crates/xfdf 已存在，同名的 HaloPDF 自有 crate 直接依赖它。
- **注意**：XFDF 命名空间存储在用户文件中，不能改名（AGENTS 规则 11）。
- **被依赖**：工作区 halopdf-xfdf；框架内 无
- **HaloPDF 直接使用的符号**（3 个文件，按次数）：`grammar::SUBTYPES`×2；`grammar::is_xfdf_comments`×1；`read_fields`×1；`Error::UnknownFormat`×1；`Error::Malformed`×1；`grammar::AnnotFormat`×1；`grammar::BorderStyle`×1；`grammar::CaretSymbol`×1；`grammar::format_flags`×1；`grammar::format_pairs`×1；`grammar::pairs`×1；`grammar::parse_flags`×1；`grammar::parse_format_attrs`×1；`grammar::rich_plain`×1；另有 5 项
<details><summary>使用的文件（3）</summary>

- `crates/xfdf/src/fdf.rs`
- `crates/xfdf/src/lib.rs`
- `crates/xfdf/src/xfdf.rs`

</details>

## F3 跳过（正在删除，本次不清点）

- `craft-automation`（`automation`）：F3 删除中（MCP、自动化接口）。
- `craft-control`（`control`）：F3 删除中（命令行控制代理）。
- `craft-flags`（`flags`）：F3 删除中（功能开关）。
- `craft-jsonrpc`（`jsonrpc`）：F3 删除中（MCP 与 JSON-RPC）。
- `craft-mcp-server`（`mcp-server`）：F3 删除中（MCP）。
- `craft-prc`（`prc`）：F3 删除中（3D 模型）。HaloPDF 的 prc-render 与 automation 在引用。
- `craft-update`（`update`）：F3 删除中（自动更新）。
- `craft-xfa`（`xfa`）：F1 已删除 XFA 功能，目录仍在；F3 删除中。

## 注意事项：编译器看不见的用途

- **inventory 注册**：`ui-contract` 的命令集由 `inventory::submit!` 注册（`#[derive(CommandSet)]` 经 `vendor/craft-libs/crates/ui-macros/src/command_set.rs` 生成 `__register_command_set!`），运行时用 `inventory::iter` 收集（`vendor/craft-libs/crates/ui-contract/src/runtime/commands/registry.rs`）。HaloPDF 有 2 处 `derive(CommandSet)`：`crates/ui-egui/src/workflows/ocr_verify/screen.rs`、`crates/ui-egui/src/workflows/combine_grid/card.rs`。删除 ui-contract 或 ui-macros 前要确认这两处和命令集收集仍然工作。
- **派生宏**：HaloPDF 的 `crates/ui-egui` 有 27 处派生（`Component`、`ComponentStyle`、`Props`、`PlainData`、`CommandSet`，分布在 12 个文件），由 `ui-macros` 提供。派生展开出的依赖不在源码正则结果里。
- **字符串名**：退出菜单 ID `QUIT_MENU_ID`（`apps/halopdf/src/apple_events.rs`、`crates/ui-egui/tests/it/ui.rs`）；菜单与快捷键的命令名（menu、keymap）；界面翻译用英文原文做键（AGENTS 规则 8）；主题令牌名、设置键、craft-fonts 清单里的名字。这些没有逐个枚举，W1 删除前要按字符串搜索，而不只是搜 crate 名。
- **门面 features**：HaloPDF 的 `crates/ui-egui`、`apps/halopdf`、`apps/halopdf-cli` 通过 `craft` 门面打开了多组 features（如 `ui-testing`、`zip`、`dialogs`、`pages`、`print`）。依赖图是在这些 features 下解析的；没有打开的 feature 对应的 crate 不会出现在依赖图中。

## 未能确定

1. **平台条件编译**：本机是 macOS，`cfg(windows)` 与 `cfg(target_os = "linux")` 的代码不参与编译，没有验证。已用到的 crate 中，这类行数较多的有：`craft-print`（37 处）、`craft-platform`（33）、`craft-window`（13）、`craft-atomic`（14）。`craft-win32` 全部是 Windows 代码，没有 HaloPDF 直接引用。
2. **字符串名与宏展开**：上面“注意事项”列出的只是抽样，没有完整枚举；它们只能在删除前用搜索确认。
3. **计数的性质**：文件数与符号次数来自源码的文本匹配（正则展开 `use` 的花括号，`craft_ui::` 按再导出归属），不是编译器结果。没有发现 `use craft_*::*` 形式的通配导入。
4. **依赖图范围**：依赖者来自 `cargo metadata --offline` 的解析结果，只包括当前 features 下实际进入图的 crate。五个目录（`testkit`、`media-testkit`、`ui-test-kit`、`web-api`，以及 F3 跳过的 `xfa`）不在图中，但它们的 Cargo.toml 或门面仍然声明了它们。
5. **许可证与版本**：候选库的许可证与最新版本取自 crates.io API（`cargo info` 在本机等待 Cargo 包缓存的锁，超时，改用 API；没有修改任何 Cargo 配置）。其中 `csv` 的许可证字段为 `Unlicense/MIT`，`notify` 为 `CC0-1.0`；AGENTS 规则 4 列出的许可证里没有 Unlicense 和 CC0，需要主会话确认。`miniz_oxide`、`weezl` 在 `vendor/craft-libs/Cargo.toml` 中固定为 0.8、0.1，最新版本分别为 0.9.1、0.2.1，版本不同需要在替换时核对。
6. **不在 80 个目录中的框架依赖**：`apps/halopdf/Cargo.toml` 通过 git 依赖 `craft-nightly`（同一仓库的另一个 rev，`8945bdb`），`apps/halopdf/src` 里有 3 个文件使用它。它不在 `vendor/craft-libs/crates` 下，所以没有纳入本清点；F3 要求删除 nightly，删除时需要一起处理。
7. **未做的事**：没有编译，没有运行测试，没有修改代码；候选库只列名字、许可证和版本，不做替换决定。
