# 阶段 2：第三方库

对每个库按同样的次序处理：

1. 换成 crates.io 官方最新版，去掉补丁，编译并跑相关测试。通过就删除本地副本。
2. 不通过，就列出每处补丁解决什么问题、对应哪个测试。能在自己的代码里绕开或补上的，仍用官方版。
3. 还不行，才把需要的部分写成自己的模块，放进 `crates/`，保留原版权声明并写进 `NOTICE`。

补丁处数是按代码里的标记统计的，只能当参考。官方版本查询于 2026-12-21。

| 库 | 本地版本 | 官方最新 | 本地行数 | 补丁标记 | 任务 |
|---|---|---|---|---|---|
| lopdf | 0.45.0 | 0.48.0 | 35,154 | 38 | T1 |
| hayro | 0.7.1 | 0.10.0 | 4,415 | 152 | T2 |
| hayro-interpret | 0.7.0 | 0.10.0 | 34,543 | 554 | T2 |
| hayro-syntax | 0.7.2 | 0.10.0 | 21,404 | 251 | T2 |
| hayro-jbig2 | 0.3.0 | 0.5.0 | 9,352 | 86 | T2 |
| hayro-cmap | 0.1.0 | 0.1.2 | 3,246 | 27 | T2 |
| hayro-postscript | 0.1.0 | 0.2.0 | 1,747 | 未统计 | T2 |
| vello_cpu | 0.0.8 | 0.5.0 | 11,731 | 20 | T2，已换官方 |
| vello_common | 0.0.8 | 0.5.0 | 15,018 | 13 | T2，已换官方 |
| linesweeper | 0.5.0 | 0.5.0 | 13,520 | 未统计 | T3 |
| edit-session | 0.1.0-alpha.2 | 1.0.0 | 348 | 0 | T3 |
| egui | 0.37 分支 | 0.38.1 | git 依赖 | 未统计 | T4 |
| winit | 0.30.13 分支 | 未查到 | git 依赖 | 未统计 | T4 |

## T1 去掉 lopdf（opus）

**范围**：`crates/render/src/structure.rs`、`inspect.rs`、`inspect/`（`annotations.rs`、`resources.rs`、`navigation.rs`、`core.rs`）及其测试；`xtask/src/demo_pdf`；`vendor/lopdf`。

项目已有自己的 PDF 对象层 `crates/cos`（实现在 `craft-pdf`），lopdf 只剩 render 在用，等于同一份文件解析两遍。改为读 `cos`，然后删除 `vendor/lopdf` 和依赖声明。

- 原代码用了 `NodeBudget`、`new_within`、`new_with_limit` 等限制，防止恶意文件耗尽内存。改写后限制不能变弱，`crates/render/tests/object_load_logging.rs` 和相关测试要继续通过。
- 加密文件、损坏的交叉引用表、对象流都要覆盖到。
- 测试里用 lopdf 造文件的地方，改用 `cos` 或 `crates/testkit`。

**完成标准**：`cargo tree -i lopdf` 查不到；打开大文件的耗时和内存不比现在差（给出数字）。

## T2 hayro 与 vello（opus，本阶段最难）

**范围**：`crates/render`，`vendor/craft-libs/vendor/hayro*`，`vendor/vello_*`，根 `Cargo.toml` 对应的 `[patch]`。

这是页面渲染的核心，补丁最多。多个 crate 的测试还把 `hayro-syntax` 当作对照解析器（`annot cos content create edit forms organize`），版本换了要一起通过。

**进展（2026-12-23）**：六个 crate 已从 `vendor/` 并进工作区，和重构计划写的“合并成一个 crate”不同，仍是六个：

| 原来 | 现在 | 层 | 为什么单独 |
|---|---|---|---|
| hayro-postscript | `crates/postscript` | L0 | 只给 cmap 用 |
| hayro-cmap | `crates/cmap` | L0 | |
| hayro-jbig2 | `crates/jbig2` | L0 | `cos` 的编解码也用它 |
| hayro-syntax | `crates/syntax` | L0 | `content` 靠它判断行内图片在哪里结束，`cos` 等的测试拿它对照 |
| hayro-interpret | `crates/interpret` | L2 | |
| hayro | `crates/raster` | L3 | `render` 经 craft-pdf 用它 |

