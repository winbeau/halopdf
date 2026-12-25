# 为什么用 egui 和 winit 的分支

2026-12-21 试过换成 crates.io 官方版，这一页是当时的记录。里面的 `craft-*`、`vendor/craft-libs` 后来搬进了 `crates/ui/`，改名 `halopdf-*`。

只出报告，不合并。试验分支 `worktree-agent-a101be9b5f31f81bf`，起点 `main` 的 `971518f`，2026-12-21。

## 结论

**现在不换。** 继续用固定提交的 git 分支（第三方规则里允许的例外）。

- 编译只走到 `craft-ui-contract`（`vendor/craft-libs/crates/ui-contract`，约 10.4 万行）就停了：122 个错误，其中 95 个来自只有分支才有的接口，27 个是 egui 0.37→0.38 的正常接口变化。依赖它的 26 个 crate 没有编译到，`halopdf-ui-egui` 和 `apps/halopdf` 也在其中。
- 分支用到的接口几乎全部集中在 `craft-ui-contract` 这一个 crate。它下游直接用到分支接口的只有十几处，见下面的“下游”一节。
- 真正换不掉的是没有接口、只改行为的补丁，编译器发现不了：winit 的输入法修复（macOS 拼音、Windows 搜狗候选窗位置、输入法吃掉的键被当成快捷键）、macOS 隐藏标题栏后点击标题栏区域、窗口还原相关的修复、egui 的文档缩放滚动跳动修复等。用官方版就会失去这些功能，应用代码里补不回来。
- 官方 winit 最新正式版仍是 0.30.13（0.31 只有 beta.5），egui 0.38.1 的 `egui-winit` 要求 `winit ^0.30.13`。分支里很多 winit 补丁已经进了 winit master，等 egui 改用 winit 0.31 之后再评估一次，代价会小很多。

## 试验做了什么

| 项目 | 内容 |
|---|---|
| 版本 | egui、eframe、egui-winit、egui-wgpu、egui_glow、egui_extras、egui_kittest、epaint、emath、ecolor 都是 **0.38.1**（crates.io 最新）；winit **0.30.13**（最新正式版）；accesskit 0.25.2，accesskit_winit 0.34.3 |
| `Cargo.toml` | 删掉根 `[patch.crates-io]` 里 egui 系列 14 项和 winit 1 项；工作区依赖 `0.37` 改成 `0.38` |
| `vendor/craft-libs` | 8 个 `Cargo.toml` 里直接写的 `0.37` 改成 `0.38`，否则 0.37 和 0.38 会同时解析（只为试验，`vendor/` 不应再加改动） |
| `Cargo.lock` | 用 `cargo fetch` 最小更新：锁文件里已经没有 `storytold/egui` 和 `storytold/winit`。另外拉进来的有 epaint 0.38 用的 `vello_cpu 0.4.0`、`skrifa 0.49`、`harfrust`；`egui_demo_lib`、`egui_inspection`、`egui_system_font_provider` 不再出现 |
| 编译 | `quiet.py cargo check --offline --keep-going -p halopdf -p halopdf-ui-egui --all-targets` 的结果：118 个本地 crate 中，84 个编译到了，只有 `craft-ui-contract` 失败，26 个因为依赖它没有编译 |

不依赖 `craft-ui-contract`、又直接用 egui 的 crate 在 0.38 上编译通过：`craft-behavior`、`craft-cloud-ui`、`craft-host`、`craft-keymap`、`craft-quit`、`craft-theme`、`craft-window`、`craft-platform`。

没有编译到的 26 个 crate：`craft` `craft-automation` `craft-browse` `craft-color-ui` `craft-dialogs` `craft-draw` `craft-font-manager` `craft-imaging` `craft-menu` `craft-pages` `craft-print` `craft-review` `craft-text` `craft-theme-store` `craft-ui` `craft-ui-canvas` `craft-ui-panels` `craft-ui-patterns` `craft-ui-shell` `craft-ui-widgets` `craft-update` `halopdf` `halopdf-automation` `halopdf-engine` `halopdf-print` `halopdf-ui-egui`。

## 问题 1：编译错误有多少，来自哪些接口

`craft-ui-contract` 库本身有 122 个错误。这是下限：rustc 遇到无法解析的导入后，用到这些类型的地方不会再报错；这个 crate 自己的测试也没有编译。

