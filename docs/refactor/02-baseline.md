# 测试基线

基线来自改名后的代码（提交 `c9b1b91`），共 73 个测试程序：9345 通过，302 失败，34 忽略。
失败清单在 [data/baseline.json](data/baseline.json)。

跑的时候带上了 OCR 模型、craft-fonts 字体和 craft-i18n 翻译。比较前必须设置 [01-rules.md](01-rules.md) 里的同一组环境变量，否则缺输入的测试会失败或被跳过，结果没有可比性。

## F0 合并后（2026-12-21，提交 `bf4af64`）

全量 9717 通过，0 失败，34 忽略；基线的 302 个失败全部消失（300 个修好，2 个随被删的旧界面测试一起去掉）。
从此 `compare.py` 默认和 [data/latest.json](data/latest.json) 比较：任何失败都算新失败。

## F3 合并后（2026-12-22，提交 `4246660`）

65 个测试程序：7984 通过，0 失败，34 忽略。F3 删掉 849 个测试函数，全部在 [data/f3-deleted-tests.txt](data/f3-deleted-tests.txt) 里（用两次提交的源码重新核对过）。

从这次起 `latest.json` 记录每个测试的名字和状态。`compare.py` 遇到下面任何一种都返回 1：测试失败；基线里的测试消失或变成忽略；
测试程序没跑、没跑完；测试在重启前失败、重启后才通过。有意删掉的测试写进 [data/deleted-tests.txt](data/deleted-tests.txt)：程序、测试名（整个程序写 `*`）、原因，用制表符隔开。
移动或改名的测试也要写。更新基线后这份清单清空，历史看 git。
上面"系统中文字体"一节的规则已定：系统字体只用于屏幕显示，写进 PDF 的中日韩文字按语言用 craft-fonts 字体（`docs/editing-existing-text.md`）。

## 跑全量测试并比较

结果放在 `dist/`，不放 `/tmp`。

```bash
mkdir -p dist/full && docs/refactor/tools/quiet.py cargo test --workspace --offline --no-run --message-format=json > dist/full/tests.json
```

```bash
docs/refactor/tools/quiet.py python3 docs/refactor/tools/runtests.py "$PWD" dist/full/tests.json dist/full/run 2
```

```bash
python3 docs/refactor/tools/compare.py dist/full/run/results.json
```

通过并合并后更新基线：

```bash
python3 docs/refactor/tools/compare.py dist/full/run/results.json --accept <提交号>
```

最慢的是 `ui-egui` 的 `it`，它先单独运行，用满允许的线程，然后其余程序两个两个地跑。整套要放到后台跑。中途被打断时，用同一个结果目录再运行一次：同一份程序里已经通过的测试会跳过。

## 302 个失败的原因

| 位置 | 数量 | 原因 |
|---|---|---|
| `ui-egui` 的 `it` | 278 | 大多是界面改版后，测试还在找旧的按钮、文字和位置。F0 处理 |
| `edit` 单元测试 | 11 | 8 个由系统中文字体引起（见下），3 个待查 |
| `ui-egui` 单元测试 | 7 | 5 个是点图片时的等待逻辑（`image_pick`），`marks_ui`、`open_worker` 各 1 个待查 |
| `automation` | 3 | 1 个由系统中文字体引起；`action_failures` 的 2 个是该失败的水印没有失败，待查 |
| `edit` 的 `it`、`annot`、`render` | 3 | `render` 的由系统中文字体引起；另两个待查 |

**系统中文字体**：旧仓库提交 `3cab43c0d` 让编辑优先使用 macOS 自带的中文字体。设置 `HALOPDF_SYSTEM_FONTS=0` 后，上面 10 个测试通过，所以原因已确认。
有的测试要求用 craft-fonts 的日文字体，却得到了冬青黑体；有的要求拒绝画不出的字，现在能画了。处理时先定规则：日文、韩文应优先用对应语言的字体，再决定改代码还是改测试。

其余写"待查"的，关掉系统字体后仍然失败。它们多数也在检查"画不出的字要拒绝"，但原因没有确认，处理前先看失败信息。

`ui-egui` 的 `it` 里有 4 个失败是装上字体和模型后才出现的，单独重跑也稳定失败：德语和日语的切换标签、立陶宛语日历、阿拉伯语文字重新输入。

## 其他检查的现状

| 检查 | 结果 |
|---|---|
| `cargo check --workspace --all-targets` | 通过 |
| `cargo fmt --all --check` | 通过 |
| `cargo xtask layers` | 通过 |
| `cargo xtask parity` | 通过 |
| `cargo xtask assets` | 通过 |

## 可达性数据

- [data/dead-files.txt](data/dead-files.txt)：883 个文件、149,652 行，没有任何代码被用到（行数、路径）。
- [data/reach-by-crate.json](data/reach-by-crate.json)：每个 crate 的行数：`live` 用到，`dead` 编译了但用不到，`disabled` 被功能开关关掉，`platform` 其他平台专用，`test` 测试。

数据来自 macOS 上的桌面程序和命令行。Windows、Linux 专用代码不在"死代码"里，但也没有被验证。它只是线索，删除以编译和测试通过为准。