- 根 `Cargo.toml` 里这六个的 `[patch.crates-io]` 已去掉；`cargo xtask pdf-deps` 检查官方版没有从别的依赖混进来。
- 从来没有编译过的选项（no_std、不带图片、不带内置字体等）和里面的代码删掉了；页缓存的 `transmute` 改用 `yoke`，六个 crate 里没有 `unsafe`，也没有 `allow`。
- 补丁的来历和说明在 `crates/raster/CHANGES.md`，代码注释里的补丁编号指的是它。
- 调试编译时这六个仍按优化等级 2 编译（根 `Cargo.toml` 的 `profile.dev.package`），否则测试会变慢。
- 比较两次编译的画面：把测试打开过的 PDF 存下来逐页求哈希，方法见 [t2-evaluation.md](t2-evaluation.md) 末尾。

**vello 换官方 0.5（2026-12-24）**：`vendor/vello_cpu`、`vendor/vello_common` 和根 `Cargo.toml` 里它们的 `[patch.crates-io]` 已去掉。
原来的补丁有的官方已修，有的移到 `crates/raster/src/canvas.rs`，对照表在 `crates/raster/CHANGES.md` 的 vello_cpu 一节。
0.5 比 0.0.8 差的地方也在 `canvas.rs` 里绕开：它按整行合成图层、累加图片的采样位置，所以我们把画布切成 512×512 像素的格子；
起点正好落在场景右边线上的短线会让它在裁剪时越界，所以把这样的路径挪开千分之一像素。
比较结果见 [t2-evaluation.md](t2-evaluation.md) 末尾。

**第一步只做评估，结果先交给主会话**
1. 在独立工作树里换成官方 0.10，编译，跑 `halopdf-render` 全部测试。
2. 把失败按原因归类：接口变化、官方已修、官方没有的功能或修复、行为不同。
3. 给出每类的数量，建议选哪条路：直接用官方版 / 官方版加自己的一小层 / 改写成 `crates/pdf-render`。

**第二步按选定的路实施**
- 用自己的模块时，只保留 PDF 编辑用到的功能，合并成一个 crate，不要照搬原来的六个。
- 扫描页编辑靠像素比对认字体。已搬入时，换库前后各跑一次它的画质评测。
- 渲染结果要和现在一致。用 `crates/render` 现有的比对测试，并准备一组有代表性的文件（中文、加密、透明叠加、专色、扫描件、损坏文件）逐页比较像素。

**完成标准**：`vendor/` 里没有 hayro 和 vello；渲染比对没有无法解释的差异；翻页速度不变慢。

## T3 linesweeper、edit-session、矢量几何（sonnet）

- **linesweeper**：和官方同版本，先逐文件比较差异。没有实质差异就直接用官方版。
- **edit-session**：全仓库只有两处引用。官方 1.0.0 能用就用，否则把用到的部分写进 `engine`。
- **vectorcraft-geom / vectorcraft-pathops**：git 依赖，由 `craft-svg` 的 `paths` 功能带入。先确认 HaloPDF 是否真的用到这个功能，没用到就关掉并删除，上面的 linesweeper 可能也随之不需要。用到了，再考虑 `kurbo` 等官方库。

**范围**：`vendor/craft-libs/crates/svg`、`vendor/craft-libs/vendor/linesweeper`、`vendor/edit-session` 及引用处。

## T4 egui 与 winit 官方版试验（opus，只读，不合并）

在独立工作树里去掉 egui、winit 的 `[patch]`，换成官方最新版，只求回答三个问题：

1. 编译错误有多少，分别来自哪些只有分支才有的接口？
2. 每个接口做什么用，官方版有没有替代？（重点看辅助功能、系统字体、中文输入法、窗口还原）
3. 换过去的工作量和会失去的功能。

汇报写成 `docs/refactor/egui-official.md`，由主会话决定。换不了就继续用固定提交的 git 分支，这是第三方规则里唯一允许的例外，用户已知道。
