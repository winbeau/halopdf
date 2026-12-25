# 全量测试

[data/latest.json](data/latest.json) 记着最近一次合并时每个测试的名字和结果。以后每次全量都和它比，出现下面任何一种就算没过：

- 有测试失败；
- 上次有的测试消失了，或者变成忽略；
- 有测试程序没跑，或没跑完；
- 测试在程序重启前失败、重启后才通过。

有意删掉的测试写进 [data/deleted-tests.txt](data/deleted-tests.txt)：程序、测试名（整个程序写 `*`）、原因，用制表符隔开。
移动或改名的也要写。更新基线后这份清单清空，历史看 git。

## 怎么跑

要带上识别模型、craft-fonts 字体和 craft-i18n 翻译，`quiet.py` 会设好它们的位置。缺了的话有些测试会失败或跳过，结果没有可比性。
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

最慢的是 `ui-egui` 的 `it`，它先单独运行，用满允许的线程，然后其余程序两个两个地跑。中途被打断时，用同一个结果目录再运行一次：
同一份程序里已经通过的测试会跳过。

除了测试，合并前还要过：`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`、
`cargo xtask` 的 `layers`、`parity`、`assets`、`license-check`。改了打开、保存、编辑或涂黑的代码，再跑一遍验收文件；
改了渲染或扫描件改字，再跑 `cargo xtask scan-quality`。都在 [development.md](../development.md) 里。

## 字体的规则

系统里装的中文字体只用在屏幕上，写进 PDF 的字有另外的规则，见 [development.md](../development.md)“字体和素材的来源”。
测试不启用本机字体，所以结果不随机器变。
