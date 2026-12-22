# 测试基线

基线来自改名后的代码（提交 `c9b1b91`），共 73 个测试程序：9345 通过，302 失败，34 忽略。
失败清单在 [data/baseline.json](data/baseline.json)。

跑的时候带上了 OCR 模型、craft-fonts 字体和 craft-i18n 翻译。比较前必须设置 [01-rules.md](01-rules.md) 里的同一组环境变量，否则缺输入的测试会失败或被跳过，结果没有可比性。

## F0 合并后（2026-12-21，提交 `bf4af64`）

全量 9717 通过，0 失败，34 忽略；基线的 302 个失败全部消失（300 个修好，2 个随被删的旧界面测试一起去掉）。
从此 `compare.py` 默认和 [data/latest.json](data/latest.json) 比较：任何失败都算新失败。每次合并后跑完全量，用新结果更新它。
上面"系统中文字体"一节的规则已定：系统字体只用于屏幕显示，写进 PDF 的中日韩文字按语言用 craft-fonts 字体（`docs/editing-existing-text.md`）。

## 跑全量测试并比较

```bash
docs/refactor/tools/quiet.py cargo test --workspace --offline --no-run --message-format=json > /tmp/halo-tests.json
```

```bash
docs/refactor/tools/quiet.py python3 docs/refactor/tools/runtests.py "$PWD" /tmp/halo-tests.json /tmp/halo-run 2
```

```bash
python3 docs/refactor/tools/compare.py /tmp/halo-run/results.json
```

最慢的是 `ui-egui` 的 `it`，约 6 分半。整套要放到后台跑。`compare.py` 在出现新失败、或有测试程序中途崩溃时返回 1。
删除功能后，被删的测试程序会列在"binaries not run"里，属于正常。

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
