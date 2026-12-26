# 开发

命令都在仓库根目录 `/Users/winbeau/Developer/tools/halopdf` 里运行。代码怎么搭的见 [architecture.md](architecture.md)。

## 要准备什么

- Rust 1.95 以上（本机是 1.100.1），Xcode 命令行工具。
- 三样东西不在 git 里，本机都有：

| 是什么 | 放在哪 | 没有会怎样 |
|---|---|---|
| 界面翻译 craft-i18n，提交号在 `craft-i18n.rev` | `../craft-i18n` | 界面全是英文 |
| 字体 craft-fonts | `craft-fonts/` | 中文界面靠系统字体；写日文、韩文、泰文会报错 |
| 文字识别模型，31.2 MB | `assets/models/` | 不能识别文字 |

模型缺了用 `cargo xtask models` 看缺哪个，加 `--fetch` 才下载。

## 编译和运行

```bash
export CRAFT_I18N_DIR="$PWD/../craft-i18n"
cargo run --release -p halopdf
```

不设 `CRAFT_I18N_DIR`，编译能过，但界面只有英文。`craft-fonts` 由 `.cargo/config.toml` 自动指到仓库里那一份，不用设。
正式版从头编译约 16 分钟（12 个作业，2026-12-24 打包时的记录）。

开发时去掉 `--release`：改一行界面代码再编译快得多，但程序慢，不能用来量速度。

常用参数写在 `apps/halopdf/src/main.rs` 开头，例如：

```bash
target/release/halopdf --page 3 --zoom 150 文件.pdf
```

不想动自己的设置和最近文件，就给它一个临时的设置文件夹：

```bash
HALOPDF_CONFIG_DIR=/tmp/halo-try target/release/halopdf 文件.pdf
```

## 检查和测试

只查改到的包：

```bash
cargo fmt --all --check
cargo clippy -p halopdf-engine --all-targets -- -D warnings
cargo test -p halopdf-engine
```

界面的测试分两份。改动时按名字只跑相关的：

```bash
cargo test -p halopdf-ui-egui --lib
cargo test -p halopdf-ui-egui --test it -- recovery
```

测 `ui-egui` 要带 `--lib` 或 `--test it`。不带的话会把例子也编出来，每个约 300 MB。

### cargo xtask

| 命令 | 做什么 |
|---|---|
| `layers` | 依赖有没有违反分层 |
| `parity` | `parity/acrobat-features.toml` 里说做好的功能，命令和测试是否真的存在；`--partial` 列出只做了一部分的 |
| `assets` | 图标、字体、图片都登记了来源和哈希；文档里的链接指向真有的文件。`--write` 重新生成 `ATTRIBUTION.md` |
| `license-check` | 先跑 `assets`，再查许可证文件 |
| `crate-licenses` | 收集编进程序的第三方 crate 的许可证原文，打包时用 |
| `pdf-deps` | 没有混进第二套 PDF 读取器 |
| `models` | 识别模型在不在、对不对 |
| `scan-quality` | 扫描件改字的画质，和记录的数值比。改了渲染、图片解码、`engine/src/scan_text` 之后跑 |
| `version` | 看版本；`version set X.Y.Z` 改版本 |

下面这些没有在本机验证过，或者缺东西跑不了：`wasm`（没装 wasm 目标）、`deny`（没装 cargo-deny，会跳过）、
`corpus` `check` `text-oracle` `render-oracle`（要先下载 pdf.js 的测试文件）、`fuzz`、`demo-pdf`、`screenshots`、
`macos-integration`、`ci`（把上面大多数连着跑一遍）。

## 多个任务同时编译时

`docs/refactor/tools/` 里的脚本是给几个工作树同时开工准备的。只有自己一个人在编译时，直接用 `cargo` 就行。

**`quiet.py`**：在命令前面加上它，就会排队、限制占用的核心、磁盘不够时不开始。有人在用电脑时，编译一次只跑一个，而且只用能效核心；全量测试、整轮验收和发布版编译等到 5 分钟没人动电脑才开始（`HALO_NOW=1` 立即开始）。

```bash
docs/refactor/tools/quiet.py cargo test -p halopdf-engine
```

- 同时最多两个编译、一个测试。编译各用 4 个作业，电脑 5 分钟没人碰才用满。
- 剩余磁盘不到 10 GB 就拒绝编译。
- 正式版编译、新工作树的第一次编译会等到电脑没人用。要马上开始就加 `HALO_NOW=1`。用户说这一段不用等时，建文件 `dist/full-speed.txt`：所有编译和测试（测速除外）都当作电脑没人用来跑，
  一天后自动失效，做完就删。