| 数量 | 接口（分支补丁号见 egui 分支的 `PATCHES.md`） | 出错文件（`ui-contract/src/` 下） |
|---|---|---|
| 31 | **输入法**：`ImeResetId`、`Event::ImeResetCompleted`/`ImeResetRetired`、`Context::request_ime_reset`、`IMEOutput` 的 `owner`/`context_generation`/`surrounding_text`/`change_cause`/`reset_request` 字段和 `IMEOutput::new`、`output::IMESurroundingText`、`ImeChangeCause`、`ImeEvent::DeleteSurroundingBytes`、`egui::ime_context`、`PlatformOutput::retired_ime_resets`（E21、E22、E32、P7b、`6d518fc7`） | `runtime/egui/fixture.rs` 16，`runtime/egui/ime.rs` 10，`runtime/ime.rs` 3，`primitives/text_input.rs` 1，`contract/editor.rs` 1 |
| 27 | **egui 0.38 的正常变化**：`ColorImage` 的 `size`、`pixels` 改为私有，改用 `size()`、`pixels()`、`pixels_mut()`；不能再用结构体字面量构造，`ColorImage::new` 在长度不对时会 panic | `primitives/textures/store.rs` 5，`primitives/backdrop.rs` 7，`runtime/egui/screenshot.rs` 4，`primitives/textures/limits.rs` 3，`primitives/pointer_art/art.rs` 3，`runtime/egui/clipboard.rs` 2，`primitives/icon.rs`、`primitives/textures/loader.rs`、`testing/pictures.rs` 各 1 |
| 26 | **分支记录与回放**：`RecordShift`、`PassMark`、`PassRecords`、`PassRecordsDiff`、`Context::pass_mark`/`pass_records_since`/`replay_pass_records`、`Fonts::atlas_generation`、`FontCacheRevision`/`cache_revision_and_mark_used`（E36–E40、`dd086c7f`、`93508ec8`） | `runtime/replay.rs` 9，`primitives/sensing.rs` 4，`contract/lazy.rs` 3，`primitives/text.rs` 2，`runtime/egui/areas.rs`、`audit.rs`、`drag.rs`、`inspect.rs`、`lazy.rs`、`mod.rs`、`overlay.rs`、`shift.rs` 各 1 |
| 14 | **从右到左排版**：`Style::right_to_left`、`text::TextDirection`、`LayoutJob::direction`/`halign_min_is_start`、`Glyph::is_rtl`、`UiKind::Grid`（E5、E9、E12、E16、`b377080a`） | `runtime/egui/style.rs` 4，`style/text_measure.rs` 3，`primitives/text.rs` 2，`primitives/content.rs` 2，`runtime/egui/child.rs`、`stack.rs`、`surface.rs` 各 1 |
| 7 | **辅助功能（AccessKit）**：`Context::set_accesskit_focus`、`register_accesskit_parent`（官方是 `pub(crate)`）、`with_accesskit_parents`、`widget_rect_last_pass`（E25、E29、E35、`8a3c5ecb`） | `runtime/egui/access.rs` 5，`runtime/egui/surface.rs` 1，`runtime/egui/widgets.rs` 1 |
| 7 | **图层顺序、焦点、内存**：`Context::set_layer_order`、`Memory::set_focus_surrender`、`Memory::request_focus_with_filter`、`IdTypeMap::insert_temp_boxed`（E28、E31、`34dc5998`、`eba925c5`） | `runtime/egui/areas.rs` 2，`runtime/egui/focus.rs` 3，`runtime/egui/surface.rs` 1，`runtime/egui/memory.rs` 1 |
| 5 | **非拉丁键盘布局的快捷键**：`RawInput::keyboard_layout_is_latin`、`latin_layout_chars`（E19，需要 winit W25） | `runtime/keys/input.rs` 4，`runtime/sampler.rs` 1 |
| 4 | **字体微调**：`FontTweak` 的基线对齐回退字体（E14 `fallback_align`）、`TextFormat::font_features`/`FontFeatures`（OpenType 特性，`e8cd5cb4`） | `fonts/faces.rs` 1，`fonts/stack/fit.rs` 1，`style/text_measure.rs` 2 |
| 1 | **系统深浅色事件**：`Event::SystemTheme`（E33） | `runtime/env/system.rs` 1 |

### 下游（没有编译到，靠逐个名字搜索估计）

