## PulseBar 0.3.2

- 首页和订阅详情的进度条及主百分比统一表示已用额度。例如已用 79%，剩余 21%，进度条填充 79%。悬停或用键盘聚焦首页读数，或查看详情第二行，可见剩余额度和重置时间。
- 低余量告警仍按剩余不超过 10% 触发。Codex 只返回周额度时仅显示每周。没有总量的计次窗口仍显示剩余次数。

升级前请退出旧版，用 SHA256SUMS 校验下载文件。macOS 包采用 ad hoc 签名，未经 Apple 公证。Windows 程序未签名。Linux 依赖见 README。

## What's new

- Overview and subscription details now show usage in both the bar and the primary percentage. At 79% used and 21% remaining, the bar fills to 79%. Hover or focus a reading on the overview, or check the second line in details, for the remaining quota and reset time.
- Low-quota warnings still apply at 10% remaining or less. Weekly-only Codex responses show just the weekly window. Counts without a total still show the number left.

Quit the old version before upgrading and verify your download against SHA256SUMS. macOS builds are ad hoc signed and not notarized. Windows binaries are unsigned. See README for Linux dependencies.