- 测速度加 `HALO_LONG=1`：等到没人用时独占机器。
- 每次编译前把没提交的改动存到 `refs/safety/<分支名>`。取回一个文件：`git show refs/safety/<分支名>:<路径>`。
- 会自动设好字体、翻译、模型的位置。
- 不管从哪个工作树调用，实际运行的都是主目录里的那一份。

**全量测试并和上次比**：结果放在 `dist/full`。步骤和说明见 [refactor/02-baseline.md](refactor/02-baseline.md)。

```bash
mkdir -p dist/full
docs/refactor/tools/quiet.py cargo test --workspace --offline --no-run --message-format=json > dist/full/tests.json
docs/refactor/tools/quiet.py python3 docs/refactor/tools/runtests.py "$PWD" dist/full/tests.json dist/full/run 2
python3 docs/refactor/tools/compare.py dist/full/run/results.json
```

`compare.py` 发现测试失败、消失、变成忽略，或者测试程序没跑完，都返回 1。有意删掉的测试要写进
`docs/refactor/data/deleted-tests.txt`。通过并合并后加 `--accept <提交号>` 更新基线。

**验收**：`acceptance.py` 让每个 PDF 走一遍打开、改字、批注、整理页面、保存、再打开、涂黑、填表、加密码，再用系统的 PDFKit 打开检查。

```bash
docs/refactor/tools/quiet.py cargo build -p halopdf-engine --example acceptance
docs/refactor/tools/quiet.py python3 docs/refactor/tools/acceptance.py dist/acceptance/results/试一次 dist/acceptance/generated
```

不是 `ok` 的步骤会打印出来，全部结果在输出文件夹的 `report.tsv`。用 PDFKit 检查的小程序只在主目录的
`dist/acceptance/make/verify`，不在 git 里。

**比较画面**：改了渲染、图片解码，或者换了 `vello`，用 `page_pixels` 逐像素比两次编译。改之前先编一份留着：

```bash
docs/refactor/tools/quiet.py cargo build -p halopdf-render --example page_pixels
cp target/debug/examples/page_pixels dist/page_pixels.old
```

改完再编一次，用新的去比旧的。清单每行是 `文件<TAB>页码`；每页画三种，只打印有差别的：

```bash
target/debug/examples/page_pixels compare dist/page_pixels.old dist/pages.list
target/debug/examples/page_pixels show dist/page_pixels.old 文件.pdf 3 screen dist/第3页
```

**其他**：`unify.py` 见下面“常见的坑”；`snapshot.py` 由 `quiet.py` 调用。

## 翻译

代码里的界面文字写英文，用 `tl!("…")`。中文在两个地方，后面的优先：

1. craft-i18n 的 `locales/zh-hans/common.tsv` 和 `pdfcraft.tsv`；
2. 本仓库的 `crates/ui-egui/i18n/zh-hans.tsv`，每行是 `语境<TAB>英文<TAB>中文`。

加词条写在第 2 个文件里相近的词旁边。改完更新 `ATTRIBUTION.toml` 里它的 `sha256`，再跑 `cargo xtask assets --write`：

```bash
shasum -a 256 crates/ui-egui/i18n/zh-hans.tsv
```

`crates/ui-egui/tests/it/english_left.rs` 会走一遍界面，找出还是英文的地方。

## 环境变量

代码里真的会读的，常用的在前面。

运行时：

| 变量 | 作用 |
|---|---|
| `RUST_LOG` | 日志级别，例如 `debug`、`warn,halopdf_render=trace`。默认自己的代码记 `info`，其他记 `warn` |
| `RUST_BACKTRACE=1` | 内部错误带上调用栈 |
| `HALOPDF_CONFIG_DIR` | 设置和恢复副本放到这个文件夹。设成空字符串就什么都不读不写。日志不跟着走 |
| `HALOPDF_RENDERER` | `gl` 直接用 OpenGL；`wgpu` 只用 wgpu，失败就报错。不设时先 wgpu，不行再 OpenGL |
| `HALOPDF_MODELS` | 识别模型的文件夹 |
| `HALOPDF_SOFFICE` | LibreOffice 的 `soffice` 在哪 |
| `HALOPDF_TESSERACT` | tesseract 的完整路径 |
| `HALOPDF_SYSTEM_FONTS=0` | 不用本机安装的字体 |
| `WGPU_BACKEND` `WGPU_POWER_PREF` `WGPU_VALIDATION_INDIRECT_CALL` | 传给 wgpu：图形接口、用哪块显卡、是否检查间接绘制 |

