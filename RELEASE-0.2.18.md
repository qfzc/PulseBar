## Antigravity 按需刷新

空闲时每 60 分钟查询，检测到近期 CLI 使用时每 10 分钟查询。打开概览先显示缓存，无数据或超过 5 分钟时后台更新。可立即手动刷新，限流期间保留退避。按实际窗口重置时间更新，合并重复请求。macOS 休眠时暂停，唤醒不补跑错过的周期。禁用监控会取消任务。

按账号缓存官方 CLI 能力检查结果。只通过历史文件与任务目录的修改时间估计活跃度，不读取对话。其他设备或未更新这些时间的会话可能无法识别。

从下方 Assets 下载对应平台的压缩包，按 SHA256SUMS 校验。每包包含桌面应用、CLI 和许可声明。升级前请保存未提交的编辑并退出旧版。

- macOS 按芯片选择 arm64 或 x86_64 ZIP，解压后将 PulseBar.app 放入应用程序。应用和 CLI 使用临时签名，未经 Apple 公证。如被阻止，请从可信源码构建，保留系统防护。
- Windows x64 解压 ZIP，运行 pulsebar-desktop.exe，程序未签名。
- Linux x64 解压 tar.gz，运行 ./pulsebar-desktop。需要 GTK 3、OpenSSL 3、libxdo 与 Ayatana AppIndicator。无托盘时可使用 --panel。

## On-demand Antigravity refresh

Quota checks run hourly when idle and every ten minutes during recent CLI activity. Opening the overview shows cached data and requests an update when missing or older than five minutes. Manual refresh respects rate limits. Checks follow reported resets, merge overlapping requests and pause during macOS sleep. Disabling monitoring cancels the job.

Each slot caches CLI capability checks. Activity is estimated from history and task directory timestamps without reading conversations. Sessions on another device or without timestamp changes may go undetected.

Download your platform archive from Assets and verify it against SHA256SUMS. Each includes the desktop app, CLI and licenses. Save pending edits and quit the previous version before upgrading.

- macOS — Choose arm64 for Apple Silicon or x86_64 for Intel. Extract and drag PulseBar.app to Applications. Both binaries are ad hoc signed and not notarized. If blocked, build from trusted source and keep security protections enabled.
- Windows x64 — Unzip and run pulsebar-desktop.exe. The binaries are unsigned.
- Linux x64 — Extract the tar.gz and run ./pulsebar-desktop. Requires GTK 3, OpenSSL 3, libxdo and Ayatana AppIndicator. Use --panel without a tray.
