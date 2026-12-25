# 代码怎么搭的

HaloPDF 是一个 Cargo 工作区：`crates/` 是库，`apps/halopdf` 是桌面程序，`xtask` 是检查工具。
下面的说法都对着代码核对过（2026-12-24）。和代码不一致时以代码为准，并改这里。

## 分层

只能往下依赖，由 `cargo xtask layers` 检查，表在 `xtask/src/layers.rs`（`TABLE`、`SIDEWAYS`、`UI_DEPS`）。
新加一个 crate 要在 `TABLE` 里登记，否则检查不过。L0 到 L6 不许用 egui、winit、eframe、rfd、wgpu。

**L0 基础**，互相几乎不依赖：

| crate | 做什么 |
|---|---|
| `geom` | 点、矩形、页面变换 |
| `filters` `stream-codecs` | PDF 的流压缩：Flate、LZW、ASCII85、CCITT、JBIG2；`stream-codecs` 是 TIFF 也用的那部分 |
| `crypt` | PDF 的密码保护：RC4、AES，标准安全处理器第 2 到 6 版 |
| `postscript` `cmap` `jbig2` `syntax` | 画页面用的只读 PDF 读取器和它的零件，来自 hayro |
| `cutout` | 去掉印章、签名照片的纸底，切骑缝章 |
| `atomic` | 写文件：先写临时文件，再替换 |
| `docpath` | 判断文档里写的路径能不能打开 |
| `jpeg` `tiff` `metadata` `image-codecs` `cms` | 图片编解码、Exif 和 XMP、颜色管理 |
| `pkcs7` | 证书、签名数据、时间戳的格式 |
| `zip` `xml` `codepage` | 办公文档用的压缩包、XML、旧编码 |

**L1 对象层**：`cos` 读写 PDF 对象，坏了能重建索引；改动放在一层覆盖上，不动原来的字节。
`opc` `math` `drawingml` 是办公文档的公共部分。

**L2 核心模型**：`content` 解析和写回页面内容；`model` 是页面树和页面尺寸；`fonts` 是字体宽度、编码、嵌入；
`interpret` 执行页面内容，交给画图的一层；`wordmodel` `pptx` 是文字文档和幻灯片的模型。

**L3 核心服务**：`raster` 用 CPU 画页面；`render` 管渲染线程、读文档信息、取文字；`annot` 批注；`forms` 表单；
`flow` `docx` `rtf` 是文字类格式。

**L4 功能**：

| crate | 做什么 |
|---|---|
| `edit` | 改文字和图片，页眉页脚、水印、背景、贝茨编号 |
| `organize` | 页面增删、移动、合并、拆分、书签、附件 |
| `redact` | 涂黑、删除隐藏信息，涂完再核对 |
| `sign` | 数字签名和验证 |
| `ocr` | 文字识别 |
| `create` | 由图片、文本、Office 文件创建 PDF；从 PDF 里取图片 |
| `export` | 导出成 Word、PPT、HTML、RTF |
| `xfdf` | 批注和表单数据的导入导出 |
| `optimize` | 减小文件大小 |
| `print` | 拼版，交给系统打印 |
| `preflight` | PDF/A 检查和转换 |
| `a11y` | 无障碍检查、加标签 |
| `compare` `measure` | 比较两份文件；测量 |
| `audit` | 检查假涂黑；现在界面没有入口 |

**L6 `engine`**：打开的文档、编辑历史、命令表。界面做的事都从这里走。
**L7**：`ui-egui` 是界面，`platform` 是系统服务。`ui-egui` 在测试以外只许依赖 `engine` `fonts` `ocr` `platform` `render`
和界面组件。

只给测试或编译用的：`testkit` 拼测试用的 PDF，`oracle` 调外部程序（qpdf、pdftotext）对照结果，
`build-unify` 没有代码，只统一依赖的功能开关，见 [development.md](development.md)。

`TABLE` 里还有几行没有对应的 crate（`security` `color` `ops` 等），是上游留下的空位。

### 界面组件

窗口、菜单、对话框、面板、控件、主题来自 craft-libs。它们在 `crates/ui/<名>`，包名 `halopdf-<名>`；谁能用谁写在
`layers.rs` 的 `UI_PARTS`。下层不许用它们，只有三个例外：`font-catalog` 和 `fonts-build` 算 L0，`engine` 和 `fonts` 也用；`print`
通过 `system-print` 把任务交给系统。

