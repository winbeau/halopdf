# 字体与模型由 HaloPDF 自己管理（方案草稿，待用户确认）

排在 F3 之后，与 U 系列并行，不阻塞它们。编号 A1（opus）。用户确认前不动代码。

## 现状

- 字体来自外部仓库 craft-fonts，编译时用 `CRAFT_FONTS_DIR` 把字体嵌进程序（`crates/fonts/build.rs`）。实际嵌入约 43.4 MB：日文 24.2、韩文 2.1、其他文字 3.2、霞鹜文楷 Lite 13.9。清单里的 Noto Sans CJK SC（16.4 MB）超过构建脚本的大小上限，被跳过，没有嵌入。
- OCR 模型 12.2 MB（`text-detection.onnx` 2.5、`text-recognition.onnx` 9.7），放在程序旁边的 `models/`，`HALOPDF_MODELS` 可覆盖。
- 留在 git 里、继续编进程序的只有界面用的小字体：Inter 三个字重、JetBrains Mono、Dancing Script，合计约 1.7 MB。

## 字体清单与授权

以下都在发布页核对过授权，全部 OFL-1.1。版本和 SHA-256 在实施时固定写进源码。

| 用途 | 字体 | 文件 | 大小 | 来源 |
|---|---|---|---|---|
| 黑体 | Noto Sans SC（简体中文子集） | Regular、Bold | 8.3 + 8.5 | notofonts/noto-cjk Sans2.004 `SubsetOTF/SC` |
| 宋体 | Noto Serif SC（简体中文子集） | Regular、Bold、Black | 11.6 + 12.1 + 11.9 | notofonts/noto-cjk Serif2.003 `SubsetOTF/SC` |
| 小标宋 | 用上面的 Noto Serif SC Black | | | |
| 楷体 | 霞鹜文楷完整版 LXGW WenKai | Regular、Medium（当粗体） | 25.9 + 25.8 | lxgw/LxgwWenKai v1.530 |
| 仿宋 | 朱雀仿宋 Zhuque Fangsong | Regular（没有粗体） | 8.8 | TrionesType/zhuque v0.212 |
| 日文 | Shippori Mincho、BIZ UDPGothic（常规、粗）、BIZ UDMincho | 沿用 | 24.2 | 沿用 craft-fonts 记录的来源 |
| 韩文 | NanumGothic | 沿用 | 2.1 | 同上 |
| 其他文字 | Noto Sans Arabic、Thai、Georgian、Hebrew、Devanagari、Symbols、Symbols 2 | 沿用 | 3.2 | 同上 |

- 中文用"简体中文子集"版：每个字重约 8 至 12 MB，覆盖简体中文。完整的泛中日韩版每个字重 16 MB 以上；日文和韩文另有专用字体，用不着。
- 霞鹜文楷完整版代替 Lite 版，Lite 不再使用。
- 朱雀仿宋的所有版本都标为预发布（0.x），只有常规体。实施时先统计它覆盖了哪些字；缺的字怎么处理见下面"使用规则"第 5 条。
- 每份字体的许可文件随包一起分发。来源、版本和许可写进 `NOTICE` 和 `ATTRIBUTION`。方正等商业字体一律不收。

## 下载包

大小是解压后的；压缩后约小三分之一，例如朱雀仿宋 8.8 MB 压成 5.7 MB。

| 包 | 内容 | 大小 | 什么时候下载 |
|---|---|---|---|
| `zh-hei` | Noto Sans SC 常规、粗 | 16.8 MB | 第一次往 PDF 写中文时（默认字体） |
| `zh-song` | Noto Serif SC 常规、粗、Black | 35.6 MB | 选了宋体、小标宋，或改写用宋体的文字时 |
| `zh-kai` | 霞鹜文楷 常规、Medium | 51.7 MB | 选了楷体，或改写用楷体的文字时 |
| `zh-fangsong` | 朱雀仿宋 | 8.8 MB | 选了仿宋，或改写用仿宋的文字时 |
| `ja` | 日文四款 | 24.2 MB | 第一次写日文时 |
| `ko` | NanumGothic | 2.1 MB | 第一次写韩文时 |
| `scripts` | 阿拉伯、泰、格鲁吉亚、希伯来、天城文、符号 | 3.2 MB | 第一次写这些文字时 |
| `ocr` | 文字检测和识别模型 | 12.2 MB | 第一次用"识别文字"或扫描件编辑时（P1 换成 PP-OCRv6 后按新模型重算） |

全部下载合计约 154.6 MB。只用中文黑体的用户只下 16.8 MB。

## 安装包变小多少

去掉嵌入的字体 43.4 MB 和随包的模型 12.2 MB，安装包少约 55.6 MB（未压缩）。目前没有发布过安装包，没有实测的前后体积；实施时打一次包，量出前后两个数。

## 分发

