# Subscription windows

Run `pulsebar status` or `pulsebar status --json`. The built-in monitors use
the signed-in official CLIs. Each can be stopped through the existing top-level
`disabled` list in config.toml. For example, to stop only Claude, add
`"claude-subscription"` to that list. Other IDs include `codex-subscription` and `antigravity-subscription`.
No source declarations or PulseBar credentials are needed. Test environments
should disable all or supply stub binaries in PATH. PULSEBAR_HOME isolates
PulseBar configuration only. Existing proxy and JSONL monitors are independent.

## Consumers

The standard AI Session adds these monitors. Apply the existing disabled filter
before starting jobs. Call `pulsebar_plugins_ai::subscriptions::reading(&snapshot)`
to obtain `Option<Reading>`. A missing reading indicates an unrelated or
uninitialized snapshot. JSON rows for these monitors have the same structure
under `subscription`. Use the window options separately, even when `available`
is true. A provider can report just one window. Zero is a valid measurement.
The standard progress cards encode percent used out of 100.

* `five_hour` and `seven_day` are nullable. Each reports `used_percent`,
  `remaining_percent`, nullable `resets_at` and optional `window_minutes`.
  All timestamps including `sampled_at` use Unix seconds. For failures the
  sample time records the attempt. Display reset times in the viewer's zone.
* `source` is `agy-usage`, `codex-app-server`, `claude-usage`, `claude-control` or `claude-profile`.
  `plan` and the `additional` map of separate pools are optional.
  `error` is a short diagnostic code. For example, `no_subscription` means
  that this CLI login did not expose a supported subscription. An API key
  or proxy may be active even when the user owns a separate subscription.
* Localized UI should map error codes and window fields directly. Never
  calculate a missing window from costs, another pool or reset times.

## Independent queries

