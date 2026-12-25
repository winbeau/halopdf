# 出了问题先看哪里

## 文件都放在哪

在 Mac 上，都在 `~/Library/Application Support/HaloPDF/`：

| 名字 | 是什么 |
|---|---|
| `logs/halopdf.log` | 这次运行的日志。上一次的是 `halopdf.1.log`，再上一次是 `halopdf.2.log`。同时开第二个 HaloPDF 时，它写 `halopdf-<进程号>.log` |
| `config.toml` | 设置、最近文件、签名和印章。`config.toml.bak` 是上一份；坏了的会改名成 `config.broken-<时间>.toml` |
| `Recovery/` | 没保存的改动，每份是一个 `.pdf` 加一个同名的 `.json` |
| `Unfinished saves/` | 正在写文件时留的记号，用来清理被打断的保存 |
| `Office/Work/` | 交给 PowerPoint 转换的临时副本 |
| `Digital IDs/` | 在 HaloPDF 里新建的数字证书（`.p12`） |
| `Dictionary/` | 识别文字时加进词典的词 |

设了 `HALOPDF_CONFIG_DIR` 时，设置和 `Recovery/` 在那个文件夹里，日志仍在上面的位置。

**看日志**：

```bash
grep -E 'WARN|ERROR|internal error' ~/Library/Application\ Support/HaloPDF/logs/halopdf*.log
```

要更详细，从终端启动，并把级别调高：

```bash
RUST_BACKTRACE=1 RUST_LOG=debug dist/release/app/HaloPDF.app/Contents/MacOS/HaloPDF 文件.pdf
```

**怀疑是设置的问题**：用一个空的设置文件夹试。这样正常，就是设置的问题。

```bash
HALOPDF_CONFIG_DIR=/tmp/halo-clean dist/release/app/HaloPDF.app/Contents/MacOS/HaloPDF 文件.pdf
```

设置和日志里有文件路径、作者名，发给别人之前先看一遍。

## 程序打不开，或者窗口是空白的

看日志里 `halopdf::startup` 的几行，它们记着启动走到了哪一步、用了多少毫秒。
显卡启动不了时，日志里有 `didn't start`，程序会自己改用 OpenGL。也可以直接指定：

```bash
HALOPDF_RENDERER=gl dist/release/app/HaloPDF.app/Contents/MacOS/HaloPDF
```

## 程序崩溃了

1. 重新打开，会问“要恢复未保存的文档吗？”。最多丢最后 60 秒的改动。
2. 日志里找 `internal error`，后面是出错的源文件和行号。
3. 提示“操作没有成功：内部错误使它中断”而程序还在：那一步没做成，未保存的改动已经写进 `Recovery/`，可以接着用。

恢复出来的文档第一次保存会问存到哪里。没出现恢复提示，就直接打开 `Recovery/` 里的 `.pdf` 看看，它是完整的 PDF；
不过它可能还带着已经删掉的页，不要直接拿去发给别人。

## 文件打不开

先看提示里写的原因。

| 情况 | 怎么办 |
|---|---|
| 要密码 | 打开密码和权限密码都可以 |
| “文件是空的”，或者其实是网页、图片 | 重新下载或换个来源 |
| 证书加密的 PDF | 不支持 |
| 动态 XFA 表单，只看到一页提示 | 不支持 |

想知道文件坏在哪里：

```bash
cargo run -p halopdf-cos --example cosinfo -- 文件.pdf
```

它会列出版本、几次更新、做过哪些修复、文件尾、加密方式。

## 打开了，但改不了

- 页面上方有“其安全设置限制了部分更改”：点“解锁…”，输入权限密码。
- 提示会让签名失效：签过名的文件只能追加改动，不能涂黑、清理、改密码。要做这些，先另外留一份原件，再用没签名的版本改。
- “改文字”不起作用：见 [guide/editing-text.md](guide/editing-text.md) 的“做不到的”。
- 整份文档只读：`文档属性 › 高级 › 修复日志` 里有原因。

## 保存被拒绝

HaloPDF 宁可不写，也不写出会丢内容的文件。

| 提示 | 意思 | 怎么办 |
|---|---|---|
| “有内容无法读取” | 有些页、图片、批注读不出，重写会丢掉它们 | 直接保存到原文件会保留它们。确定不要了，才选“舍弃这些内容并保存” |
| 某一页的内容读不出 | 重写后这一页会变空白 | 删掉那一页再存，或保存到原文件 |
| 文件在磁盘上变过 | 打开之后，别的程序改了它 | “另存为…”留下两份；“仍然保存”会盖掉新版本 |
| 没有权限、磁盘满、磁盘只读 | 系统拒绝写入 | 换个位置另存。原文件没有动过 |

