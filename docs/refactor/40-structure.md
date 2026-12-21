# 阶段 4、5：结构、性能与收尾

## S1 界面只经过 engine（opus）

现在 `ui-egui` 约 966 处用 `engine`，另有两百多处绕过它直接用后端：

| 直接引用 | 处数 | 主要位置 |
|---|---|---|
| `render` | 205 | `canvas.rs editing.rs lib.rs shown_boxes.rs panels.rs state.rs tools/` 共 70 个文件 |
| `cos` | 21 | `tools/calc_order_ui.rs forms_ui.rs prepare.rs content_ui.rs tags_ui.rs`、`workflows/a11y_ui.rs`、`dialogs/` |
| `fonts` | 14 | `fonts.rs`、`tools/edit_text_ui/layout.rs`、`panels/format_text_ui.rs`、`workflows/files.rs` |
| `ocr` | 6 | `workflows/ocr_ui.rs` |
| `model` `content` `platform` | 6 | `tools/fill_sign.rs`、`dialogs/pageboxes.rs`、`canvas/` 等 |

- 界面需要的是数据和操作。给 `engine` 定义按用途命名的接口（页面图像、文档信息、页面框、字体列表等），不要把后端类型原样转出来了事。
- 界面里直接操作 PDF 对象（`cos`）的逻辑移到 `engine`，并给它加不依赖界面的测试。
- 页面渲染在后台线程进行，接口要保留取消和优先级，不能多一次整图复制。
- 完成后在 `xtask/src/layers.rs` 加规则：`ui-egui` 只允许依赖 `engine`、`ui-kit`、`platform`、`i18n`。

**完成标准**：`cargo xtask layers` 执行上面的规则并通过。

## S2 合并过小的 crate，整理 engine（opus）

- 候选：`geom`(382 行)、`compare`(537)、`model`(727)、`audit`(1,067)、`measure`(2,142)、`export`(2,876)。按职责并入相邻的 crate，目标是从 34 个降到 20 个左右。合并没有好处的就不合并，写明理由。
- `engine` 按功能分模块，每个功能的命令、会话状态、后台任务放在一起。`ocr.rs`(2,386 行)、`document.rs`、`edit/run.rs` 优先拆。
- `render/src/inspect` 读文档结构，与渲染无关，应离开 `render`。

## S3 拆分大文件（sonnet，按目录并行）

`ui-egui` 和 `engine` 里一千行以上的非测试文件，按职责拆开，不改行为。最大的几个：
`canvas.rs`(2,453)、`workflows/ocr_verify.rs`(2,396)、`tools/content_ui.rs`(1,933)、`editing.rs`(1,840)、`tools/edit_text_ui.rs`(1,815)、`dialogs/marks_ui.rs`(1,760)、`workflows/ocr_ui.rs`(1,627)。

- `ui-egui/src` 顶层散放着约三十个文件，归到 `canvas panels dialogs tools workflows` 下。
- 分三份：`canvas` 与顶层 / `tools` / `workflows`、`dialogs`、`panels`。
- 每次拆分单独提交，提交里只有移动。

## S4 性能（opus）

先量再改。固定一组文件（大文件、扫描件、中文、大量批注），量启动到可用、打开、翻页、保存的时间和内存峰值，与旧仓库提交 `e1d34ad67` 的 release 版对比。只优化量出来慢的地方，结果写进 `docs/performance.md`。

## 移植 scan_text（opus，等旧仓库提交后）

旧仓库有另一个会话在做扫描页文字编辑，改动在 `crates/edit/src/text/scanned.rs`、`crates/engine/src/scan_text*`、`crates/ocr/src/ppocr.rs`、`crates/ui-egui/src/tools/edit_text_ui/scan.rs` 等三十多个文件。对方提交后，导出补丁，用改名规则处理后应用到新仓库。S1 至 S3 会大幅移动这些文件，所以越早移植越好，最好在阶段 2 开始前。

## E1 收尾（sonnet）

- `docs/` 现有三十多份文档，多为上游的进度记录。只留 `architecture development releasing localization` 和用户功能说明，按现状重写；删除 `ROADMAP.md` 里的历史。
- `NOTICE`、`ATTRIBUTION`、`licenses/` 与实际依赖一致，保留 PdfCraft、craft-libs 和每个被吸收项目的版权声明。
- 新的 CI：三个平台编译，macOS 跑测试。远程仓库建好后才能启用。
- 图标来源登记完整，`cargo xtask ci` 全部通过。
- 统计最终行数，与起点对比；删除 `docs/refactor/`。