[Codex app-server](https://developers.openai.com/codex/app-server/) handles
authentication and the network request. PulseBar writes initialize, initialized
and account/rateLimits/read over stdio. Only the codex pool's 300 and 10080
minute slots supply the main two readings. Legacy rateLimits and
rateLimitsByLimitId.codex are reconciled within one response when the pool and
identity agree. A weekly-only named pool stays weekly-only. Slots are interpreted by duration, independently of primary/secondary position or plan name. Other pools stay separate. No account file is opened.

### Extra reset forecast

In the dashboard open **Codex → Extra reset forecast**. The same switch is
available through `codex_reset_forecast = true` at the top of config.toml.
It defaults to off. When enabled, the Codex row and details show extra
resets tracked by [Codex Resets](https://codex-resets.com/), an independent
service. Click the source to open the site. Times use the local time zone.

* **Scheduled** shows the announced deadline and a countdown if known.
  After that time the app waits for confirmation. A banked credit may
  require redemption.
* A **watch** shows a signal, its probability and a forecast window when
  supplied. The expiry only controls how long the signal is valid.
  This is a third-party estimate. An empty watch has no predicted time.
* The signed-in 5h and weekly windows, tray pins and **Next reset** footer
  use only provider data, including when the site cannot be reached.

The dashboard queries the [public API](https://codex-resets.com/api/docs)
at `GET /api/v1/status` independently of the CLI. It sends no account
information or cookies and refuses redirects. A request has a six-second
timeout and a 64 KiB response limit. Successful checks last up to 15 minutes
or until the next deadline. Manual refresh has a 30-second minimum.
Failures retry after 30 seconds or a longer numeric Retry-After.
Cached results are marked and discarded after one hour. Turning off this
option or disabling Codex stops the worker and clears its data.

Each `pulsebar status` invocation makes a fresh check in parallel with the
monitors when enabled. In JSON, the Codex row gains `reset_forecast` alongside
`subscription`. The status is `scheduled`, `watch`, `inactive` or `unavailable`.
Timestamps are Unix seconds. Only `scheduled_for` represents a scheduled
time. A watch can include `forecast_window`, `reset_chance_percent` and
`expires_at`. A failed check leaves the account result and exit code intact.
The integration follows the [Token Monitor forecast reference](https://github.com/Javis603/token-monitor/blob/5cc1981ce4f25d44aa77bc53ac9dd409b7eea7bd/src/electron/providers/codex/resetForecast.js).

### Claude Code

On macOS with Claude Code **2.1.358**, PulseBar sends a single experimental
stream-json control request, get_usage with skip_behaviors true. This skips
transcript analysis. The -p flag selects the stream transport. There is no text
prompt, user frame, model turn, or automatic login. A macOS sandbox blocks
child processes (including API key helpers), transcript reads and writes to
home and profile directories. Failure to isolate stops the check. A protected
helper or managed environment may therefore make limits unavailable.

Only matched response rate_limits.five_hour and seven_day utilization values
are accepted. Null, unavailable, unsupported, unauthorized and throttled
responses are distinct. No cost or session estimates. A null result can still
occur on a subscription. See [timeout and transcript cost](https://github.com/pingdotgg/t3code/issues/15354),
[the related change](https://github.com/pingdotgg/t3code/pull/16358)
and [null before a turn](https://github.com/pingdotgg/t3code/issues/31470).
The protocol is not a stable public contract.

For a null payload on a confirmed direct claude.ai session, the guarded
[Claude Code /usage](https://code.claude.com/docs/en/commands) path can still
run inside that sandbox. A false availability flag ends the check. Other
supported Unix builds (2.1.x from 208) retain the older version and auth gate
before interactive /usage. The English plan sections Current session and
Current week are independent. No trust prompts are accepted.

## Optional isolated login

On macOS, **Choose profile → Browse…** opens a directory-only system sheet.
**Sign in… → Open sign-in** starts the [official auth login command](https://code.claude.com/docs/en/cli-reference)
without a shell. The launcher requires the canonical native executable
behind ~/.local/bin/claude, [Anthropic's signing identity](https://code.claude.com/docs/en/setup)
and version 2.1.358. Standard input and login output are discarded. A fresh
private ~/.pulsebar-claude-* directory becomes CLAUDE_CONFIG_DIR for this
child only. PulseBar does not inherit provider tokens or run a model turn.
The CLI manages its own login. Follow the browser instructions yourself.
[Separate Claude Code configurations](https://code.claude.com/docs/en/authentication)
do not override organizational policies or guarantee usage data.

Return via the menu bar after sign-in. Preview limits before saving. Cancel
or a three-minute timeout stops the sign-in child, not an external browser.
A completed login, CLI-owned files and any abandoned directory remain on
disk. Keep the directory if you want to choose it again later. If the client
requires interactive input or verification fails, use the optional copy
command in a trusted Terminal. Review its executable and the separate
~/.claude-pulsebar folder before running it. No login command runs on copy.

On macOS or Linux open Claude → Choose profile, drop a trusted existing Claude
Code config directory containing settings.json or .claude.json, preview and
confirm. The path and directory identity are saved atomically in
claude-profile.json under PulseBar's config directory. Only the Claude child
receives CLAUDE_CONFIG_DIR. The selected directory takes priority over
PULSEBAR_CLAUDE_CONFIG_DIR. Its current login controls the account. Changing
the login inside that same directory changes the account at the next query.
Use Restore default CLI to clear the selection. Errors never fall through to
another account. Windows lacks the Claude terminal transport.

Readings last at most five minutes or until a known reset. Manual refresh
has a 30-second minimum in a running monitor. HTTP 429 backs off for at
least five minutes. Each standalone status invocation is a fresh process.

## Upgrade from 0.2.1

Both monitors now use the official CLIs automatically. Check their login
before starting if you used a different account with Token Monitor. Its
bindings and old status-line exports are ignored and left untouched.
No monitor app, snapshot, forwarded port or browser session is needed.

## Implementation references

Independent Rust implementation informed by MIT-licensed
[Claude collector](https://github.com/Javis603/token-monitor/blob/eb91abf331d07f0be766996c77e0f66176fc3568/src/shared/providers/claude/limits.js#L1495),
[CLI fallback](https://github.com/Javis603/token-monitor/blob/eb91abf331d07f0be766996c77e0f66176fc3568/src/shared/providers/claude/limits.js#L2258),
[Codex collector](https://github.com/Javis603/token-monitor/blob/eb91abf331d07f0be766996c77e0f66176fc3568/src/shared/providers/codex/limits.js#L1301)
and their tests. Their HTTP adapters use account-scoped /wham/usage and
/api/oauth/usage with bearer credentials. PulseBar delegates authentication
to the official clients in line with [Anthropic's authentication guidance](https://code.claude.com/docs/en/legal-and-compliance).
It does not extract OAuth tokens or cookies or send a print-mode text prompt.

## Confirming a profile

A preview expires after 30 seconds or at its first reported reset, whichever
comes first. Use profile requests a fresh reading. Changed limits, profile
identity, account metadata (when supplied), settings or selection require a
new preview. Without account identifiers, an in-place account change yielding
identical values and unchanged file metadata cannot be distinguished.
Cancel or leave the editor to stop a pending check. A rate limit holds
further checks for that profile for at least five minutes in this process.
Codex accepts integer Unix resets. Missing or null resets remain unknown,
while invalid or expired values discard only the affected window.

## Antigravity 额度（0.2.11）

打开 Antigravity A 查看当前官方 CLI 登录的各组剩余额度。在 Settings → General
中开关或点击 Source 预览，在 Overview 调整顺序和可见性，在 Menu bar 选择任意
已返回的组与窗口。可固定任意多项，用箭头调整菜单栏顺序。+N 表示未放下的项目数，设置页保留完整读数。AG-A 和 AG-B 标明配置，Claude/GPT 表示
Antigravity 内共享的模型组，与 Claude Code、Codex 的订阅分开。

使用 [Google 官方命令](https://antigravity.google/docs/cli/commands/usage/)
`agy usage --json`。本机验证版本为 1.6.4。先检查帮助中的 usage 子命令和
--json 选项。A、B 分别缓存可执行文件的能力检查结果。更换文件后重新验证，脚本包装器每次验证。Finder 启动也搜索 ~/.local/bin 和 Homebrew。只有 IDE、旧版、
未登录或 API key 模式时，请先自行确认官方 CLI 可独立返回账号额度。应用不登录、
不读取凭据、不发模型提示。每次查询最多等待 25 秒。

### 默认 CLI 的按需刷新

- 桌面监控首次启用立即查询，空闲时每 60 分钟、活跃时每 10 分钟更新一次。从最近一次成功采样计算间隔，状态变化后重新计算。每分钟只核对活动和时间，命中缓存时不启动 agy。
- 使用每个槽位主目录下 `.gemini/antigravity-cli/history.jsonl` 和 `brain` 目录的修改时间。最近 10 分钟有历史写入或新任务目录变动即视为活跃。只取元数据，不读取提示、会话或日志内容，不枚举目录。进程常驻、CLI 日志、摘要数据库和 conversations 目录均不作依据。没有启动 ACP 或共享服务。
- 这是本地使用的近似信号。继续同一任务且没有更新以上两处、从其他设备使用、仅使用 IDE 或修改了 CLI 数据目录，均可能被归为空闲。目录维护也可能短暂触发活跃。可打开面板或手动刷新确认。
- 从菜单栏打开概览会先显示当前缓存，无值或样本超过 5 分钟时异步查询。手动刷新立即请求，期间的重复操作会合并。同一账号的窗口按最早有效重置时间刷新一次，已过期的时间不再参与下一轮。失败时自动重试间隔从 1 分钟倍增到最多 32 分钟，限流至少冷却 5 分钟，手动操作也不能跳过限流。
- macOS 休眠通知会暂停任务并取消进行中的 CLI，唤醒按当前时间只检查一次，不补跑错过的周期。关闭监控则取消任务并丢弃该槽位的额度缓存。缓存不跨进程，单独运行 `pulsebar status` 仍发起实际查询。

默认只启用 A（antigravity-subscription）。如已有独立且已登录的 CLI 主目录，
可在启动前设置环境变量，路径指向包含 .gemini/antigravity-cli 的绝对主目录。
只对子进程 B 设置 HOME 和 USERPROFILE，不复制配置。示例中请替换实际路径。

```sh
export PULSEBAR_AGY_HOME_B="/absolute/path/to/second-home"
./pulsebar status --json
./PulseBar.app/Contents/MacOS/pulsebar-desktop --show
```

B 的 ID 为 antigravity-subscription-b。两个槽位表示配置，usage 响应无法证明
两个配置属于不同账号。若 agy 共用系统登录，请勿将同一账号视为两份额度。
去掉该变量再启动即可撤下 B。切换官方登录后刷新，新响应会整份替换旧数据。
PulseBar 不扫描其他登录，不合并跨账号或跨来源的组。

无头表格与 JSON 复用同一份采样。source 为 agy-usage，subscription.additional
按官方组名和窗口区分，同一 bucket ID 和时长只保留一次。五小时和周窗分别为
300 和 10080 分钟，其他明确时长原样换算。无独立主池，顶层 five_hour 和
seven_day 为空。计次窗提供 remaining_count，可选 total_count，无总数时两个
百分比为 null。原始卡片 unit 为 remaining_count 时数值表示剩余次数，total
为 0 表示未知。重置时间按 RFC 3339 偏移解析，界面显示本地时间和倒计时。
过期窗口剔除，未知时间不推算。固定键示例为 `@agy-a:Gemini Models · 5h`，
组名改变后旧键留空，需重新选择。

### 参考源码边界

* [v0.93.1 分组](https://github.com/Javis603/token-monitor/blob/3abc417d038a2cbb14a6d8836cb1bce19c74b553/src/shared/providers/antigravity/probe.js#L462-L508)
  和[账号处理](https://github.com/Javis603/token-monitor/blob/3abc417d038a2cbb14a6d8836cb1bce19c74b553/src/shared/providers/antigravity/limits.js#L19-L165)
  对 RPC 和 OAuth 数据按账号去重并补齐缺组，归一化 Gemini 和 Claude/GPT 名称。
* [main 的 CLI 解析](https://github.com/Javis603/token-monitor/blob/567912d80cfafa63c7aa29b9caa5b8eb109f119d/src/shared/providers/antigravity/cliQuota.js)
  与[来源处理](https://github.com/Javis603/token-monitor/blob/567912d80cfafa63c7aa29b9caa5b8eb109f119d/src/shared/providers/antigravity/limits.js)
  增加了独立 CLI 查询及登录归属处理。PulseBar 只采用官方子命令和零轮次校验，
  不采用旧版提示词回退、邮件地址关联或补组，也无需 Token Monitor、Hub 或本地端口。
