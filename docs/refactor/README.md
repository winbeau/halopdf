# HaloPDF 重构计划

把 PdfCraft 分支收成一个只做 PDF 编辑的桌面应用：代码尽可能少，结构清楚，更健壮。
本目录是执行依据，全部完成后删除。

## 目标

- **保留**：查看、内容编辑、批注与测量、页面整理与创建、文档比较、普通表单、签名、涂黑、OCR、打印、导出、优化压缩、合规检查，以及这些功能的测试。扫描件里的字也要能直接改，见 15-scan-editing.md。
- **删除**：MCP、命令行、XFA 动态表单、PDF 里的 JavaScript、3D 模型、自动更新、nightly、ArtCraft Launcher 集成，以及修图、绘图、视频等无关模块。
- **第三方代码**：最终没有 `vendor/`。优先用 crates.io 官方版；通不过测试的，改写成 `crates/` 里自己的模块；只差一小块时，只自己写那一块。只参照宽松许可的代码，保留版权声明。
- **结构**：高内聚、低耦合。界面只通过 `engine` 使用后端。

## 现状（2026-12-21）

| 项目 | 数值 |
|---|---|
| Rust 代码 | 约 175 万行：自有 `crates/` 57 万，`vendor/` 116 万 |
| 起点 | 旧仓库 269 万行；没有编译到的 90 多万行已在导入时去掉 |
| 测试基线 | 9324 通过，323 失败，34 忽略（[data/baseline.json](data/baseline.json)） |
| 平台 | 只有 macOS 能在本机验证 |

完成后预计约 100 万行，其中测试约 40 万行。这是按可达性分析估的，不是承诺。

## 文档

| 文件 | 内容 |
|---|---|
| [01-rules.md](01-rules.md) | subagent 必须遵守的规则、资源限制、汇报格式；主会话的派发与合并步骤 |
| [02-baseline.md](02-baseline.md) | 怎么跑测试、怎么和基线比、323 个失败的原因 |
| [10-features.md](10-features.md) | 阶段 1：修好界面测试，删除不要的功能 |
| [15-scan-editing.md](15-scan-editing.md) | 扫描页文字编辑：正在旧仓库开发，对各任务的影响，怎么搬进来 |
| [20-third-party.md](20-third-party.md) | 阶段 2：lopdf、hayro、vello 等第三方库 |
| [30-framework.md](30-framework.md) | 阶段 3：craft 框架代码，去掉 `vendor/` |
| [40-structure.md](40-structure.md) | 阶段 4、5：前后端分离、拆大文件、性能、文档与收尾 |

## 任务、模型与顺序

模型按任务的难点选：判断多、出错代价大的用 `opus`；改法明确、量大的用 `sonnet`；只读清点用 `haiku`。

| 编号 | 任务 | 模型 | 依赖 | 可并行 | 状态 |
|---|---|---|---|---|---|
| F0a/b/c | 让界面测试对上改版后的界面（按测试文件分三份） | sonnet | 无 | F0 三份互相并行 | 待办 |
| F1 | 删除 XFA 与 JavaScript | opus | F0 | F2 | 待办 |
| F2 | 把 automation 测试移到 engine | sonnet | F0 | F1 | 待办 |
| F3 | 删除 MCP、命令行、3D、自动更新、nightly、Launcher | sonnet | F1、F2 | 无 | 待办 |
| P1 | 搬入扫描页文字编辑，移走 ocrs | opus | 旧仓库已提交、F3 | T1、T3 | 等待功能完成 |
| T1 | 用自己的对象层替换 lopdf | opus | F3 | T2、T3、T4 | 待办 |
| T2 | hayro 系列与 vello | opus | F3 | T1、T3、T4 | 待办 |
| T3 | linesweeper、edit-session、矢量几何 | sonnet | F3 | T1、T2、T4 | 待办 |
| T4 | egui/winit 官方版试验，只出报告 | opus | F3 | T1、T2、T3 | 待办 |
| W0 | 清点框架里每个 crate 的实际用途 | haiku | F3 | T1 至 T4 | 待办 |
| W1 | 删除框架里的死代码和关闭的功能 | sonnet | W0、T3 | 按三组并行 | 待办 |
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

这些事不阻塞阶段 1：

1. **26 个图标没有登记来源**：11 个应用图标，15 个 `assets/icons/conv-*.svg`，来自 12-06 和 12-08 的两次提交。需要知道它们是自己画的、AI 生成的，还是取自某个图标库。在此之前 `cargo xtask assets` 会报这 26 条。
2. **OCR 模型与 craft-fonts 字体**：本机没有，相关测试因此失败。需要同意后才能下载（`cargo xtask models`；字体在 storytold/craft-fonts）。
3. **远程仓库**：`https://github.com/winbeau/halopdf` 目前只是写在配置里的地址，仓库还没建，也没有推送。
4. **扫描页文字编辑**：在旧仓库独立开发，不阻塞这里的任何任务。完成并提交后告诉主会话，由 P1 搬入。
