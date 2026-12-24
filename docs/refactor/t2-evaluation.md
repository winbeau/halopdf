# T2 第一步：hayro 与 vello 官方版评估

结论：**hayro 六个 crate 换不了官方版，改写成自己的代码；vello 换官方 0.5。**
改写从现在带补丁的 0.7 代码出发，先原样搬、再删，不从官方 0.10 重新移植。

试验状态在提交 `0164d9a`（只改依赖声明，**不要合并**）。

## 哪些是实测，哪些不是

| 内容 | 依据 |
|---|---|
| 版本、依赖关系、许可证 | 实测：crates.io 索引与发布包 |
| 补丁行数、标记数、测试数 | 实测：发布包与本地副本逐文件比较，脚本统计 |
| "官方已修""官方没有" | 读过官方 0.10 源码中对应的位置，没有运行 |
| 缺失接口的数量 | 按名字静态比对，**不是编译错误数** |
| 编译错误数、失败测试数、像素差异、速度 | **没有测**，见最后一节 |
| 工作量 | 估计 |

编译排队两次：第一次等了 23 分钟，因离线缺包而退出；第二次没排到，应用就退出了。
结论不依赖编译结果，所以按优先级要求没有再排。

## 版本

- hayro 0.10.0 要求 `vello_cpu ^0.4`，所以走官方 hayro 时用不上 vello 0.5。渲染层是自己的代码时才能直接用 0.5。
- 都是 Apache-2.0 OR MIT。
- 官方 `hayro-interpret` 固定打开 `hayro-syntax` 的 `unsafe` 功能，关不掉。现在的副本没有打开它。
- `hayro-font`、`hayro-interpret`、`hayro` 的接口都直接用 `hayro-syntax` 的类型。解析层一旦是自己的，后三个也必须是自己的。

## 补丁规模（实测）

与同版本官方发布包相比，只算 `src/`：

| crate | 新增行 | 删除行 | 补丁标记 |
|---|---:|---:|---:|
| hayro | 3,077 | 315 | 152 |
| hayro-interpret | 8,700 | 752 | 558 |
| hayro-syntax | 7,524 | 745 | 245 |
| hayro-jbig2 | 2,081 | 1,619 | 83 |
| hayro-cmap | 450 | 41 | 27 |
| hayro-postscript | 183 | 73 | 3 |
| vello_cpu | 70 | 12 | 9 |
| vello_common | 283 | 5 | 13 |

hayro 六个合计新增约 2.2 万行（含测试），vello 合计 353 行。这就是两者结论不同的原因。

## 按原因归类

### 1. 接口变化

官方 0.10 重写了主要接口，不是改名：

- `Device`：`draw_glyph` 变成 `draw_glyph_run`；`set_soft_mask`、`set_blend_mode` 取消，改为随绘制参数传入；`pop_clip_path`、`GlyphDrawMode`、`PathDrawMode` 取消。我们有 14 处 `Device` 实现要改：文字提取 1 处，测试 13 处。
- `hayro::render_into`：从写入缓冲区改为画到 `vello_cpu::RenderContext`，`RenderSettings` 的字段全部不同。
- `hayro-jbig2`：`Image`、`Decoder` 换成 `Page`、`PageBitmap`。

### 2. 只有补丁里才有的接口

我们的代码和测试用到 **50 个**官方没有的名字（人工去掉重名后的下限；另有 `hide_comments`、`preview` 等设置字段）。正式代码里用到的主要有：

- 打开文件：`DecodeLimits`、`Cancellation`、`new_with_password_limits_and_cancel`、`rebuilt_unlinked_update`
- 显示控制：`ocg_overrides`、`annotation_overrides`、`appearance_overrides`、`hide_comments`、`preview`、`cancelled`
- 渲染：`ColorReplacement`（阅读配色）、`max_coverage`、`x_offset`/`y_offset`
- JBIG2：`charge_reading`、`decode_within`

最后一项影响最大：它在 `craft-stream-codecs` 的正式代码里，而 `cos` 依赖它。所以 `annot cos create edit forms organize` 的**正式代码**也会断，不只是它们拿来对照的测试。
这几个 crate 自己只用 `Pdf::new`、`new_with_password`、`pages` 等，官方版仍有这些。

### 3. 官方已修，补丁可以去掉（确认 12 处）

