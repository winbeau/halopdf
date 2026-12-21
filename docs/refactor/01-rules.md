# 执行规则

## subagent 规则

1. 只在自己的工作树和分支里改，只碰任务写明的目录。需要改别处时，写进汇报，不要动手。
2. 不推送、不建远程仓库、不改 git 历史、不用 `--no-verify`。
3. 不碰 `/Users/winbeau/Developer/tools/pdfcraft`，那是独立开发的另一个仓库，只在搬入扫描页编辑时读取。
4. 测试只允许删除被移除功能的测试，并在汇报里逐个列出。其余测试不删除、不放宽、不加 `#[ignore]`。
5. 不用 `allow` 压掉警告。`unsafe` 全仓库禁用。非测试代码不能 panic。
6. 参照外部代码前先看许可证：MIT、Apache-2.0、BSD、ISC、Zlib 可以；GPL、LGPL、AGPL 的源码不能看。搬来的代码保留原版权声明，并写进 `NOTICE`。
7. 新增依赖只用 crates.io 官方版，并写明许可证与用途。
8. 用户能看到的行为有任何变化，都要在汇报里说明。不支持的情况要明确告诉用户，不能静默跳过。
9. 以下名字不能改，它们写在已有文件里：`PdfCraftImageCrop`、颜色配置名 `sRGB (PdfCraft)`、`crates/xfdf` 里的命名空间地址。翻译文件名 `pdfcraft.tsv` 是外部仓库的，也不能改。指向 `storytold/pdfcraft` 的问题链接和作者署名也保留。
10. 同一个检查用两种不同方法都修不好时，停下来汇报，不要继续试。

## 资源限制

本机 12 核、36 GB 内存，磁盘空间紧张。一份完整的测试编译约占 8 GB。

- 同时改代码的 subagent 最多 2 个，编译在它们之间排队。只读任务不算在内。派发前用 `df -g .` 看剩余空间：每个预留 8 GB，另留 5 GB，不够就减少并行数。
- 所有 cargo 命令和测试程序都通过 `quiet.sh` 运行，不直接调用 cargo，也不加 `-j`：

```bash
docs/refactor/tools/quiet.sh cargo test -p <crate> --offline
```

  它保证所有工作树同一时间只有一个编译或测试在跑，其余排队；以后台优先级运行，把性能核心留给用户；用 4 个作业，发现别的 cargo 在编译时降到 2 个。排队时等着，不要绕过它。
  2026-12-21 曾因为几个 cargo 各开 4 个作业同时编译，12 个核心全满，用户的电脑卡死，所以有这条。

- 字体、模型、翻译不在 git 里，工作树里看不到，要用绝对路径指回主目录：

```bash
export CRAFT_FONTS_DIR=/Users/winbeau/Developer/tools/halopdf/craft-fonts HALOPDF_MODELS=/Users/winbeau/Developer/tools/halopdf/assets/models CRAFT_I18N_DIR=/Users/winbeau/Developer/tools/craft-i18n
```

- 平时只跑改动涉及的 crate：`cargo clippy -p <crate> --all-targets --offline -- -D warnings`、`cargo test -p <crate> --offline`、`cargo fmt --all --check`。
- 全量测试由主会话在合并时跑，同样通过 `quiet.sh`。
- 完成后运行 `cargo clean`，再结束任务。

## 汇报格式

- 分支名与提交号。
- 改了什么，净增减多少行。
- 跑过哪些检查、结果如何；没跑的写明原因。
- 删除的测试清单。
- 用户能感觉到的变化。
- 没做完的、不确定的，以及需要改别人目录的地方。

## 主会话的步骤

1. 派发：用 Agent 工具，`isolation: "worktree"`，按任务表指定 `model`。提示词只写任务编号、要读的文档（本文件和任务所在文档），以及这一次的特别说明。
2. 全局钩子限制每 5 分钟启动 1 个 subagent，并禁止 fork。错开启动，不要关闭钩子。
3. 收到汇报后先看 diff，重点看：删掉的测试、放宽的断言、新增的 `allow`、越界的文件。
4. 合并到 `main`，再跑全工作区的 clippy、全量测试，用 `tools/compare.py` 和基线比。出现新失败就不算完成。
5. 每个任务一个提交或一次合并，更新任务表状态。
6. 一个阶段结束时，提醒用户开新会话继续。