- 字体和模型作为 GitHub Release 的附件，文件和上游原文件一个字节都不差，SHA-256 写在源码里，校验不通过就丢弃。**建远程仓库、发布之前先问用户。**
- 程序第一次需要某个包时，提示包名、大小和用途，用户同意后才下载。下载在后台进行，可以取消。
- 存放位置：`~/Library/Application Support/HaloPDF/fonts/` 和 `.../models/`。Windows 和 Linux 用各自的应用数据目录。便携模式存在程序旁边。
- 没有网络或下载失败时，明确告诉用户哪个功能因此不能用（例如"写入中文需要黑体字体包（16.8 MB），下载失败：……"）。首选项里有一页"字体与模型"：列出每个包的状态，可以下载、删除，或从文件导入离线包。离线包就是同样的文件加一份清单，导入时同样校验。
- 字体从编译时嵌入改为运行时加载。`crates/fonts` 去掉 `build.rs` 里的嵌入，改成一个"字体库"：查有哪些包已装好、按需加载、不加载的不占内存。craft-fonts 依赖和 `CRAFT_FONTS_DIR` 一起删掉。
- 开发和测试：`cargo xtask fonts` 和 `cargo xtask models` 按源码里的地址和 SHA-256，从上游原地址下载到本机缓存 `~/Library/Caches/HaloPDF-dev/`。这一步不依赖我们的 Release，所以仓库建好之前也能用。`quiet.py` 让测试指向这个缓存，测试照常能跑，结果仍和 `latest.json` 比较。现在因为没设 `CRAFT_FONTS_DIR` 而跳过的测试，改成缓存缺失时直接失败并提示运行 xtask，免得悄悄跳过。
- 更新 `15-scan-editing.md`：把"安装包自带模型"改为"首次使用时下载模型包，可离线导入"。

## 使用规则

每条都写进 `docs/editing-existing-text.md`，并有自己的测试。

1. 普通文字编辑（添加文字、改写原文、页眉页脚、水印、批注外观）写进 PDF 时，只用上表的开源字体和 Inter，字体子集嵌入 PDF。
2. 中文按风格选字体：黑体用 Noto Sans SC，宋体用 Noto Serif SC，小标宋用 Noto Serif SC Black，楷体用霞鹜文楷，仿宋用朱雀仿宋。没指定风格时，无衬线用黑体，衬线用宋体。日文、韩文规则不变。
3. PDF 里写的方正字体名映射到对应的开源字体。中文名（宋、书宋、小标宋、黑、楷、仿宋，以及"方正"开头的写法）和 PostScript 名（`FZ` 开头，例如 `FZSSK--GBK1-0`、`FZXBSK--GBK1-0`、`FZHTK--GBK1-0`、`FZKTK--GBK1-0`、`FZFSK--GBK1-0`）都识别。宋体、华文宋体、SimSun、SimHei、KaiTi、FangSong 等常见系统字体名，也按同样的风格映射。
4. 电脑上装的字体只做两件事：在屏幕上显示没有嵌入字体的 PDF；扫描件编辑时用来比对字形，结果只画成像素写进去，不把字体嵌进 PDF。界面文字也用系统字体，所以没下载任何包时中文界面照常显示。
5. 需要的包还没下载时，先提示下载。下载不了，就拒绝这次写入，说明缺哪个包、怎么导入；不悄悄换成别的字体。朱雀仿宋缺字时有两种处理：**建议**用宋体补上缺的字，并提示用户；另一种是拒绝写入。请用户选一种。仿宋要粗体时用常规体，并提示"仿宋没有粗体"。

## 对 F0 字体规则的改动

F0 定的规则：系统字体只用于显示；写进 PDF 的中日韩文字按语言使用 craft-fonts 字体，先用文字自己语言的字体，再用 Inter，再用其他语言的字体。

| 方面 | F0 | 本方案 |
|---|---|---|
| 简体中文用哪种字体 | 只有霞鹜文楷 Lite（Noto Sans CJK SC 因超过大小上限被跳过） | 按风格选黑、宋、楷、仿宋，默认黑体 |
| 字体从哪来 | 编译时嵌入 | 运行时从下载或导入的包加载 |
| 缺字体时 | 编进程序的没有，就拒绝写入 | 先提示下载；下载不了，拒绝写入并说明原因和导入方法 |
| 方正等字体名 | 不识别 | 映射到对应风格 |
| 扫描件编辑 | 未涉及 | 可用系统字体比对字形，只写像素 |
| 粗体 | 文楷 Lite 没有粗体 | 黑、宋用 Bold，楷用 Medium，仿宋没有粗体并提示 |
| 不变的部分 | 系统字体不写进 PDF；字体顺序是本语言、Inter、其他语言；没有字体能画的字拒绝写入并说出是哪个字 | 同左 |

## 实施步骤（确认后）

1. `crates/fonts`：字体库和包清单（名称、文件、大小、SHA-256、许可），运行时加载，嵌入代码删掉。`cargo xtask fonts`。
2. 按风格选字和方正名映射，放在 `crates/fonts`，`edit`、`annot`、`render` 改为调用这里。
3. 下载、校验和导入放在 `engine`，不碰 egui。界面放在 `ui-egui`：提示对话框、首选项"字体与模型"页、出错时的说明。所有文字走翻译。
4. OCR 模型同样处理，加 `cargo xtask models`。更新 `15-scan-editing.md`。
5. 写文档、`NOTICE`、`ATTRIBUTION`，每条规则一个测试；全量测试和 `latest.json` 比较。
6. 打一次安装包，量出前后体积。发布 Release 前先问用户。

新增依赖只有 HTTPS 下载要的库，例如 `ureq`（MIT 或 Apache-2.0），实施前核对许可证。