| 组件 | 做什么 |
|---|---|
| `ui` | 把下面几个 `ui-*` 合起来再导出 |
| `ui-contract` `ui-widgets` `ui-panels` `ui-patterns` `ui-canvas` `ui-shell` `ui-macros` | 控件、面板、对话框、画布、窗口外壳和它们用的宏 |
| `ui-test-kit` | 组件自己的测试工具 |
| `behavior` `keymap` `theme` `menu` `window` `quit` | 按下和拖动的规则、快捷键、主题、菜单、窗口边框、退出 |
| `host` `settings` `desktop` `dialogs` `browse` | 后台任务和文件服务、设置文件、日志、恢复副本、剪贴板、系统文件窗口、文件夹列表 |
| `pages` `text` `draw` `imaging` `review` `color-ui` | 页面排布、画布上的文字编辑、拖动框、拖动中的图片、批注列表、取色 |
| `font-catalog` `font-manager` `fonts-build` | 本机装了哪些字体、字体列表、编译时嵌入字体 |
| `i18n` `svg` `system-print` | 翻译、SVG、把打印任务交给系统 |

它们的测试多数写成 `#[trial]`，由 `ui-contract` 自己的运行器跑，见 [development.md](development.md) 的“常见的坑”。

### egui 和 winit

用的是 storytold 维护的分支，固定在一个提交上，写在根 `Cargo.toml` 的 `[patch.crates-io]`。
为什么不用官方版，见 [refactor/egui-official.md](refactor/egui-official.md)。

每个补丁改了什么、对应哪个上游 PR、什么时候可以去掉，记在两个分支自己的 `PATCHES.md` 里，编译过一次以后本机的
`~/.cargo/git/checkouts/` 里就有。winit 的底子是官方 0.30.13，egui 的是 0.37.0。换回官方版，用户会感觉到这些：

| 系统 | 靠分支才对的 |
|---|---|
| macOS | 中日韩输入法：组字中途换焦点不留旧字，韩文首键和空格不丢不重，表情面板能输入，长按选重音；标签可以在标题栏里拖动 |
| Windows | 窗口拖到缩放比例不同的显示器时大小正确；韩文输入法有光标；上次最大化的窗口启动时不闪白 |
| Linux | 拔掉触摸屏后输入法还能用；Wayland 上的双指缩放、拖入文件、中键粘贴；滚轮不会卡在缩放；GNOME 启动后忙光标消失；没设 `Xft.dpi` 的 X11 不会放得过大 |
| 都有 | 从右到左的文字；泰文、越南文不被裁掉；窗口比显卡允许的最大纹理还大时缩着画，不崩溃；显卡建不了画面时返回错误，改用 OpenGL |

`apps/halopdf/src/tests.rs` 里有测试看着后两条。

## 数据怎么走

### 一份打开的文档里有几份字节

`crates/engine/src/lib.rs` 的 `Document` 和 `history.rs` 的 `Editor`：

| 名字 | 是什么 |
|---|---|
| `Editor::saved` | 用户文件的字节，打开时读到的或上次保存的 |
| `Editor::cos` | 可以改的对象图。复制它很便宜，撤销就是留着旧的一份 |
| `Document::bytes` | **工作文件**：带着未保存改动的完整 PDF，程序自己用。画面和恢复副本都从它来 |
| `Document::display` | 显示用的副本：在工作文件上补画没有外观的批注和表单域。只在内存里 |

### 打开

1. `ui-egui/src/app/files.rs` 的 `schedule_open` 把文件排进队列。
2. `platform/open_worker.rs` 的 `run` 在后台读文件。图片、文本、Office 文件从这里转去“创建 PDF”。
3. `engine/src/open.rs` 的 `OpenContext::prepare_open`：`cos` 和渲染器各自打开一次；索引坏了就重建，并按文件里还能读到的更新重做一遍；
   验证签名；准备显示副本。
4. `finish_pending_open` 把结果交给 `Session::commit_open`，开标签页。
5. 另有一个后台检查（`workflows/page_damage.rs` 调 `Document::page_check`）找读不全的页、图片、批注，找到就在页面上方提示。

### 改

所有改动都是一个 `Edit`（`engine/src/edit.rs`），界面调 `HaloPdfApp::apply_edit`，最后到
`engine/src/session/editing.rs` 的 `Session::apply`：

1. `begin_edit` 检查权限，复制一份 `cos`。
2. `run_checked_edit` 在副本上改。出错或崩溃，原文档不变。
3. `finish_edit` 把旧的一份压进撤销列表（最多 `MAX_UNDO` 步），写出新的工作文件，刷新画面。刷新失败就退回改之前。
   改动只涉及批注、表单、链接、旋转时只刷新那一部分（`Scope`）。

