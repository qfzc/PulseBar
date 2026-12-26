## 简体中文与 English

在 **设置 → 通用 → 语言** 选择系统、简体中文或 English。首次启动默认跟随系统，未支持的语言回退英文。切换后面板、右键菜单和固定读数立即更新，保留当前草稿、顺序与快照，无需重新查询额度。macOS 中文标签使用系统苹方。命令行帮助和状态表格共用语言设置，JSON 与命令参数保持兼容。

新增可选的 Codex 额外重置预测，默认关闭。启用时查询 Codex Resets 第三方公开接口，不发送账号或凭据。预测与官方 CLI 的个人额度分开显示。

从下方 Assets 下载对应平台的压缩包，按 SHA256SUMS 校验。每包包含桌面应用、CLI 和许可声明。升级前请保存未提交的编辑并退出旧版。

- macOS 按芯片选择 arm64 或 x86_64 ZIP，解压后将 PulseBar.app 放入应用程序。应用和 CLI 使用临时签名，未经 Apple 公证。如被阻止，请从可信源码构建，保留系统防护。
- Windows x64 解压 ZIP，运行 pulsebar-desktop.exe，程序未签名。
- Linux x64 解压 tar.gz，运行 ./pulsebar-desktop。需要 GTK 3、OpenSSL 3、libxdo 与 Ayatana AppIndicator。无托盘时可使用 --panel。

## Simplified Chinese and English

Choose System, 简体中文 or English in **Settings → General → Language**. System is the default, with English as the fallback. Switching updates the panel, menu and pinned readings while keeping drafts, order and snapshots without another quota request. Chinese labels use PingFang on macOS. CLI help and tables follow the same preference. JSON and command arguments remain compatible.

The optional Codex extra reset forecast is off by default. Enabling it queries the third-party Codex Resets public feed without account information or credentials. Forecasts remain separate from personal CLI quotas.

Download your platform archive from Assets and verify it against SHA256SUMS. Each includes the desktop app, CLI and licenses. Save pending edits and quit the previous version before upgrading.

- macOS — Choose arm64 for Apple Silicon or x86_64 for Intel. Extract and drag PulseBar.app to Applications. Both binaries are ad hoc signed and not notarized. If blocked, build from trusted source and keep security protections enabled.
- Windows x64 — Unzip and run pulsebar-desktop.exe. The binaries are unsigned.
- Linux x64 — Extract the tar.gz and run ./pulsebar-desktop. Requires GTK 3, OpenSSL 3, libxdo and Ayatana AppIndicator. Use --panel without a tray.
