# PulseBar

[English](README.md) · 简体中文　|　**下载** [v0.2.16](https://github.com/qfzc/PulseBar/releases/tag/v0.2.16) · [SHA256SUMS](https://github.com/qfzc/PulseBar/releases/download/v0.2.16/SHA256SUMS)

PulseBar 是用 Rust 编写的原生系统监视器，常驻 macOS 菜单栏或 Windows、Linux 系统托盘。
在一个面板里查看 CPU、GPU、内存、磁盘、网络，以及 Codex、Claude Code 和 Antigravity 的订阅剩余额度。
五小时、每周额度和重置时间取自官方客户端，部分账号只提供一个窗口或不返回重置时间。

| 平台 | 桌面程序和命令行工具 |
|---|---|
| macOS · Apple Silicon | [arm64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.2.16/PulseBar-0.2.16-macOS-arm64.zip) |
| macOS · Intel | [x86_64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.2.16/PulseBar-0.2.16-macOS-x86_64.zip) |
| Windows · x64 | [x64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.2.16/PulseBar-0.2.16-Windows-x64.zip) |
| Linux · x64 | [x64 tar.gz](https://github.com/qfzc/PulseBar/releases/download/v0.2.16/PulseBar-0.2.16-Linux-x64.tar.gz) |

<p><img src="docs/images/overview-light.png" alt="浅色概览，展示硬件负载、实时网络速率与订阅剩余额度" width="46%"> <img src="docs/images/overview-dark.png" alt="深色概览，按来源和模型组展示五小时及每周额度" width="46%"></p>

*截图来自 macOS 版 PulseBar 0.2.16，图中所有读数均为模拟数据。应用界面为英文。*

## 安装

下载后先对照 SHA256SUMS。macOS 用 `shasum -a 256 文件名`，Windows PowerShell 用
`Get-FileHash 文件名`，Linux 用 `sha256sum 文件名`。

- **macOS**　按芯片选择 ZIP，解压，将 `PulseBar.app` 拖入「应用程序」后打开。左击菜单栏图标或读数打开主页，右击可刷新、进入设置或退出。应用和 CLI 使用本地临时签名，未经 Apple 公证。若系统拦截，请从可信源码构建，保留系统安全设置。
- **Windows**　解压并运行 `pulsebar-desktop.exe`。托盘图标可能位于隐藏区域。程序未签名。
- **Linux**　使用 `tar -xzf 文件名` 解压，运行 `./pulsebar-desktop`。需图形桌面、GTK 3、OpenSSL 3、libxdo、Ayatana AppIndicator 和支持该协议的托盘。选择 **Show PulseBar** 打开面板。无托盘时可运行 `./pulsebar-desktop --panel`。

## 使用与隐私

硬件监测无需登录。要查看订阅，请先安装对应官方 CLI 并在其中登录。PulseBar 通过本机 CLI 查询服务，可能产生网络访问，不发送模型提示，也没有遥测。Claude Code 额度查询需要受支持的 Unix 版本。Antigravity 的 Claude/GPT 是共享模型组。空缺窗口用横线表示，不代表额度耗尽。

在 **Settings → Menu bar** 固定、移除或重排指标。在 **General** 关闭不需要的监测。
配置文件为 `~/.config/pulsebar/config.toml`。`PULSEBAR_HOME` 只隔离 PulseBar 配置和插件，不隔离官方登录。
参阅[示例配置](examples/config.toml)、[订阅来源](docs/subscriptions.md)和[完整配置说明](README.md#configuration)。

## 命令行与源码构建

在解压目录执行以下命令。Windows PowerShell 请将程序名换成 `.\pulsebar.exe`。

```sh
./pulsebar status
./pulsebar status --json
```

源码构建需稳定版 Rust 和 Cargo。Linux 开发依赖见[构建流程](.github/workflows/build.yml)。

```sh
cargo build --release --locked --workspace
target/release/pulsebar-desktop --show
```

去掉 `--show` 即可在后台启动。[验收步骤](ACCEPTANCE.md) · [MIT 许可证](LICENSE)