### 显示

`render` 的 `RenderPool` 在几个线程上画页，先画看得见的。一页超过 20 秒（`STUCK_AFTER`）就放弃并报告。
边长超过 4096 像素的页分块画（`ui-egui/src/canvas/cache.rs`）。画好的图作为纹理交给 egui。
文字层另外读，查找、选字、复制都用它。

改过的文档不是每次整份重画显示副本，而是只补改过的对象（`engine/src/display_base.rs`），副本超过 256 MB 就不留。

### 保存

1. `ui-egui/src/editing/save.rs` 的 `save_then`：先提交正在输入的字，决定要不要问路径。涂黑过、从恢复副本打开的，一定问。
2. `document_bytes` 取要写的字节：
   - 保存到原文件：`Session::save_bytes`，在原文件后面**追加**改动。
   - 另存为别的文件：`Session::save_full_bytes`，**整份重写**，不带以前的版本。签过名的除外。
3. `Session::check_save` 把结果重新打开一遍，页数对得上才往下走。
4. 文件服务写到磁盘，底下是 `atomic`：在同一个文件夹写临时文件，刷到磁盘，再替换。
5. `Session::mark_saved` 把刚写的字节当成新的起点，删掉恢复副本。撤销列表保留。

### 崩溃恢复

`ui-egui/src/persist/recovery.rs`。有未保存改动的文档每 60 秒（`AUTOSAVE_SECS`）写一份副本，在单独的线程上写，
新的写完整了才换掉旧的。保存、放弃、关闭后删掉。下次启动时问要不要恢复。加密的文档，副本也是加密的。
恢复出来的文档第一次保存一定会问存到哪里，因为副本旁边记的路径可能被别人改过。

## 不能破坏的规则

| 规则 | 为什么 |
|---|---|
| **`Document::bytes` 不能写成用户的文件**，要用 `save_bytes` 或 `save_full_bytes` | 工作文件里可能还有用户已经删掉的页（`page_damage.rs` 的 `working_file` 在文件尾记 `HaloPDFRewrite`），也可能带着“这里少了内容”的内部标记（`HaloPDFContentLeftOut`）。读进来时 `keep_marks_out` 会去掉标记，并要求以后整份重写 |
| **涂黑、清理、改密码后必须整份重写** | 追加保存会把原来的内容留在文件前半段。`cos` 的 `require_full_save` 负责这件事 |
| **删过页的文件，写给用户时也要整份重写** | 同上，用的是 `require_full_save_of_files`：自己用的副本可以追加，用户的文件不行 |
| **签过名的文件只追加** | 重写会让签名失效。需要重写的操作在改之前就拒绝（`EditError::SignedRewrite`） |
| **读不出的内容不能悄悄丢** | 整份重写只写得出读得到的东西。会少内容时报 `EditError::MissingPages`，界面问过用户、调了 `accept_missing_pages` 才写 |
| **涂黑后由渲染器再核对一次** | 涂黑自己算的字的位置可能和画出来的不一样。`shown_under_redactions` 发现涂黑框下还有字，整个操作作废 |
| **先写临时文件再替换**，不直接改用户的文件 | 写到一半断电或被强行结束，原文件还是完整的 |
| **密码类表单域的值不写进任何文件** | PDF 标准的要求。`doc_state.rs` 的 `writable` 在写之前清掉 |
| **`PdfCraftImageCrop`、颜色配置名 `sRGB (PdfCraft)`、XFDF 的命名空间不能改名** | 已经写在用户的文件里 |
| **界面不直接碰 PDF 对象** | 不经过 `engine` 就没有撤销、权限检查和恢复副本 |

## 兜底

正常情况下代码返回错误，不崩溃（各 crate 禁止 `unwrap`、`panic!`，全仓库禁止 `unsafe`）。漏网的崩溃有这几层接着：

- `engine/src/doc_state.rs` 的 `guard`：打开、编辑、保存里的崩溃变成一条错误，文档保持原样。
- `ui-egui/src/frame_guard.rs`：一帧里崩溃，关掉对话框、马上写恢复副本、提示用户；连续 3 帧都崩溃才退出。
- `apps/halopdf/src/main.rs` 的 panic hook：每次崩溃都写进日志，包括被接住的。
- 显卡（wgpu）启动失败时，自动改用 OpenGL 再试一次（同一个文件）。
- 读文件时，解压大小、图片尺寸、嵌套层数、每页内容都有上限。对应的测试是 `crates/engine/tests/it/hostile_input.rs` 和
  `hostile_edits.rs`。