只在 Linux 上有用：`HALOPDF_TITLEBAR`、`XDG_CONFIG_HOME`、`XDG_DATA_HOME`、`XDG_STATE_HOME`、`FONTCONFIG_FILE`。没有在本机验证。

编译时：

| 变量 | 作用 |
|---|---|
| `CRAFT_I18N_DIR` | craft-i18n 的位置；`CRAFT_I18N_REQUIRED=1` 时没有就报错 |
| `CRAFT_FONTS_DIR` | craft-fonts 的位置；设了 `CRAFT_FONTS_REQUIRED` 时没有就报错 |
| `HALOPDF_BUILD_LABEL` | 版本号后面的标签，例如 `trial.19`，显示在“关于”和 `--version` |

测试时：

| 变量 | 作用 |
|---|---|
| `HALOPDF_ORACLES_REQUIRED` | 缺 qpdf、pdftotext 这类外部程序时报错，不是跳过。本机没装 qpdf |
| `UPDATE_SNAPSHOTS=1` | 重写 `crates/ui-egui/tests/snapshots/` |
| `CRAFT_UI_AUDIT_REPLAY=1` | 检查界面里“没变就不重画”的部分是不是真的没变 |
| `HALOPDF_SHOTS` | 部分界面测试把截图存到这个文件夹 |
| `ACCEPTANCE_BIN` `ACCEPTANCE_TIMEOUT` | `acceptance.py` 用哪个程序、每个文件最多几秒 |

## 字体和素材的来源

代码里好几处注释指着这一节。

- **登记**：图标、图片、字体、翻译、PDF 样本这类文件，都要在 `ATTRIBUTION.toml` 里写明作者、来源、许可证和 SHA-256，
  否则 `cargo xtask assets` 不过。允许的许可证在 `xtask/src/assets.rs` 的 `ALLOWED_LICENCES`。
- **Adobe 的东西**：Adobe 设计的图标、图片不能用；它的字体只有 OFL 许可的可以；非图形的数据只允许 `ADOBE_DATA_FILES` 列出的两个。
- **编进程序的字体**：craft-fonts 的字体在编译时嵌进 `halopdf_fonts::CRAFT_FONTS`。没有这一份也能编译，
  用到它的代码要能接受列表是空的。
- **本机安装的字体**分四种用途，规则不同：

| 用途 | 规则 |
|---|---|
| 显示界面 | 自带字体没有的字，用系统字体补 |
| 显示 PDF 里没嵌入的中日韩字体 | 只用在屏幕上，不会被保存、导出或打印（`render/src/system_font.rs`，`RenderConfig::on_screen`） |
| 写进 PDF 的字 | 改已有的文字，以及加中文，可以用系统字体，但它的许可标志必须允许嵌入，而且只写用到的字（`fonts/src/installed.rs`） |
| 改扫描件上的字 | 用最像的字体画成像素，存进页面图片；字体本身不进文件（`engine/src/scan_text.rs`） |

- 写进 PDF 那一种，只有桌面程序启动时调了 `halopdf_engine::use_installed_fonts` 才生效。测试不调，结果就不随机器变。
- `HALOPDF_SYSTEM_FONTS=0` 把四种都关掉。

## 常见的坑

- **`harness = false` 的组件库里，`#[test]` 不会执行，也不报错。** 要写 `#[trial]`。加完看一眼输出里有没有它。
  组件库的 `tests/it` 多数是这样。
- **界面是英文**：编译时没设 `CRAFT_I18N_DIR`。
- **磁盘**：一个工作树的编译产物有 5 到 11 GB。先删 `target/debug/incremental`，它会自动重建。
  不用的工作树运行 `cargo clean`。
- **换一个 `-p` 就重编一大片依赖**：cargo 按选中的包决定依赖开哪些功能。`crates/build-unify` 把它们统一起来，`quiet.py` 会自动带上它。
  依赖有增减时运行 `python3 docs/refactor/tools/unify.py` 并提交结果；加 `--check` 只检查。
- **`xtask layers` 说 `unknown workspace crate`**：新 crate 没在 `TABLE` 登记。
- **界面里用了 `cos`、`model` 之类**：`layers` 会报 `is reached through halopdf-engine`。从 `engine` 再导出，或把逻辑放进 `engine`。
- **不要每一帧都把整份文档过一遍**：上万条批注的文件会卡。按 `Document::edit_generation` 缓存，文档改了才重算。
