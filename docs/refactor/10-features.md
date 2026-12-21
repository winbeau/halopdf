# 阶段 1：界面测试与功能删减

## F0 让界面测试对上现在的界面（sonnet，三份并行）

**为什么先做**：`ui-egui` 的 278 个界面测试失败，多数因为界面改版后测试还在找旧的按钮和文字。后面要大改界面代码，没有可用的测试就看不出哪里改坏了。

| 份 | 范围：`crates/ui-egui/tests/it/` 下的文件 | 失败数 |
|---|---|---|
| F0a | `editing content text_select paste_ownership pointer edit find_replace fonts`，以及共用的 `support/` | 105 |
| F0b | `ui fill_sign comments comment_pin stamps forms prepare signing` | 100 |
| F0c | 其余文件，不含 `control`、`xfa`（F1、F3 会删掉）；另查清 `ui-egui` 以外和单元测试里的 24 个失败 | 60 + 24 |

**做法**
- 逐个判断：界面有意改了，就更新测试里的名字和位置；功能真坏了，就修界面代码并在汇报里单独列出。
- 改版的意图看旧仓库提交 `3cab43c0d`、`10e8d38c3`、`e1d34ad67`（在 `/Users/winbeau/Developer/tools/pdfcraft` 里用 `git show` 只读查看）。
- 界面之后还会按 [35-office-ui.md](35-office-ui.md) 大改。找控件时尽量用命令名和角色，少用位置、图标和相邻关系，免得再改一遍。只检查旧布局本身的测试（按钮在哪、多宽）不必修，列出来交给 U 系列。
- 断言的内容要保留，只换找控件的方式。不许把断言改松来换通过。
- 每份可以改 `crates/ui-egui/src`，但只限修真问题，改动要小。`support/` 只有 F0a 能改，其他份需要新的辅助函数就写在自己的文件里。
- F0c：10 个失败由系统中文字体引起，原因见 [02-baseline.md](02-baseline.md)。先提出字体选择规则给主会话确认，再动手改。

**完成标准**：范围内的测试全部通过，或逐个说明为什么暂时不能通过。

## F1 删除 XFA 与 JavaScript（opus）

**范围**：`crates/xfa`、`crates/js`；`engine` 的 `xfa.rs`、`xfa_form.rs`、`js.rs`、`live_scripts.rs`、`edit/run.rs`、`open.rs`、`doc_state.rs`、`document.rs`、`layers.rs`、`dates.rs`、`session/`；`redact`、`create` 里用到 xfa 的地方；`ui-egui` 的 `workflows/js_ui.rs`、`script_dialog.rs`、`canvas/bars.rs`、`app.rs`、`editing.rs`。

**必须保住的行为**
1. **表单自动计算与格式化**：日期、数字、求和等内置格式由 `crates/forms/src/af*` 自己实现，不需要 JS 引擎，要继续可用。删除后 `dates.rs` 若还被它用到，保留用到的部分。
2. **文件里的自定义脚本**：不执行，也不删改，保存后原样还在。打开时告诉用户有脚本不会运行。
3. **涂黑与清理的安全**：`crates/redact/src/sanitize.rs` 清除 JavaScript 的功能保留。`crates/redact/src/lib.rs` 约 818 行调用 `halopdf_xfa::strip` 清掉 XFA 里的内容副本，不保留就会泄漏已涂黑的内容。写一个只负责"检测并移除 XFA"的小模块，放在 `forms` 或 `redact`。
4. **XFA 密码**：`doc_state.rs` 约 91、100 行保存时清空 XFA 里的密码值。删除前确认去掉后不会把密码写进文件，并加测试。
5. **打开 XFA 文件**：动态 XFA 给出清楚的"不支持"提示。同时带普通表单的混合文件，按普通表单打开。保存时不能让两份数据不一致，做法写进汇报。
6. `crates/create/src/lib.rs` 约 662 行用了 `xfa::image::bmp_with_pixel_offset`，搬到 `create`。

**完成标准**：全仓库没有 `halopdf_xfa`、`halopdf_js`、`boa`；上面六点各有测试；删除的测试只涉及 XFA 渲染和脚本执行。

## F2 把 automation 测试移到 engine（sonnet）

**范围**：读 `crates/automation`；写 `crates/engine/tests/it/`。不改 `crates/automation`。

`crates/automation/tests/it` 有 21,050 行，`automation.rs` 一个文件就有 413 个测试，很多在检验要保留的功能。删除 automation 之前先移过来。

**做法**
1. 先列一张表：每个测试检验什么，engine 或其他 crate 是否已有同样的测试，去向是"移植 / 已覆盖 / 随功能删除"。表交给主会话看过再动手写。
2. 移植时直接调用 `engine` 的接口。按功能分文件，不要再写成一个大文件。
3. MCP 协议、工具参数、目录限制、XFA、3D 的测试随功能删除。
4. 有些功能逻辑可能只写在 `crates/automation/src`（批处理、OCR 复核、文件转换等）。界面没有用到的列进汇报，不要自行搬进 engine。
5. `hostile_args.rs` 里针对损坏文件的用例要移植，这是健壮性的保障。

**完成标准**：表里每个测试都有去向；新测试全部通过；移植后的测试确实会因功能出错而失败（抽查几个，临时改坏代码验证）。

## F3 删除 MCP、命令行、3D、自动更新、nightly、Launcher（sonnet）

`apps/halopdf/src/profile_root.rs` 的 nightly 标识仍带 `ai.storyteller`，因为它必须与 `craft-nightly` 库算出的一致，随 nightly 一起删除。

**注意**：自动更新目前仍指向上游 PdfCraft 的发布页（`crates/ui-egui/src/lib.rs` 的 `update::suite::PDFCRAFT`）。在删掉之前，不要对外分发这个应用。

**删除**
- `apps/halopdf-cli`、`crates/automation`、`crates/prc-render`。
- `ui-egui`：`control.rs`、`control/`、`app/control.rs`、`agents.rs`、`agent_scope.rs`、`agent_settings.rs`、`confined_files.rs`、`platform/updates.rs`，以及首选项、帮助菜单和命令表里对应的项。
- `apps/halopdf`：`build_flavor.rs`、`main.rs`、`launch_profile.rs`、`profile_root.rs` 里相关的部分。
- `vendor/craft-libs/crates` 中只为它们存在的：`prc xfa update control automation mcp-server jsonrpc flags`，去掉前用 `cargo tree -i` 确认没有其他使用者。
- `assets/app-icon/` 里的 `halopdf-nightly*` 和 `nightly-provenance.json`（上游的狮子图标），连同来源登记。
- git 依赖 `craft-nightly`；`packaging/` 里 nightly、CLI、更新相关的脚本；`docs/mcp.md`、`docs/cli-batch.md`。
- `parity/acrobat-features.toml` 里被删功能的条目，以及"功能必须有自动化工具"的检查。

**保留并改写**
- `xtask/src/fuzz.rs`、`gates.rs` 目前靠命令行驱动，改为直接调用 `engine`。
- `confined_files.rs` 若有别处依赖的安全检查，先搬走再删。
- 用命令行参数打开文件、单实例启动、便携模式、崩溃恢复都要照常工作。

**完成标准**：全工作区检查和测试通过；`cargo xtask ci` 全部通过；能启动应用并打开、编辑、保存一个文件（由主会话在本机确认）。