文件旁边出现 `.` 开头、`.craft_tmp` 结尾的文件，是保存到一半被打断留下的。下次启动后会自动清掉一天没动过的，也可以手工删。

## 显示不对

1. 先看页面上方和状态栏有没有提示，比如“有一部分内容没有显示”。
2. 用“预览”打开同一个文件。两边都不对，是文件的问题。
3. 只有 HaloPDF 不对：换一个缩放比例看是否变化，再用下面的“重现”一节把那一页单独截下来。
4. 批注、表单域不对而页面内容对：看是不是隐藏了批注，或者图层关掉了。

渲染的代码在 `crates/render`、`crates/interpret`、`crates/raster`。

## 字体不对

- `文档属性 › 字体` 看这个字体是“已嵌入”还是“未嵌入（用其他字体代替）”。没嵌入的，每台电脑显示都可能不同。
- 改完字以后字体变了：文件里的字体常常只带用过的字，新加的字要从别处补。提示里会写用了哪个字体。装上原来的字体再改，就会用它。
- 界面里的中文是方块：编译时没有 craft-fonts，又关了系统字体。
- 填表后有的字显示成 `?`：哪种字体里都没有这个字，填的时候会提示是哪个。值已经存好了。
  trial.19 和更早的版本存下的 `?`，重新填一次就好。

## 打印的尺寸不对

1. “打印”对话框的“缩放与版面”选“实际大小”。默认的“适合纸张”会缩放。
2. 看“纸张与方向”的纸张是不是打印机里放的那种。
3. 打印机自己也可能缩放：点“打印机属性”检查。
4. 用“存储为 PDF…”存一份，量那份的页面尺寸。对的话，问题在打印机一侧。
5. 图案、透明效果、字印漏了：在“更多选项”里打开“作为图片打印”。

## PPT、Word、Excel 转换失败

PPT 用本机的 PowerPoint 转，没装就用 LibreOffice。Word 和 Excel 都用 LibreOffice。

| 提示 | 怎么办 |
|---|---|
| 不允许控制 PowerPoint | 系统设置 › 隐私与安全性 › 自动化，允许 HaloPDF 控制 PowerPoint |
| PowerPoint 不能存进工作文件夹 | PowerPoint 会弹出要求访问文件夹 `Work` 的窗口：点“选择…”，再点“授予访问权限”。只问一次 |
| 超时没有响应 | 切到 PowerPoint，看它是不是在等你回答什么；处理后点“重试” |
| 在 PowerPoint 里有没保存的更改 | 先在 PowerPoint 里保存 |
| 打开它需要密码 | 另存一份不带密码的再转 |
| 没有安装能转换它的程序 | 装 LibreOffice。装在别处时用 `HALOPDF_SOFFICE` 指明 |

PowerPoint 最多等 300 秒，LibreOffice 最多 120 秒。不开界面单独试一个文件：

```bash
cargo run -p halopdf-create --example office_to_pdf -- /tmp/out 文件.pptx
cargo run -p halopdf-create --example office_to_pdf -- --libreoffice /tmp/out 文件.docx
```

不加 `--libreoffice` 时，PPT 只用 PowerPoint，不会换成别的；Word 和 Excel 仍用 LibreOffice。

## 用一个文件重现问题

先复制一份再试，下面的命令都不会写原文件。

**整个流程走一遍**，每一步报告成功、拒绝还是失败：

```bash
cargo run -p halopdf-engine --example acceptance -- 文件.pdf /tmp/out [密码]
```

输出一行一步：步骤名、`ok` / `refused` / `FAILED`、毫秒、说明。存出来的文件都在 `/tmp/out`。

**不开窗口截一张界面图**：

```bash
cargo run -p halopdf-ui-egui --example shot -- /tmp/shot.png 文件.pdf --page 3 --size 1440x900
```

`--run <命令>`、`--click x,y`、`--type 文字` 能重放操作，写法在 `crates/ui-egui/examples/shot.rs` 开头。

**导出成 Word 和 PPT 的结果**：

```bash
cargo run -p halopdf-engine --example export_office -- /tmp/out 文件.pdf
```

找到原因以后，先写一个会失败的测试再改。测试用的 PDF 用 `halopdf-testkit` 拼出来，不要把真实文件放进仓库。