| 位置 | 用到的接口 | 处数 |
|---|---|---|
| `crates/ui-egui/src/fonts.rs` | `FallbackAlign::Baseline`（中日韩回退字体落在同一基线，#1676），含单元测试 | 2 处代码 + 测试 |
| `crates/ui-egui/tests/it/control.rs`、`theme.rs` | `Event::SystemTheme` | 3 |
| `apps/halopdf/src/tests.rs` | `egui_wgpu::winit::surface_fit`（E2+E3） | 2 个测试 |
| `craft-text` 测试 `tests/it/editor.rs` | `ImeResetCompleted`、`DeleteSurroundingBytes` | 3 |
| `craft-ui-widgets` 测试 `tests/it/body/memo_view.rs` | `PassRecords`、`pass_mark`、`atlas_generation` | 5 |
| `craft-menu/src/bar.rs`、`craft-ui-panels/src/docking/targets.rs` | `egui::RecordShift` | 2 |
| `ColorImage` 字段（0.38 正常变化） | `.size`、`.pixels` 等 | `crates/ui-egui` 约 62 行 13 个文件；`vendor/craft-libs` 其余 crate 约 154 行 48 个文件 |

`HarnessBuilder::with_context`（E37）在这里没有用到（搜到的 `with_context` 是 craft-keymap 自己的接口）。`apps/halopdf` 直接调用的 winit 接口（`Window`、`Icon`、`raw_window_handle`、Windows 的 `IconExtWindows`）都是官方接口。分支的 `egui_system_font_provider` 本来就是官方 crate（已发布 0.38.1），HaloPDF 没有用它：系统字体由 `ui-contract/src/fonts/system` 自己用 fontique 查找，这部分在 0.38 上没有报错。

`vendor/craft-libs/crates/craft/src/egui_fork.rs` 的 `check_lockfile` 要求锁文件里的 egui 来自分支。仓库里没有地方调用它，换版本时一起删掉即可。

## 问题 2：这些接口做什么，官方有没有替代

### 辅助功能（AccessKit）

官方 egui 0.38 和 eframe 的 `accesskit` 功能本身都能用：控件有节点、名称、角色，macOS 的 VoiceOver 可以读。分支补的是 craft 自己的控件层要用的几个口子：

| 接口 | 用途 | 官方替代 |
|---|---|---|
| `register_accesskit_parent`（E29） | craft-ui 的控件不是 egui 控件，要把自己的节点挂到所在 `Ui` 的节点下面 | 没有公开接口。可以给每个控件用 `ui.interact` 占一个 egui id，让 egui 自己登记父节点，再用公开的 `accesskit_node_builder` 填内容。能做，但每个控件多一次交互检测 |
| `set_accesskit_focus`（E25） | 菜单高亮某一行、但 egui 焦点不在任何控件上时，告诉读屏软件当前项 | 可以改用 AccessKit 的 `active_descendant`，写在菜单节点上 |
| `with_accesskit_parents`、`widget_rect_last_pass`（E35） | 读本帧的父子关系、上一帧的控件位置，供自动化和测试用 | 没有。要自己在 craft-ui 里记录 |
| `describe_for_accessibility` 公开（E23）、滚动条名称（E24）、根节点语言（E17、E18） | 提示文字作为描述；滚动条有名称（WCAG 4.1.2）；读屏软件按界面语言朗读 | 官方没有；E17、E18 HaloPDF 没有用到 |

**会失去的**：上面几项改写前，craft 控件在辅助功能树里的位置和菜单当前项会不对。改写后基本能补上，滚动条名称和界面语言除外。

### 系统字体

官方 0.38 有 `egui_system_font_provider`，HaloPDF 用自己的 fontique 查找，与分支无关，换版本不受影响。受影响的是两个排版补丁：

- **E14 回退字体对齐基线**：中文界面里，回退到的中日韩字体和 Inter 等主字体的行高、度量不同，egui 默认把回退字体的行框居中，所以汉字比旁边的拉丁字母偏高或偏低（#1676）。官方只有 `FontTweak::y_offset_factor`/`y_offset`，可以按每个字体的度量算一个固定偏移来近似；但官方的偏移不会让行变高，大字号下可能被裁掉。
- **OpenType 特性**（`e8cd5cb4`）：按文本段打开或关闭字体特性。官方没有对应接口，只能去掉。

### 中文输入法

官方 egui 0.38 有 `ImeEvent::Preedit`/`Commit`/`DeleteSurrounding`（按字符计）和 `IMEOutput::should_interrupt_composition`；egui-winit 0.38 能把 winit 0.30 的预编辑和提交转过来，拼音在 macOS 上可以打字。但是：

