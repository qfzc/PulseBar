# PulseBar

**0.3.2** · [六家订阅接入](docs/coding-plans.md)

单击菜单栏打开主页。CPU、GPU、内存走势来自已有采样，留白表示还没有足够的历史。订阅剩余不超过 10%、失效或不可用时，顶部按耗尽、低余量、来源异常和过期排序，每页最多三项。点击可进入对应详情。这个提示不触发通知，通知仍须在账号中单独配置。缺失窗口显示横杠，首页和详情按已用比例填充。例如已用 79%，剩余 21%，进度条填充 79%。悬停或聚焦读数，或查看详情第二行，可见剩余额度和本地重置时间。

设置 → 通用 → AI 账号 → 添加 → 订阅。腾讯云为实验性接入，需要已授权的命名 STS 身份和 Python 3、tccli、腾讯云 SDK。智谱、MiniMax、Kimi 使用订阅密钥，百炼和方舟分别使用已授权的 bl、arkcli。六家仅以模拟响应验证，真实可用性取决于服务和账号权限。

[English](README.md) · 简体中文　|　**下载** [v0.3.2](https://github.com/qfzc/PulseBar/releases/tag/v0.3.2) · [SHA256SUMS](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/SHA256SUMS)

Antigravity 按需刷新 · 空闲 60 分钟，活跃 10 分钟

**一个面板，同时看硬件负载和 AI 订阅额度。** PulseBar 用 Rust 编写，常驻 macOS 菜单栏或 Windows、Linux 系统托盘。你可以在查看 CPU、GPU、内存、磁盘和网络状态的同时，了解 Codex、Claude Code 和 Antigravity 已用多少额度。额度周期和重置时间以服务商实际返回的数据为准。Codex 只返回周窗口时，概览、详情和原有 Codex 固定项只显示每周额度。切换账号后请在冷却结束时刷新，以新查询结果为准。

| 平台 | 桌面程序和命令行工具 |
|---|---|
| macOS · Apple Silicon | [arm64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-macOS-arm64.zip) |
| macOS · Intel | [x86_64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-macOS-x86_64.zip) |
| Windows · x64 | [x64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-Windows-x64.zip) |
| Linux · x64 | [x64 tar.gz](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-Linux-x64.tar.gz) |

<p><img src="docs/images/overview-light.png" alt="浅色模拟示例，Codex 每周已用 79%" width="46%"> <img src="docs/images/overview-dark.png" alt="深色模拟示例，Codex 每周已用 79%" width="46%"></p>

*截图来自 macOS 版 PulseBar 0.3.0，读数均为模拟数据。示例中的 Codex 仅返回周额度。*

## 为什么选 PulseBar？

- **写代码时一眼看清。** 把 CPU 负载和每周剩余额度并排固定，按习惯调整顺序，点进面板查看历史曲线或额度详情。macOS 还支持菜单栏微图。
- **Rust 原生桌面应用。** 使用 [Iced](apps/desktop/Cargo.toml) 绘制界面，无需 Electron 或 WebView。不用的监测项可以单独关闭。
- **兼顾隐私与自动化。** 无遥测。订阅查询复用官方 CLI 登录状态，脚本可通过 `pulsebar status --json` 获取读数，无需打开图形界面。桌面端和 CLI 均按 [MIT 许可证](LICENSE) 开源。

## 与同类工具对比

| 工具 | 桌面平台 | 主要用途 | macOS 下载体积 |
|---|---|---|---|
| **PulseBar** | macOS、Windows、Linux | 同屏查看系统负载和 AI 订阅额度 | [0.2.16](https://github.com/qfzc/PulseBar/releases/tag/v0.2.16) · 5.20 MB，arm64 ZIP |
| [Stats](https://github.com/exelban/stats) | macOS | 传感器、风扇、蓝牙和电池监测 | [3.1.5](https://github.com/exelban/stats/releases/tag/v3.1.5) · 8.89 MB，DMG |
| [iStat Menus](https://bjango.com/mac/istatmenus/) | macOS | 详细硬件历史、自定义告警和天气 | 未列出 |
| [CodexBar](https://github.com/steipete/CodexBar) | macOS、Linux | 多家 AI 服务的额度、支出和重置时间 | [0.88.3](https://github.com/steipete/CodexBar/releases/tag/v0.88.3) · 89.72 MB，通用架构 ZIP |

下载体积按十进制 MB 计算。各包的格式、附带工具和处理器架构不同，不能据此判断运行时的内存或 CPU 占用。

### Apple Silicon 资源占用实测

一次 30 秒的后台测试中，PulseBar 收到了 25 次硬件采样，**面板重绘次数为零**。面板展开时，两次测得的 CPU 占用差异较大。

| PulseBar 0.2.16 | 采样时长 | 平均 CPU 占用 | 常驻内存中位数 | 面板重绘次数 |
|---|---:|---:|---:|---:|
| 后台隐藏 | 30 秒 | 0.70% | 44.8 MiB | 0 |
| 面板展开 | 30 秒 | 10.89% | 72.4 MiB | 376 |
| 展开复测 | 20 秒 | 2.10% | 70.8 MiB | 17 |

[测试脚本](scripts/measure.py)运行于 M1 Pro、macOS 27.3.1，使用 arm64 正式版。开启硬件采集，关闭订阅查询，预热 5 秒后每秒采样一次桌面主进程。CPU 占用按进程消耗的 CPU 时间除以实际时长计算，内存使用 RSS。短时测试未计入服务商 CLI 子进程，也未在同等条件下测试其他工具。


## 安装

下载后先对照 SHA256SUMS。macOS 用 `shasum -a 256 文件名`，Windows PowerShell 用
`Get-FileHash 文件名`，Linux 用 `sha256sum 文件名`。

- **macOS**　按芯片选择 ZIP，解压，将 `PulseBar.app` 拖入「应用程序」后打开。左击菜单栏图标或读数打开主页，右击可刷新、进入设置或退出。应用和 CLI 使用本地临时签名，未经 Apple 公证。若系统拦截，请从可信源码构建，保留系统安全设置。
- **Windows**　解压并运行 `pulsebar-desktop.exe`。托盘图标可能位于隐藏区域。程序未签名。
- **Linux**　使用 `tar -xzf 文件名` 解压，运行 `./pulsebar-desktop`。需图形桌面、GTK 3、OpenSSL 3、libxdo、Ayatana AppIndicator 和支持该协议的托盘。选择 **Show PulseBar** 打开面板。无托盘时可运行 `./pulsebar-desktop --panel`。

## 使用与隐私

硬件监测无需登录。要查看订阅，请先安装对应官方 CLI 并在其中登录。PulseBar 通过本机 CLI 查询服务，可能产生网络访问，不发送模型提示，也没有遥测。Claude Code 额度查询需要受支持的 Unix 版本。Antigravity 的 Claude/GPT 是共享模型组。空缺窗口用横线表示，不代表额度耗尽。

可在 **Codex → 额外重置预测** 查看 [Codex Resets](https://codex-resets.com/zh-CN) 跟踪的公开预告。已安排的重置会显示本地时间和倒计时，预测信号则按来源提供的信息显示概率和有效期。信号到期不代表额度重置。个人 5 小时和每周额度、概览底部的「下次重置」仍以官方 CLI 为准。

此功能默认关闭。也可在 `config.toml` 顶层设置 `codex_reset_forecast = true`。开启后，桌面端和 `pulsebar status` 会在 Codex 监控启用时查询第三方公开接口，不发送账号信息或凭据。`status --json` 将预测单列为 `reset_forecast`，保留原有的 `subscription` 字段。

在 **设置 → 菜单栏** 固定、移除或重排指标。在 **通用** 关闭不需要的监测。
配置文件为 `~/.config/pulsebar/config.toml`。`PULSEBAR_HOME` 只隔离 PulseBar 配置和插件，不隔离官方登录。
参阅[示例配置](examples/config.toml)、[订阅来源](docs/subscriptions.md)和[完整配置说明](README.md#configuration)。

## 界面语言

在 **设置 → 通用 → 语言** 选择 **系统**、**简体中文** 或 **English**。切换立即更新面板、菜单和固定读数，命令行下次运行时读取同一设置。也可在 `config.toml` 的 `[appearance]` 下设置 `language = "system"`、`"zh-CN"` 或 `"en"`。手动选择优先，旧配置未指定时跟随系统。

系统模式在启动时读取 macOS（包括从 Finder 启动）或 Windows 的首选界面语言。Linux 按 LANGUAGE、LC_ALL、LC_MESSAGES、LANG 的顺序选择，C/POSIX 环境使用英文。支持 zh、zh-Hans、zh_CN.UTF-8、zh-SG 和 zh-MY 等简体中文变体，其余语言回退到英文。更改系统语言后请重启应用。命令、JSON、标识、用户输入、模型名及外部插件数据保留原值。

新增语言时，在 [messages.in](crates/core/src/messages.in) 扩展对照译文，保留英文键和 `{}` 参数的数量与顺序。在 [i18n.rs](crates/core/src/i18n.rs) 扩展语言选择与查找逻辑，在通用设置添加语言自称，运行 `cargo test --workspace` 并检查两种面板宽度。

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