| 位置 | 内容 |
|---|---|
| vello_cpu | 不可分离混合把灰色画黑（vello#2000） |
| vello_common | 求裁剪交集时从共同的首行开始 |
| hayro-syntax | 对象嵌套深度上限（官方 512，我们 64） |
| hayro-syntax | `stream` 与换行之间有空格 |
| hayro-syntax | 旧加密的密钥长度越界 |
| hayro-syntax | 交叉引用流的零宽度条目 |
| hayro-cmap | 二进制 `usecmap` 自引用 |
| hayro-postscript | 一长串 `<<` 递归溢出 |
| hayro-font | `/ToUnicode` 写成 `Identity-H` 名字 |
| hayro-font | `/ToUnicode` 用 `cidrange` 写 |
| hayro-interpret | `/Indexed` 的 `hival` 超过 255 |
| hayro | 轴向、径向渐变直接用原生渐变 |

### 4. 官方没有（确认 23 处，只是抽查）

| 补丁 | 对应测试（`crates/render`） |
|---|---|
| 解压上限 256 MiB。官方解压循环不设上限，压缩炸弹会耗尽内存 | `decompression_bombs_stop_at_the_stream_limit` |
| 渲染中途取消 | 没有逐一对应 |
| JBIG2 整页共用的工作量上限 | `jbig2_decoding_work_is_counted_item_by_item` 等一组 |
| 覆盖量上限（vello 补丁 1、2） | `coverage_budget.rs` |
| 独立与挖空透明组（hayro 22、26） | `knockout_backdrop.rs`、`fill_stroke_knockout.rs` |
| DeviceCMYK 组内混合（27 与 70） | `isolated_cmyk_groups.rs` |
| `/DefaultGray`、`RGB`、`CMYK`（#3018） | `default_colour_spaces.rs` |
| 图层表达式 `/VE`（40） | `visibility_expressions_decide_what_a_membership_dictionary_shows` |
| 批注 NoRotate（59） | `no_rotate_notes_stay_upright_at_their_corner_on_rotated_pages` |
| 没有外观的高亮 | `highlights_without_an_appearance_are_drawn` |
| 图层、批注、外观的显示覆盖 | `widget_appearance_states` 等 |
| 阅读配色 | `reading.rs` |
| 只渲染页面的一块区域 | `stitched_render_partitions_match_a_whole_render` |
| `/ActualText` | `text/tests.rs` |
| `/UserUnit` | `raw_crop_unit_floor_preserves_nearly_zero_fallback` |
| 没有 MediaBox 时按 Letter（44） | `a_page_without_a_media_box_is_letter` |
| `/Prev` 写成引用（#2400） | 没有逐一对应 |
| 密码的 PDFDocEncoding 与 SASLprep（14、16） | hayro-syntax 自带测试 `aes256_passwords_open_as_typed_and_in_their_saslprep_form` 等 |
| `post` 版本字节颠倒（49） | `a_font_whose_post_version_has_swapped_halves_is_still_used` |
| `loca` 格式标错（83） | `truetype_loca_format.rs` |
| CMap 坏条目只跳过，不丢整张表 | `a_to_unicode_cmap_reads_its_mappings_past_a_token_it_cannot_parse` |
| 字符串八进制溢出 | hayro-postscript 自带测试 |
| 描边轮廓出现 NaN 时修复。官方丢掉整条线 | `stroke_geometry.rs` 等 |

其中 4 处能在外面补：区域渲染（传变换）、`/ActualText`（官方把属性字典交给 `Device`）、覆盖量估算、描边修复。
其余大多在解析器和解释器内部，外面包一层够不着。

### 5. 行为不同

- 没有 MediaBox 的页面：官方 A4，我们 Letter。
- 官方默认开启字形微调和字形缓存，小字的像素会变。
- 指令的操作数：官方最多 33 个，我们 256 个。
- 自我引用的表单：官方画到第 50 层，我们只画一次。
- JBIG2：官方默认限制 1 GiB 内存，不限制计算量。

### 测试

`halopdf-render` 共 932 个测试，全部依赖它的库，换官方版后库编译不过，**一个都跑不了**。所以没有失败数。能给的两个数：

- 131 个测试的代码或注释点名了某个 hayro/vello 补丁。
- 再加上测试体里直接用到缺失或已变接口的，共 159 个。它们最可能受影响，但不等于会失败。

## 三条路

