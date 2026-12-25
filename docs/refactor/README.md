# 维护资料

2026-12-20 到 12-25 把 PdfCraft 分支收成了只做 PDF 编辑的桌面程序：代码从 269 万行减到 122 万行（含测试），`vendor/` 清空，界面改得接近 Word for Mac。
做完的计划已经删掉，要看的话在 git 里，例如 `git show afb1adfe:docs/refactor/README.md`。留下的是以后还用得上的：

| 文件 | 内容 |
|---|---|
| [backlog.md](backlog.md) | 已知的不足、没做的功能、没验证过的，还有要用户决定的事 |
| [01-rules.md](01-rules.md) | 几个 agent 同时开工时的规则：分工、排队、磁盘、测试范围、合并步骤 |
| [02-baseline.md](02-baseline.md) | 怎么跑全量测试、怎么和上一次比 |
| [03-build-speed.md](03-build-speed.md) | 编译和测试要多久，试过哪些加快的办法 |
| [16-fonts-models.md](16-fonts-models.md) | 字体和模型改成下载的方案，还没做；决定对外发布时再做 |
| `tools/` | 排队编译、全量测试、比较、验收的脚本，用法见 [development.md](../development.md) |
| `data/` | `latest.json` 是最近一次全量测试里每个测试的结果；`deleted-tests.txt` 是那以后有意删掉的测试 |

别处的文档：代码怎么搭的见 [architecture.md](../architecture.md)，界面的规范见 [interface.md](../interface.md)，
扫描件改字见 [scan-editing.md](../scan-editing.md)，打包和许可证见 [releasing.md](../releasing.md)。

## 取舍的次序

有冲突时按这个来：不损坏用户文件 > 常用功能可靠 > 好用 > 界面像 Word > 代码整理。
新需求先记进 `backlog.md`，用户说“现在做”才插进来。整理代码之前，先说清楚对健壮、好用或长期维护有什么具体好处，说不出的就不做。