- `DeleteSurrounding` 在 winit 0.30 上不会出现（这个事件只在 winit master 上有），所以 macOS 长按选重音、听写修改、Wayland 输入法替换已有文字都做不了（分支 E21 + W22、W26、W27）。
- craft-ui 的输入法引擎靠分支提供的这几样：可靠的重置编号和完成通知（E32、W24 `Window::reset_ime`：光标移到别的字段时丢弃正在组合的文字，而不是提交到新字段）、预编辑范围（E22）、向输入法提供光标前后的文字（P7b，Wayland）。31 个错误中这一类最多，要在官方接口上重写，并且只能做到“打断组合”，做不到“丢弃不提交”。
- 下面这些 winit 补丁没有接口，换官方版后静默失去，应用里补不回来：
  - macOS：W6 提交流程（某些情况下提交的文字丢失），W7 关闭输入法时丢弃残留的组合，W8 表情面板，W22 直接输入的全角标点（`，`、全角空格）提交、向输入法报告光标位置，W9/W10 韩文。
  - Windows：W18 隐藏系统光标，**搜狗**等输入法靠它定位候选窗口，没有时候选窗不跟着文字；W19 输入法正在用的键（组合中按回车、退格、方向键）不再同时当作应用按键；W3 韩文光标；W36 Alt 码。
  - Linux：X11 的 W5/W20/W21（fcitx/ibus 上下文、越南文乱码），Wayland 的 W2/W27。
- E6：对已有焦点的控件再 `request_focus` 时不打断组合。这是行为补丁，官方会打断。

### 窗口还原

位置和大小的保存、还原由 `craft-window` 的 `restore`（`window.json`）、eframe 的持久化和 `apps/halopdf/src/window_placement.rs`（Windows 上用 Win32 的 `WINDOWPLACEMENT`）负责，用的都是官方接口，换版本后能编译。会失去的是 winit 补丁：

- W4（Windows）：隐藏状态下最大化的窗口在显示前保持隐藏。没有它，还原成最大化的窗口会在第一帧之前闪一下。
- W1（Windows 11）：在不同 DPI 的显示器之间拖动时窗口不再越拖越大。W11（X11）：按服务器 DPI 算缩放。
- W30（Linux）：第一个窗口接过启动器的激活令牌，GNOME 去掉忙碌光标，Wayland 窗口打开时有焦点。
- W12（macOS）：HaloPDF 在 macOS 上用 `with_fullsize_content_view(true)` 隐藏标题栏，自己画标签和功能区。没有 W12，标题栏那一条区域的按下会被系统拿去拖窗口，点不到放在那里的控件（pdfcraft#2347）。这会直接影响 U3（标题栏、功能区）。
- E2+E3（egui-wgpu）：窗口超过显卡最大纹理尺寸（多显示器拼接、8K）时把画布缩到允许的尺寸，初次配置失败时返回错误而不是 panic（pdfcraft#609、#617）。官方 0.38 不处理。应用里可以按 `max_texture_side()` 限制窗口最大尺寸，只能部分代替。

### 其他

| 接口 | 用途 | 官方替代 |
|---|---|---|
| 记录与回放（E36–E40） | craft-ui 把没有变化的区域记下来，下一帧直接回放，不再重新运行（记忆视图）；滚动时平移回放 | 没有。只能去掉记忆视图，每帧都运行。是性能问题，要用 S4 的方法量一量 |
| `set_layer_order`、弹出层跟随父层（E28、E34） | 叠加层的顺序；对话框里弹出的下拉框和菜单留在对话框上面 | 官方有 `move_to_top`、`set_sublayer`，能做一部分，顺序语义不同 |
| `set_focus_surrender`、`request_focus_with_filter`（E31） | 单个控件自己决定点别处时交不交出焦点 | 官方只有全局的 `InputOptions::surrender_focus_on` |
| `keyboard_layout_is_latin`、`latin_layout_chars`（E19 + W25、W23） | 俄文、阿拉伯文、希伯来文布局下 Ctrl+C 等字母快捷键照常可用；macOS“Dvorak – QWERTY ⌘”布局 | 部分：可以退回用 `Event::Key` 的 `physical_key`，但不同布局的结果不一样。中文用户用拉丁布局，基本不受影响 |
| `Event::SystemTheme`（E33） | 系统深浅色变化时作为事件送来 | 官方每帧都有 `RawInput::system_theme`，比较前后两帧即可。容易改 |
| 从右到左（E5、E9、E12、E13、E16） | 阿拉伯文、希伯来文段落的整形和显示顺序，菜单、滚动条等镜像，按字素簇移动光标 | 没有。`craft-i18n` 里有 ar、fa、he、ur 翻译，这些语言的界面会变成从左到右，阿拉伯文字母不连写 |
| 行为补丁 | 文档缩放时程序设置的滚动位置不往回弹（本地 ScrollArea 修复，对 PDF 缩放很关键）；快速拖动时按下点在哪就给哪个控件（E26）；工具栏按钮能读到之前的选区（#8763）；按键松开和按下配对（P7）；Wayland 剪贴板和 PRIMARY（E4）；`TextEdit` 不裁掉越出行高的字形（E8） | 没有接口，编译器发现不了，靠 `ui-egui` 的测试和手工检查 |

