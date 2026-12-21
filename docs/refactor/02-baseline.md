# 测试基线

基线来自改名前的代码（提交 `36e9d84`），共 73 个测试程序：9324 通过，323 失败，34 忽略。
失败清单在 [data/baseline.json](data/baseline.json)。

## 跑全量测试并比较

```bash
cargo test --workspace --offline --no-run --message-format=json > /tmp/halo-tests.json
```

```bash
python3 docs/refactor/tools/runtests.py "$PWD" /tmp/halo-tests.json /tmp/halo-run 3
```

```bash
python3 docs/refactor/tools/compare.py /tmp/halo-run/results.json
```

最慢的是 `ui-egui` 的 `it`，约 6 分半。整套要放到后台跑。`compare.py` 在出现新失败、或有测试程序中途崩溃时返回 1。
删除功能后，被删的测试程序会列在"binaries not run"里，属于正常。

## 323 个失败的原因

| 位置 | 数量 | 原因 |
|---|---|---|
| `ui-egui` 的 `it` | 283 | 大多是界面改版后，测试还在找旧的按钮、文字和位置。F0 处理 |
| `automation` | 13 | 多为缺 OCR 模型；另有 `action_failures` 等几个原因待查 |
| `edit` | 10 | 与缺 craft-fonts 字体有关，部分待查 |
| `engine` | 7 | 缺 OCR 模型 |
| `ui-egui` 单元测试 | 7 | 4 个以上是点图片的等待逻辑，其余待查 |
| `render`、`annot`、`xtask` | 3 | `xtask` 是图标没有登记来源；另两个与字体有关 |

"待查"的几项没有逐个确认过，处理前先看失败信息，不要照这张表下结论。

## 其他检查的现状

| 检查 | 结果 |
|---|---|
| `cargo check --workspace --all-targets` | 通过 |
| `cargo fmt --all --check` | 通过 |
| `cargo xtask layers` | 通过 |
| `cargo xtask parity` | 通过 |
| `cargo xtask assets` | 26 条未登记来源的图标 |

## 可达性数据

- [data/dead-files.txt](data/dead-files.txt)：883 个文件、149,652 行，没有任何代码被用到（行数、路径）。
- [data/reach-by-crate.json](data/reach-by-crate.json)：每个 crate 的行数：`live` 用到，`dead` 编译了但用不到，`disabled` 被功能开关关掉，`platform` 其他平台专用，`test` 测试。

数据来自 macOS 上的桌面程序和命令行。Windows、Linux 专用代码不在"死代码"里，但也没有被验证。它只是线索，删除以编译和测试通过为准。
