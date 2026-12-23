# 待办清单

已经发现、还没安排的问题和新需求。用户中途提的需求先记在这里，说“现在做”才插进当前任务。
会丢数据或损坏文件的不留在这里，直接进可靠性线的问题表。

## 要用户决定

- Windows 安装包还用 ArtCraft 的目录和 Launcher 安装策略，`halopdf.wxs` 的 `ARPURLUPDATEINFO` 指向 getartcraft.com。改了可能影响已装版本的升级。
- 建 GitHub 仓库和发布（A1 的字体、模型下载要用到）。

## 可靠性，要核实

- 书签名超过 255 字节时的处理。
- `crates/redact/src/verify/`（只有测试用）把清除过的 JPEG 图片报成“没有清除”，因为它不解码 JPEG。
- `craft-jpeg` 和 `craft-atomic` 在 `vendor/` 里，它们自己的测试（包括涂黑用的 `clear`、清理保存残留的 `remove_abandoned`）不进全量测试；涂黑模块和 `apps/halopdf` 里有对应的测试。并入 `crates/` 时一起解决。
- `craft-atomic` 的测试 `private_staging_preserves_existing_modes_after_callback` 在这台 Mac 上失败，和我们的改动无关：文件权限只有“写”（0200）时，读不到扩展属性，保存被拒绝，原文件不变。
- 保存中断的临时文件只在再次保存同一个文件时清理；之后不再保存的文件，残留会一直在。
- 本机没有合适的中文字体时，新加的中文仍是内置的霞鹜文楷；`craft-fonts` 里的思源黑体超过内置大小上限，没有编进去。
- 粗于 4 磅的线被涂黑框盖住中心线时，框外那半边线宽也会删掉；平铺图案和网格渐变填充的图形整个删除。都计入 `paths_lost`。
- `write_result` 遇到失效的符号链接。
- 解除置顶（`Unpin`）问题的根本原因。
- 带自定义计算脚本的表单字段不再重算（F3 之后的行为变化）：打开这种文件时有没有告诉用户。
- 改字时，这几种情况仍会整段重排，字体保留，原来的字距会丢：按回车增减行；希伯来文等从右到左的文字；行与行之间画了底色的段落。
- 两端对齐的行改短后，右边空出一点，不重新撑满。
- `cargo xtask demo-pdf` 和 `cargo xtask models` 缺文件时会自己下载，要改成先问（同 `scan-quality` 的 `--fetch`）。
- 恢复副本在界面线程上写：32 MB 的文件每次约 0.4 秒（调试版），很大的文件编辑中会顿一下。
- 扫描件改字：画质评测里 Source Sans 的误差是 .808（旧仓库 .478），因为内嵌字体里有一款更像它；肉眼看不出毛病。刚打开一行、还没读完时在对话框里点确认，界面仍会等一下。`xtask/src/web.rs` 还提到已删的浏览器版识别。
- 打开涂黑确认框时，`redaction_losses` 在界面线程里试算一遍；几千页的文件界面会卡几秒。
- 别的软件用更新删掉的内容不再显示（`2c480ab`）；但交叉引用表坏了、靠扫描整个文件重建时，分不出哪些是删掉的，仍会显示。
- 显示（hayro）仍会画出相邻对象的内容；对象流里完全空的对象和别的对象共用位置时，先列出的仍会得到对方的内容。
- 打开完好大文件比 lopdf 时多用约 25 MB 内存，原因没查。
- 重写前的检查还查不到：图形里再引用的图片、蒙版、底纹；批注的外观读不出（画面上看不到，没有提示）。许多页共用同一份资源时，一张坏图会让每一页都算损坏，这时“删掉那一页”解决不了，只能普通保存。

## 界面

- 漏翻的中文：清单和脚本在 `dist/state/untranslated.txt`，界面 339 条、引擎 131 条、组件库 1271 条（组件库没有核对会不会显示）。
- 组件库自己的测试有 3 个旧失败，不在全量里：`bar::a_disabled_submenu_is_greyed_and_does_not_open`、`collection::drops::a_lists_copy_keys_pick_the_key_that_copies_its_rows`、`buttons::a_ribbons_stacked_buttons_share_one_height_and_one_first_line`。
- 右侧面板的内容被截断。
- 快速工具栏用键盘到不了。
- 功能区标签不切换模式。
- 菜单栏模型每帧重建，约占一帧的 11%。

## 清理

- `deny.toml` 的注释还提到 craft-ai-integrations；`vendor/craft-libs/Cargo.lock` 还列着 vectorcraft 的包。
- `crates/audit` 已没有入口。
- 个别注释和 parity 说明还提到 F3 删掉的工具。
- 没有用到的依赖：`log`（platform）、`egui_extras`（ui-egui）。
- Linux、Windows 专用代码和打包脚本没在本机验证。
- 5000 页的文件整理页面每次约 1.7 秒：写出的文件每次都重新检查一遍全部页面（`refresh_with_indexes` 里的 `inspect`）。这是防止写坏文件的检查，要提速得先想好怎么只检查改到的部分。
- 复制、提取、合并带签名的页面时，签名变成普通图章（R2 第 11 项），界面上还没有提示。界面线有空时在这几个操作后说明一句。