## 问题 3：工作量和会失去的功能

### 工作量（粗估，不含等编译排队的时间）

| 步骤 | 内容 | 估计 |
|---|---|---|
| 1 | `ColorImage` 等 0.38 接口变化，约 27 + 62 + 154 行，机械替换；构造处先检查长度，不能 panic | 1 天 |
| 2 | 系统深浅色、非拉丁快捷键、字体基线：退回官方接口 | 1–2 天 |
| 3 | AccessKit 和图层、焦点：用占位交互登记父节点，用 `active_descendant`，图层改用 `set_sublayer` | 3–4 天，辅助功能树要重新核对 |
| 4 | 去掉从右到左（或接受这些语言界面不正确） | 1–2 天 |
| 5 | 去掉记录与回放，改成每帧运行；量翻页和大界面的帧时间 | 3–5 天，性能可能变差 |
| 6 | 在官方 `ImeEvent` 上重写 craft-ui 的输入法引擎，在 macOS 上手工测拼音、日文、韩文 | 5–8 天 |
| 7 | 26 个下游 crate 继续编译、修错，修复 `ui-egui` 与 `vendor/craft-libs` 测试中的行为回归（测试基线 9345 个） | 未知；按这次的分布估 1–2 周 |

合计约 **4–6 周**。而且 macOS 以外平台的输入法和窗口问题在本机验证不了。

### 会失去、应用里补不回来的功能

1. macOS：隐藏标题栏后标题栏区域的点击（W12），直接影响 Office 式标题栏。
2. 输入法：macOS 全角标点和提交流程（W6、W22），长按重音和听写修改（W22、W26），丢弃而不提交组合（W24）；Windows 搜狗候选窗口位置（W18），组合中的回车和方向键被应用当成快捷键（W19）；Linux 的 fcitx/ibus 修复。
3. 窗口：Windows 还原最大化窗口时闪一下（W4），混合 DPI 拖动（W1），Linux 启动忙碌光标和焦点（W30），超大窗口时 wgpu 崩溃（E2+E3，只能部分代替）。
4. 从右到左语言的界面。
5. 记忆视图的性能。
6. 非拉丁键盘布局的快捷键（只能部分代替）。
7. 编译器看不到的行为修复：缩放滚动位置、快速拖动、选区动作、按键配对、Wayland 剪贴板。

## 建议

1. 继续固定分支提交，不换。
2. `ui-contract` 是唯一的 egui 接入点：分支接口全在这里，以后换版本只改这一处。
3. 把标为 upstreamable 的补丁（E23–E35 等）和已有上游 PR 的 winit 补丁继续往上游提，缩小差异。
4. egui 改用 winit 0.31 后再做一次这个试验：winit master 已经有 `Ime::DeleteSurrounding`、W1、W2、W6 的修复，那时 IME 和窗口部分的代价会小很多。

## 分支与上游的差异（参考）

读的是 `~/.cargo/git/checkouts` 里的分支源码及其 `PATCHES.md`，两者都是 MIT/Apache-2.0。

| | 基线 | 提交数 | 改动 |
|---|---|---|---|
| egui 分支 `f5025284` | 上游 `0.37.0`（`841a328b`） | 130 | 122 个文件，+35,104 / −1,290；其中 egui +13,105，egui-winit +12,833（剪贴板桥 2,805、输入法周边文字 1,997），epaint +5,020，eframe +3,880（大半是 web） |
| winit 分支 `0dfcec0e` | 上游 `v0.30.13`（`e9809ef5`） | 61 | `src` 60 个文件，+18,065 / −408 |

## 没能确定的

- 26 个下游 crate 的实际错误数：它们依赖 `craft-ui-contract`，不让它先编译通过就看不到。上面的下游表是按名字搜索估的。`craft-ui-contract` 的 122 个错误也是下限。
- 行为回归：没有跑任何测试。
- 输入法和窗口补丁在官方版上的实际表现：本机只有 macOS，也没有手工试拼音输入；Windows 和 Linux 部分只能依据补丁说明。
- 工作量是按错误分布粗估的。
