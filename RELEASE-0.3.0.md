## PulseBar 0.3.0

- 主页新增 CPU、GPU 和内存趋势。点击耗尽、低余量、授权异常或过期提示，直接查看对应账号和窗口。详情支持完整长名称。
- Codex 按实际返回的时长展示额度。仅返回每周额度时，概览、详情、固定项和 CLI 都不会补出五小时窗口。双窗口账号仍显示两项。保留 Antigravity 按需刷新和现有配置。
- 可选接入智谱 GLM、MiniMax、Kimi、阿里云百炼、火山方舟和腾讯云。前三家使用订阅密钥，百炼和方舟分别依赖已授权的 bl、arkcli。腾讯云为实验性功能，需要 Python 3、tccli、腾讯云 SDK 和仅授权 DescribePkg 的短期 STS 命名身份。六家使用模拟响应验证，未逐一联调真实账号。参阅[接入说明](https://github.com/qfzc/PulseBar/blob/v0.3.0/docs/coding-plans.md)。
- macOS 减少面板重复重绘，关闭后回收部分缓存。硬件采样周期不变。不同设备上的性能改善程度仍需验证。

升级前请保存编辑并退出旧版。从 Assets 下载对应包并按 SHA256SUMS 核验。每包包含桌面应用、CLI 与许可声明。

- macOS 选 arm64 或 x86_64 ZIP。应用和 CLI 均为 ad hoc 签名，未经 Apple 公证。Intel 版通过 Rosetta 验证，未在 Intel 实机测试。如系统阻止运行，请保留安全设置并从可信源码构建。
- Windows x64 解压 ZIP，运行 pulsebar-desktop.exe。程序未签名。
- Linux x64 解压 tar.gz，运行 ./pulsebar-desktop。需要 GTK 3、OpenSSL 3、libxdo 与 Ayatana AppIndicator。无托盘时可使用 --panel。Windows 和 Linux 未做真人桌面交互验收。

## What's new

- CPU, GPU and memory trends now appear on the overview. Select a low, exhausted, expired or unavailable quota to open the corresponding account and window. Details show full account names.
- Codex follows reported window durations. Weekly-only accounts show just the weekly limit in the overview, details, pins and CLI. Dual-window accounts keep both limits. Existing settings and on-demand Antigravity refresh remain supported.
- Optional plans include GLM, MiniMax and Kimi with subscription keys, Bailian and Volcengine Ark with authenticated bl and arkcli profiles, and experimental Tencent Cloud with Python 3, tccli, the Tencent Cloud SDK and a named short-lived STS profile restricted to DescribePkg. These integrations were tested with simulated responses. Live account compatibility may vary. See the [setup guide](https://github.com/qfzc/PulseBar/blob/v0.3.0/docs/coding-plans.md).
- macOS avoids duplicate panel redraws and releases some caches after closing. Hardware sampling intervals are unchanged. Performance gains may vary.

Save edits and quit the previous version before upgrading. Download your archive from Assets and verify it against SHA256SUMS. Each includes the desktop app, CLI and licenses.

- macOS ZIP for Apple Silicon or Intel. Both binaries are ad hoc signed and not notarized. The Intel build was tested under Rosetta only. If blocked, keep system protections enabled and build from trusted source.
- Windows x64 ZIP. Run pulsebar-desktop.exe. The binaries are unsigned.
- Linux x64 tar.gz. Run ./pulsebar-desktop with GTK 3, OpenSSL 3, libxdo and Ayatana AppIndicator. Use --panel without a tray. Windows and Linux GUI interactions have not been manually verified.
