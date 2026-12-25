# HaloPDF

Mac 上的 PDF 编辑器，用 Rust 写，全部在本机处理，不联网。

- 改文字，包括扫描件上的字；换图片，盖印章和骑缝章
- 批注、测量、比较两份文件
- 整理、合并、拆分页面；页眉页脚、水印、贝茨编号
- 填表、做表单、手写签名、证书签名
- 涂黑、删除隐藏信息、加密码
- 识别扫描件的文字
- Word、Excel、PPT、图片转 PDF；PDF 转 Word、PPT、图片、网页、文本
- 打印、小册子、海报、减小文件大小、PDF/A

界面的布局和操作接近 Word for Mac，默认跟随系统语言。

不支持：XFA 动态表单、PDF 里的 JavaScript、证书加密的文件、3D 和多媒体。代码里有 Windows 和 Linux 的部分，但只在 Mac 上验证过。

## 运行

```bash
export CRAFT_I18N_DIR="$PWD/../craft-i18n"
cargo run --release -p halopdf
```

第一行指向界面翻译的位置，没有它界面是英文。需要准备的东西见 [docs/development.md](docs/development.md)。
打包成程序见 [docs/releasing.md](docs/releasing.md)。

## 文档

| 想知道 | 看 |
|---|---|
| 怎么用 | [docs/guide/](docs/guide/README.md) |
| 出了问题怎么办 | [docs/troubleshooting.md](docs/troubleshooting.md) |
| 怎么编译、测试 | [docs/development.md](docs/development.md) |
| 代码怎么搭的，哪些规则不能破坏 | [docs/architecture.md](docs/architecture.md) |
| 有多快，怎么量 | [docs/performance.md](docs/performance.md) |
| 怎么打包，许可证怎么查 | [docs/releasing.md](docs/releasing.md) |
| 正在做的整理和待办 | [docs/refactor/](docs/refactor/README.md) |

## 来源和许可

HaloPDF 由 ArtCraft Team 和贡献者的 [PdfCraft](https://github.com/storytold/pdfcraft) 与
[craft-libs](https://github.com/storytold/craft-libs) 改来，和他们没有从属关系。

和它们一样，HaloPDF 采用双许可，任选其一：[MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE)。

第三方的代码和素材列在 [NOTICE](NOTICE) 和 [ATTRIBUTION.md](ATTRIBUTION.md)。为 PdfCraft 写过代码的人列在程序的“关于 › 贡献者”里，
数据在 `contributors/`。
