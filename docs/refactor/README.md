# HaloPDF 重构计划

把 PdfCraft 分支收成一个只做 PDF 编辑的桌面应用：代码尽可能少，结构清楚，更健壮。
本目录是执行依据，全部完成后删除。

## 目标

- **保留**：查看、内容编辑、批注与测量、页面整理与创建、文档比较、普通表单、签名、涂黑、OCR、打印、导出、优化压缩、合规检查，以及这些功能的测试。扫描件里的字也要能直接改，见 15-scan-editing.md。
- **删除**：MCP、命令行、XFA 动态表单、PDF 里的 JavaScript、3D 模型、自动更新、nightly、ArtCraft Launcher 集成，以及修图、绘图、视频等无关模块。
- **第三方代码**：最终没有 `vendor/`。优先用 crates.io 官方版；通不过测试的，改写成 `crates/` 里自己的模块；只差一小块时，只自己写那一块。只参照宽松许可的代码，保留版权声明。
- **界面**：布局、操作方式和快捷键与 Microsoft Office for Mac 几乎一致，见 35-office-ui.md。
- **结构**：高内聚、低耦合。界面只通过 `engine` 使用后端。

## 现状（2026-12-21）

| 项目 | 数值 |
|---|---|
| Rust 代码 | 约 175 万行：自有 `crates/` 57 万，`vendor/` 116 万 |
| 起点 | 旧仓库 269 万行；没有编译到的 90 多万行已在导入时去掉 |
| 测试基线 | 9345 通过，302 失败，34 忽略（[data/baseline.json](data/baseline.json)） |
| 平台 | 只有 macOS 能在本机验证 |

完成后预计约 100 万行，其中测试约 40 万行。这是按可达性分析估的，不是承诺。

## 文档

| 文件 | 内容 |
|---|---|
| [01-rules.md](01-rules.md) | subagent 必须遵守的规则、资源限制、汇报格式；主会话的派发与合并步骤 |
| [02-baseline.md](02-baseline.md) | 怎么跑测试、怎么和基线比、302 个失败的原因 |
| [10-features.md](10-features.md) | 阶段 1：修好界面测试，删除不要的功能 |
| [15-scan-editing.md](15-scan-editing.md) | 扫描页文字编辑：正在旧仓库开发，对各任务的影响，怎么搬进来 |
| [20-third-party.md](20-third-party.md) | 阶段 2：lopdf、hayro、vello 等第三方库 |
| [30-framework.md](30-framework.md) | 阶段 3：craft 框架代码，去掉 `vendor/` |
| [35-office-ui.md](35-office-ui.md) | 界面重构：对齐 Word for Mac 的规范、任务和验收 |
| [40-structure.md](40-structure.md) | 阶段 4、5：前后端分离、拆大文件、性能、文档与收尾 |

## 任务、模型与顺序

模型按任务的难点选：判断多、出错代价大的用 `opus`；改法明确、量大的用 `sonnet`；只读清点用 `haiku`。

| 编号 | 任务 | 模型 | 依赖 | 可并行 | 状态 |
|---|---|---|---|---|---|
| F0a/b/c | 让界面测试对上改版后的界面（按测试文件分三份） | sonnet | 无 | F0 三份互相并行 | 完成（`bf4af64`） |
| F1 | 删除 XFA 与 JavaScript | opus | F0 | F2 | 完成 |
| F2 | 把 automation 测试移到 engine | sonnet | F0 | F1 | 完成（`bdea189`） |
| F3 | 删除 MCP、命令行、3D、自动更新、nightly、Launcher | sonnet | F1、F2 | 无 | 待办 |
| A1 | 字体与模型由 HaloPDF 自己管理（[16-fonts-models.md](16-fonts-models.md)） | opus | F3 | U 系列 | 待办 |
| U1 | 界面主题与基础组件，先交样张给用户确认 | opus | F3 | T1 至 T4 | 待办 |
| U2 | 双色图标 | sonnet | U1 | U3、U4 | 待办 |
| U3 | 标题栏、功能区、菜单、快捷键 | opus | U1 | U2、U4 | 待办 |
| U4 | 开始窗口 | sonnet | U1 | U2、U3 | 待办 |
| U5 | 改文字的体验 | opus | U3 | U6a | 待办 |
| U6a/b/c | 对话框、首选项、状态栏、窗格、右键菜单 | sonnet | U1、U3 | U5 | 待办 |
| U7 | 界面整体验收 | opus | 全部 U | 无 | 待办 |
| P1 | 搬入扫描页文字编辑，移走 ocrs | opus | 旧仓库已提交、F3 | T1、T3，不与 U5 同时 | 等待功能完成 |
| T1 | 用自己的对象层替换 lopdf | opus | F3 | T2、T3、T4 | 待办 |
| T2 | hayro 系列与 vello | opus | F3 | T1、T3、T4 | 评估完成（t2-evaluation.md），改写等 T1 合并后做 |
| T3 | linesweeper、edit-session、矢量几何 | sonnet | F3 | T1、T2、T4 | 待办 |
| T4 | egui/winit 官方版试验，只出报告 | opus | F3 | T1、T2、T3 | 完成：继续用固定的分支（egui-official.md） |
| W0 | 清点框架里每个 crate 的实际用途 | haiku | F3 | T1 至 T4 | 完成（framework-usage.md） |
| W1 | 删除框架里的死代码和关闭的功能 | sonnet | W0、T3；W1a、W1c 还要等 U7 | 按三组并行 | 待办 |
| W2 | 文件格式库：换官方版或并入 `crates/office` | opus | W1 | W3、W4 | 待办 |
| W3 | PDF 解析与图像编解码并入 `crates/` | opus | W1、T1、T2 | W2、W4 | 待办 |
| W4 | 界面框架并入 `crates/`，删除 `craft` 门面 | opus | W1、T4 | W2、W3 | 待办 |
| S1 | 界面只经过 engine | opus | W4 | S2 | 待办 |
| S2 | 合并过小的 crate，整理 engine 内部 | opus | W3 | S1 | 待办 |
| S3 | 拆分一千行以上的文件 | sonnet | S1、S2 | 按目录并行 | 待办 |
| S4 | 性能测量与优化 | opus | S1 | S3 | 待办 |
| E1 | 文档、许可证、CI、收尾检查 | sonnet | 全部 | 无 | 待办 |

一个任务合并后，主会话把状态改成"完成（提交号）"，并在对应文档写下与计划不同的地方。

## 待用户确认

这些事不阻塞任何任务：

1. **远程仓库**：`https://github.com/winbeau/halopdf` 目前只是写在配置里的地址，仓库还没建，也没有推送。
2. **扫描页文字编辑**：在旧仓库独立开发，不阻塞这里的任何任务。完成并提交后告诉主会话，由 P1 搬入。

已确认：应用图标已换成红色页面加 "PDF" 标签的新图，来源已登记；OCR 模型与 craft-fonts 字体已下载到 `assets/models` 和 `craft-fonts`，都不进 git。