| | 工作 | 判断 |
|---|---|---|
| A 直接用官方版 | 改接口，并放弃第 4 类功能 | 不可行：丢功能，恶意文件的防护变弱，违反"不删、不放宽测试" |
| B 官方版加一层 | 自己写 `Device` 渲染器，其余用官方 | 不可行：hayro-syntax 与 hayro-interpret 约 1.6 万行补丁在内部。官方若都接受才行得通 |
| C1 自己的模块，从 0.10 出发 | 把约 2 万行补丁移植到重写过的架构 | 可行但不建议：像素和速度全面变动，出错难定位 |
| **C2 自己的模块，从现有代码出发** | 搬移、删减、去掉 `unsafe` | **建议** |

### 建议的步骤

1. **原样搬**：hayro、interpret、syntax、cmap、postscript 合成 `crates/pdf-render`，像素应逐字节不变。单独提交。
2. **删减**：去掉 HaloPDF 没用到的印刷功能。`plate`、`ink_sink`、`CmykSimulation`、`set_overprint`、`with_inks` 在 `crates/` 里没有任何引用。`Craft patch (CMYK masks)` 借用 plate 的代码画亮度蒙版，要保留那部分。
3. **去掉 `unsafe`**：只有一处默认会编译，`page.rs` 页缓存里的 `transmute`，要改成别的所有权写法。`unsafe` 功能下的代码直接删。
4. **换 vello 0.5**：单独提交，做像素比对。描边修复和覆盖量估算移到我们的渲染器里，在调用 vello 之前做。
5. 对照测试的 `hayro-syntax` 改用官方版作 dev-dependency。它不再与我们的解析器同源，对照反而更可信；少数依赖补丁宽容度的断言要逐个看。
6. 0.10 的改进（字形缓存、提速）以后按测量结果逐项参考。

**"合并成一个 crate"要有两个例外：**
- JBIG2 解码在 `cos` 下层被用到，应放进编解码 crate（与 W3 一起），否则 `cos` 要依赖整个渲染器。
- 内容流分词器被 `halopdf-content`（第 2 层）使用，而 render 在第 3 层。新 crate 要登记在更低的层。

### 工作量（估计）

- 六个 crate 现有约 5.1 万行非空、非注释、非测试代码，其中字形名和字宽表就约 1.2 万行。它们已经在仓库里，C2 不会增加总行数。
- C2：多数是搬移和删除，新写的不多，主要是页缓存和 vello 的调用层。估计 15 到 25 轮编译加测试。
- C1：约 2 万行要重新对接，估计 60 到 100 轮。
- 时间主要花在编译排队上，没有可靠数据，不给天数。

### 风险

| 风险 | 办法 |
|---|---|
| vello 0.0.8 到 0.5 改变边缘像素 | 与搬移分开提交；用中文、加密、透明叠加、专色、扫描件、损坏文件各一组逐页比较 |
| 覆盖量只能估算，偏严会少画，偏松会超限 | 先测估算误差，再决定；不行就保留 vello 现状并汇报 |
| 扫描页编辑靠像素比对认字体 | 搬入后，换 vello 前后各跑一次画质评测 |
| 速度变化 | 换前后用 `crates/render/examples/page_timing.rs` 对比 |
| 六个副本自带的约 580 个测试不属于根工作区，不在测试基线里 | 搬移后先跑一遍，得到它们自己的基线 |
| 以后要自己跟进上游修复 | 每次 hayro 发布时看一遍更新记录 |

## 没能确定的

- 编译错误的确切数量。需要时在提交 `0164d9a` 上运行：
  `quiet.py cargo check --offline --keep-going -p halopdf-render --all-targets`。
  `craft-pdf`、`craft-stream-codecs` 会先失败，上层的错误要等它们改好才看得到。
- 换官方版后会失败多少测试、像素差多少、快慢如何。
- vello 0.5 单独换上后的像素差异。这是第二步里最值得先测的一项。
- 其余几百处补丁官方有没有修。第 3、4 类只核对了 35 处，没有逐个标记对照。
- 官方 `hayro-syntax` 作对照时，`annot cos content create edit forms organize` 有多少断言会变。

## 第一步做完后（2026-12-23）

建议的步骤里，第 1、3 步已做完，只是没有合成一个 crate：JBIG2 和内容流分词器要在更低的层，六个各留一个。
第 2 步（删掉印刷功能）、第 4 步（换 vello 0.5）、第 5 步（对照测试改用官方版）没做；后两步要下载。

