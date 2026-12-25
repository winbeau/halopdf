# 打包

只有 Apple 芯片的 Mac 这一条路在本机走通过，最近一次是 2026-12-25 的 `v0.23.1-alpha.1`。
没有自动发布流程，也没有更新服务：程序不会自己升级，要重新下载安装。

## 打一个自己用的版本

先确认三样东西都在：`../craft-i18n`、`craft-fonts/`、`assets/models/`（见 [development.md](development.md) 开头）。
缺模型时打包会停下来，说出缺哪个文件；不会自己下载。

```bash
HALO_NOW=1 HALOPDF_BUILD_LABEL=trial.19 docs/refactor/tools/quiet.py \
  bash -c 'bash packaging/macos/package.sh --arch aarch64'
```

从头编译 16 到 31 分钟，看用几个作业；编译时要占约 11 GB，先留出 20 GB 空闲磁盘。`quiet.py` 会设好翻译、字体、模型的位置。不经过它时，要自己设这两个，
少了第一个界面是英文，少了第二个包里没有字体的许可证：

```bash
export CRAFT_I18N_DIR="$PWD/../craft-i18n" CRAFT_FONTS_DIR="$PWD/craft-fonts"
```

结果有两份：

- `target/macos-package/HaloPDF.app`：约 230 MB，直接能用；
- `dist/release/halopdf-<版本>-macos-aarch64.dmg`：约 110 MB，拖进“应用程序”安装。

标签会显示在“关于”和 `--version` 里，用来分清是哪一次打的。

## 换上之前试一下

用一个临时的主目录打开，不动自己的设置：

```bash
codesign --verify --strict --deep target/macos-package/HaloPDF.app
A=target/macos-package/HaloPDF.app/Contents/MacOS/HaloPDF
$A --version
env -i HOME=/tmp/halo-home PATH=/usr/bin:/bin $A 文件.pdf
```

看界面是不是中文，日志里有没有错误：

```bash
grep -E 'ERROR|panic' /tmp/halo-home/Library/Application\ Support/HaloPDF/logs/halopdf.log
```

没问题再替换旧的。先退出正在运行的 HaloPDF，并留着上一个版本。

## 发布到 GitHub

α 测试期间的版本叫 `v<版本号>-alpha.<第几次>`，都标成预发布。标签指向的提交必须过了全量测试；之后只改过文档也可以。

```bash
HALO_NOW=1 HALOPDF_BUILD_LABEL=alpha.1 HALOPDF_BUILD_SHA="$(git rev-parse --short HEAD)" docs/refactor/tools/quiet.py \
  bash -c 'bash packaging/macos/package.sh --arch aarch64'
git tag -a v0.23.1-alpha.1 -m "HaloPDF 0.23.1 alpha.1"
git push origin main v0.23.1-alpha.1
gh release create v0.23.1-alpha.1 --prerelease --title "HaloPDF 0.23.1 α1" --notes-file 说明.md \
  dist/release/halopdf-0.23.1-macos-aarch64.dmg
```

先按上一节试一下包，再打标签。只推 `main` 和标签，`refs/safety/` 里的是没提交的草稿，不要推。

## 签名

- 默认是临时签名（ad-hoc）：只能在本机用，每次重新打包后 macOS 会再问一遍文件夹权限。
- 运行一次 `packaging/macos/local-identity.sh`，会在登录钥匙串里建一个本机证书，以后打包自动用它，权限就不用重复给。
  它会改钥匙串，`--remove` 可以删掉。打包到现在都没有用过它，没有验证。
- 给别人的 Mac 用要苹果开发者证书和公证。脚本支持（`MACOS_SIGN_IDENTITY`、`APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID`），
  没有验证。没公证的程序在别人的 Mac 上会被拦下。
- `--arch universal` 要先装 Intel 目标，没有验证。

## 改版本号

```bash
cargo xtask version
cargo xtask version set 0.24.0
```

版本只写在根 `Cargo.toml` 一处，这个命令会一起改内部依赖和 `Cargo.lock`。

## 许可证

给别人之前必须过这一项：

```bash
cargo xtask license-check
```

它查三件事：每个图标、字体、图片在 `ATTRIBUTION.toml` 有来源、许可证、哈希；`LICENSES.toml` 列出的许可证文件都在、没被改过；
`ATTRIBUTION.md` 是最新的。它不检查打好的包，也不检查依赖的许可证（那要用 `cargo xtask deny`，本机没装 cargo-deny）。

改了这些以后要做的：

| 改了什么 | 做什么 |
|---|---|
| 加、换图标或字体 | 在 `ATTRIBUTION.toml` 登记，跑 `cargo xtask assets --write` |
| `NOTICE` 或 `licenses/` 里的文件 | 先核对内容，再改 `LICENSES.toml` 里的 `sha256` |
| 抄来或改写的代码 | 保留原版权声明，在 `NOTICE` 里写一条 |

包里会带上 `LICENSE-MIT`、`LICENSE-APACHE`、`NOTICE`、`ATTRIBUTION.md`、`licenses/`、每种嵌入字体的 `OFL-*.txt`
和模型的许可证。打完看一眼 `HaloPDF.app/Contents/Resources`。

编进程序的第三方 crate（Mac 版 445 个，2026-12-25）的许可证原文由 `cargo xtask crate-licenses` 收集成
`THIRD-PARTY-LICENSES.txt`，打包时自动放进去；哪个 crate 找不到原文，打包就停下来。它们都是宽松许可，
只有 `option-ext` 是 MPL-2.0（没有改过，允许使用）。Rust 标准库的在 `RUST-LIBRARY-COPYRIGHT.html`。

### 给别人之前还差的

- **Linux 和 Windows 的打包文件还写着上游的网址**：`packaging/linux/*.metainfo.xml.in`、`nfpm.yaml`、`packaging/windows/halopdf.wxs`、
  `sign.ps1`、`install-policy.wxi`（安装目录叫 `ArtCraft`）。有了自己的主页再改，那两个系统的包也从没打过。

“ArtCraft”的名称、字标和标志是 ArtCraft Team 的商标，不在开源许可之内。HaloPDF 用自己的名称和图标，不能暗示和他们有关系。

## 其他系统

`packaging/windows`、`packaging/linux`、`packaging/freebsd` 是上游留下的脚本，改过名字和路径，**没有在本机验证过**。
对外发布之前至少还有这些要改：

- Windows 安装包仍装在 `Programs\ArtCraft\HaloPDF` 下，更新地址指向 getartcraft.com；
- Linux 的软件信息（`nfpm.yaml`、`metainfo.xml.in`）里，主页和联系方式还是 ArtCraft 的。

### 杀毒软件误报

`packaging/windows/security-audit.ps1` 能查 Windows 程序的签名状态和 YARA 匹配（没有验证）。
先核对文件的 SHA-256 确实是自己打的那一份，再看匹配的是有特征的代码，还是普通的重复字节。不要为了躲开扫描去改程序。
