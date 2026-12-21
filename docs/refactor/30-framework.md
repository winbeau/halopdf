# 阶段 3：craft 框架，去掉 vendor/

`vendor/craft-libs/crates` 有 80 个 crate，约 101 万行，是 ArtCraft 各应用共用的框架。HaloPDF 只用到一部分。目标：用不到的删掉，通用格式优先换官方库，其余成为 `crates/` 里自己的模块。

## 分组与行数

可达性分析结果（macOS，单位：行）。"关闭"是功能开关没打开、没有参与编译的代码。

| 组 | crate | 用到 | 死代码 | 关闭 | 测试 |
|---|---|---|---|---|---|
| A 界面组件（偏应用） | `draw imaging color-ui text font-manager theme-store cloud-ui browse dialogs review pages print` | 50,137 | 110,469 | 53,041 | 9,036 |
| B 办公文档 | `docx pptx rtf html markdown wordmodel drawingml math opc offcrypto cfb codepage mime flow metafile csv xml zip` | 44,042 | 61,157 | 9,967 | 52,941 |
| C PDF 与图像 | `pdf image-codecs metadata dds jpeg tiff cms svg stream-codecs pkcs7` | 43,214 | 29,266 | 7,930 | 58,138 |
| D 界面框架 | `ui-contract ui-widgets ui-panels ui-patterns ui-shell ui-canvas behavior theme menu keymap window platform settings host i18n` | 218,906 | 54,495 | 34,012 | 85,090 |

另有 `atomic docpath font-catalog font-store fonts-build quit testkit tracked ui-macros ui-test-kit web-api web-host win32 media-testkit craft ui` 等小 crate，由 W0 给出去向。每个 crate 的数字见 [data/reach-by-crate.json](data/reach-by-crate.json)。

依赖从低到高大致是：B、C 里的格式库 → `platform/theme/keymap/behavior` → `ui-contract` → `ui-widgets` → `ui-panels` → `ui-patterns/ui-shell/ui-canvas` → A 组 → `craft` 门面。`craft-pdf` 依赖 `craft-svg`；`ui-contract` 也依赖 `craft-svg`。

## W0 用途清点（haiku，只读）

逐个 crate 写明：HaloPDF 用到哪些公开接口、从哪些文件用、依赖它的其他 crate、建议去向（删除 / 换哪个官方库 / 并入哪个模块）。写成 `docs/refactor/framework-usage.md`。候选官方库只写名字、许可证和版本，不下结论。

## W1 删死代码（sonnet，三份并行）

| 份 | 组 |
|---|---|
| W1a | A |
| W1b | B、C |
| W1c | D 和小 crate |

做法：
1. 从依赖最高的 crate 往下做。先删没有使用者的功能开关及其代码，再删 [data/dead-files.txt](data/dead-files.txt) 里的文件，再把多余的 `pub` 改成 `pub(crate)`，让编译器报出没人用的代码，继续删。
2. 组件注册用了 `inventory`，命令集在运行时收集。编译器看不出这类用途，删之前搜一下注册宏和字符串名字。
3. `cfg(windows)`、`cfg(target_os = "linux")` 的代码在本机不参与编译。没有把握就保留，并在汇报里列出。
4. 被删代码自己的测试一起删，留下的代码的测试不能删。

W1a 和 W1c 等界面重构（[35-office-ui.md](35-office-ui.md)）完成后再做，被替换的旧组件一起删；W1b 不用等。

每份只改自己的组，编译整个工作区来验证。三份合并后再统一处理互相之间的引用。

## W2 办公文档（opus）

**范围**：B 组，去向 `crates/office`。用途是把 Word、PPT、网页、Markdown、RTF 等转成 PDF，以及从 PDF 导出这些格式。

- 先试官方库：压缩包 `zip`，`csv`，XML `quick-xml` 或 `roxmltree`，文字编码 `encoding_rs`，`cfb`。选定前核对许可证和维护情况。
- 涂黑、合规检查、签名、XFDF 用到了 XML 的规范化输出和大小限制，换库后行为和限制都不能变弱。
- 剩下的合并成一个 crate，按格式分模块，对外只留"读入"和"导出"两类接口。
- `docx` 现有 1 万行在用、2 万多行测试，测试要跟着保留。

## W3 PDF 解析与图像（opus）

**范围**：C 组，以及自有的 `crates/cos crypt filters content`。

- `craft-pdf` 才是对象层的实现，`cos crypt filters content` 只是几行转发加测试。合并成 `crates/pdf`，去掉转发层，测试全部带上，其余 crate 改引用。
- 图像编解码先试官方库：`image`、`zune-jpeg`、`tiff`、`png`。印刷要用的 CMYK JPEG、带色彩配置的 TIFF、损坏图片的容错，要逐项比对现有测试，差的部分自己补。
- `cms`（色彩管理）先试 `moxcms`，与现有结果比较数值。`pkcs7` 并入 `sign`。
- `svg` 只保留图标和签名外观用到的部分。`dds` 若只为图像应用服务就删除。

## W4 界面框架（opus，本阶段最大）

**范围**：D 组、A 组剩余部分、小 crate，`crates/ui-egui`、`crates/platform` 里的引用。

目标结构：

| 新 crate | 来源 | 说明 |
|---|---|---|
| `crates/platform` | 自有 `platform`，加 `atomic docpath host settings window quit win32 platform` | 系统接口、设置存储、原子写文件 |
| `crates/i18n` | `i18n` | 翻译 |
| `crates/ui-macros` | `ui-macros` | 过程宏必须单独成 crate |
| `crates/ui-kit` | `theme tracked keymap behavior ui-contract ui-widgets ui-panels ui-shell ui-patterns ui-canvas menu dialogs` 等 | 与 PDF 无关的界面组件 |
| `crates/ui-egui` | A 组的 `pages review text print` 和少量 `draw imaging color-ui` | PDF 专用界面 |

- 分步做，每步都能编译、能通过测试：先整体搬到 `crates/`，不改行为；再合并；最后简化。搬动和改行为分开提交。
- `ui-kit` 合并后若编译明显变慢，就按"基础 / 组件 / 面板"拆成两三个，用实测时间决定。
- `craft::ui::...` 这类路径在自有代码里有一千多处，用脚本统一替换。最后删除 `craft` 门面和 `vendor/`。
- `ui-contract` 有 8.4 万行在用，是最值得简化的地方。先弄清它的公开接口有多少真的被用到，把简化方案交给主会话再动手。

**阶段完成标准**：仓库里没有 `vendor/`；`Cargo.toml` 没有 `craft-*`；除 egui、winit 外没有 git 依赖（T4 若已换官方版则完全没有）。