和上面写的不一样的地方：

- `unsafe` 功能不是默认关着的：`hayro-interpret` 的清单固定打开它，所以产品里一直在用 flate2、memchr 和 SIMD。并进来以后只留这一条路。
- 自带测试是 580 个，不是“约 580”；搬过来后只有 `object_sizes` 失败，原因是整个工作区打开了 smallvec 的 `union` 功能，
  类型大了 8 字节。产品里本来就是这样，测试现在按实际布局算出准确的大小。

**逐像素比较的做法**，换 vello 时照用：在 `Pdf` 打开文件的地方临时加几行，把字节存成文件，跑一遍 `halopdf-render` 的测试，得到 2312 份合成 PDF
（42,472 页，覆盖每一种画法）；再写一个小程序，对每页用 `PageRenderer` 画三次（1.5 倍、0.4 倍预览、4 倍的一块）并取文字，各求一个哈希。
换之前和换之后的输出应逐行相同；换 vello 时会有差别，哈希不同的页再出图比较。

**结果**：47,520 页（上面的 42,472 页，加上验收文件和仓库里的 PDF 共 29 份 5,048 页）的画面、文字和警告全部相同。
耗时（调试编译，前后交替各 3 次，电脑空闲）：

| | 之前 | 之后 |
|---|---|---|
| 打开 1300 页的文件（第一次是冷启动） | 881、20、21 毫秒 | 813、21、22 毫秒 |
| 画它的第 1 页，2800 像素宽 | 12、12、12 | 13、12、12 |
| 画 160 页扫描件的第 1 页，2800 像素宽 | 30、30、30 | 28、28、28 |
| 一页中文画 60 次，各种大小 | 126、124、124 | 120、120、119 |

另外单独量了 JBIG2 解码（优化等级 3，新旧两份代码在同一个程序里交替，没有等电脑空闲）：一张 300 dpi 整页，每次取 8 遍的中间值，
之前 36.7、37.5、42.7 毫秒，之后 32.0、31.0、31.6 毫秒，解出的图相同。没有量发布版。

## 第二步做完后（2026-12-24）：vello 换成官方 0.5

`vendor/vello_cpu`、`vendor/vello_common` 已删除。353 行补丁的去向在 `crates/raster/CHANGES.md` 的 vello_cpu 一节：官方已修的 2 处去掉，其余 3 处（覆盖量上限、两种描边修复）
移到 `crates/raster/src/canvas.rs`，在调用 vello 之前做。

**画面**：同一批 47,520 页，每页画三种，494 页有像素变化，文字和警告没有变化。

| 差别 | 页数 | 原因 |
|---|---|---|
| 最多 3 级灰度 | 361 | 抗锯齿、混合、取样的舍入不同。混合改用整数计算，色块整体差 1 级 |
| 1 个像素差 9 级 | 111 | 同一份文件、同一个字：曲线拆成线段的方法不同 |
| 1 像素宽的竖线 | 22 | 图片的取样点正好（或差千分之几像素）落在两个像素的分界上，取左取右都对 |

**0.5 比 0.0.8 差的地方**，都在 `canvas.rs` 里绕开，升级 vello 时要重新看：

- 它按整行合成图层。宽 2800 像素的页面上有几千个小透明组时，比原来慢两倍。
- 图片的取样位置沿整行用 `f32` 累加，放大的 600 dpi 扫描件右端最多偏一个像素，和旁边的图块对不齐。
- 起点正好在场景右边线上的短线，会让它在裁剪时减法越界。用随机路径找到，大约一百万条里有一条。

前两条靠把画布切成 512 × 512 的格子解决，每格一个 vello 场景。格子再窄，字会被切两次；再高，一行格子放不进处理器缓存，都会变慢。

**覆盖量上限**：vello 不告诉我们存了多少，所以画之前先算一个上界。16,329 次页面渲染和三百万条随机路径里，实际存的从没超过它；平均多算七成，最多的一页也只用到上限的六百分之一。
裁剪以前没有上限，现在也算进去。每条路径另算 128，因为 vello 给每条路径留约 500 字节的记录。

**以后比较两次编译的画面**：`dist/t2b/`（工作树 agent-afccccbd2f4486270，不进 git）里有逐像素比较的程序 `page_pixels.rs`、测速的 `page_speed.rs`、恶意文件 `hostile.py`。
