# PulseBar

**0.3.2** · [China coding plans](docs/coding-plans.md)

Click the menu bar to open the overview. CPU, GPU and memory trends use existing samples. The overview highlights exhausted windows, 10% or less remaining, source errors and stale data. Click an item to inspect its window. Notifications remain opt-in. A dash marks a missing window. Overview and detail bars show usage. At 79% used, the bar fills to 79%. Hover or focus a reading, or check the second line in details, to see 21% remaining and the local reset time.

Settings → General → AI accounts → Add → Plans. Experimental Tencent Cloud monitoring requires Python 3, tccli, the Tencent SDK and a named temporary STS profile. GLM, MiniMax and Kimi require subscription keys. Bailian and Ark use signed-in bl and arkcli profiles. These integrations were tested with simulated responses. Live access depends on the provider and account.

English · [简体中文](README.zh-CN.md)　|　**Download** [v0.3.2](https://github.com/qfzc/PulseBar/releases/tag/v0.3.2) · [SHA256SUMS](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/SHA256SUMS)

Antigravity refreshes every 60 minutes when idle and every 10 minutes when active.

**Hardware activity and AI quotas in one panel.** PulseBar is a native system
monitor and AI quota tracker built in Rust for the macOS menu bar and the
Windows and Linux system tray. Check CPU, GPU, memory, disk and network activity
alongside Codex, Claude Code and Antigravity quotas. Five-hour and
weekly windows and reset times appear when the provider reports them.

| Platform | Desktop + CLI |
|---|---|
| macOS · Apple Silicon | [arm64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-macOS-arm64.zip) |
| macOS · Intel | [x86_64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-macOS-x86_64.zip) |
| Windows · x64 | [x64 ZIP](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-Windows-x64.zip) |
| Linux · x64 | [x64 tar.gz](https://github.com/qfzc/PulseBar/releases/download/v0.3.2/PulseBar-0.3.2-Linux-x64.tar.gz) |

<p><img src="docs/images/overview-light.png" alt="Light sample showing 79% weekly Codex usage" width="46%"> <img src="docs/images/overview-dark.png" alt="Dark sample showing 79% weekly Codex usage" width="46%"></p>

*PulseBar 0.3.0 on macOS with simulated data. Codex reports only a weekly window in this example.*

## Why PulseBar?

- **One glance while you code.** Pin CPU load beside a weekly quota, reorder
  readings and click through to charts or quota details. On macOS, add mini charts.
- **Native Rust desktop.** [Iced](apps/desktop/Cargo.toml) renders the interface
  without Electron or a WebView. Turn off individual monitors you don't use.
- **Local controls and automation.** No telemetry. Use existing official CLI
  sessions for subscription checks or run `pulsebar status --json` without a GUI.
  Both the desktop and CLI are [MIT licensed](LICENSE).

## How it compares

| Tool | Desktop platforms | What it focuses on | macOS download |
|---|---|---|---|
| **PulseBar** | macOS, Windows, Linux | System activity and AI subscription limits in one overview | [0.2.16](https://github.com/qfzc/PulseBar/releases/tag/v0.2.16) · 5.20 MB arm64 ZIP |
| [Stats](https://github.com/exelban/stats) | macOS | Hardware sensors, fans, Bluetooth and battery monitoring | [3.1.5](https://github.com/exelban/stats/releases/tag/v3.1.5) · 8.89 MB DMG |
| [iStat Menus](https://bjango.com/mac/istatmenus/) | macOS | Detailed hardware history, customizable alerts and weather | Size omitted |
| [CodexBar](https://github.com/steipete/CodexBar) | macOS, Linux | Quotas, spending and reset tracking across many AI providers | [0.88.3](https://github.com/steipete/CodexBar/releases/tag/v0.88.3) · 89.72 MB universal ZIP |

Sizes are compressed downloads in decimal MB. Formats, bundled tools and CPU
architectures differ. These figures do not measure runtime memory or CPU use.

### Resource use on Apple Silicon

In one 30-second background run, PulseBar collected 25 hardware snapshots
with **zero panel redraws**. CPU use varied considerably with the panel open.

| PulseBar 0.2.16 | Sample | Average CPU | Median RSS | Panel redraws |
|---|---:|---:|---:|---:|
| Hidden | 30 s | 0.70% | 44.8 MiB | 0 |
| Open | 30 s | 10.89% | 72.4 MiB | 376 |
| Open, repeat | 20 s | 2.10% | 70.8 MiB | 17 |

[Measurement script](scripts/measure.py) · M1 Pro, macOS 27.3.1, arm64 release.
The probe sampled the desktop process once per second after a five-second warm-up,
with hardware monitoring on and subscription checks off. CPU is process time
divided by elapsed time. RSS is resident memory. These short runs exclude provider
CLI processes. Other apps were not benchmarked under the same conditions.


## Install and open

Compare the archive with SHA256SUMS before extracting. Use `shasum -a 256` on macOS,
`Get-FileHash` in PowerShell or `sha256sum` on Linux with the downloaded filename.

- **macOS** — Move `PulseBar.app` to Applications and open it. Click the menu bar
  icon or a reading for the overview. Right-click for Settings, Refresh all or Quit.
  The app and CLI are ad hoc signed and have no Apple notarization. Gatekeeper may
  block the download. If so, build from trusted source and keep security settings enabled.
- **Windows** — Extract the ZIP and run `pulsebar-desktop.exe`. Check the hidden
  notification icons if needed. The executables are unsigned.
- **Linux** — Extract with `tar -xzf`, then run `./pulsebar-desktop` on a graphical
  desktop with GTK 3, OpenSSL 3, libxdo and an AppIndicator host with Ayatana
  AppIndicator. Select **Show PulseBar**, or use `./pulsebar-desktop --panel` without a tray host.

## Quotas and privacy

Hardware monitoring needs no sign-in. For subscription data, install the corresponding
official CLI and sign in there. PulseBar reads provider-reported limits using your
local CLI sessions, which can contact their services. It sends no model prompts
for these checks and has no telemetry. Claude Code quota support requires a supported
Unix CLI. Antigravity groups can share limits. A dash means the window is unavailable.
See [subscription sources](docs/subscriptions.md) for compatibility and how to disable checks.

## Command line and source build

Run from the extracted folder. On Windows use `.\pulsebar.exe` in PowerShell.

```sh
./pulsebar status
./pulsebar status --json
```

The CLI takes a fresh sample without a GUI. Invalid configuration exits with code 2
and JSON mode returns `{"error":"invalid_config"}`. The desktop retains its last valid setup.

Use stable Rust and Cargo. Linux builds need GTK 3, AppIndicator, xdo and OpenSSL
development packages. See the [build workflow](.github/workflows/build.yml) for exact packages.

```sh
cargo build --release --locked --workspace
target/release/pulsebar-desktop --show
cargo run --release -p pulsebar-cli -- status --json
```

Omit `--show` to start hidden. [MIT license](LICENSE).

## Configuration

Desktop initializes `~/.config/pulsebar/config.toml` on first use. Set
`PULSEBAR_HOME` to isolate all configuration and plugin discovery.
See [example](examples/config.toml). An invalid reload keeps the running jobs.
Settings edit selected keys and replace the file atomically, preserving unrelated
tables and comments. A changed or invalid document blocks a conflicting write.
Pin any number of readings in Settings → Menu bar. The menu bar, overview and running monitors
have separate controls. An empty tray list keeps just the icon. Existing IDs
still work. Use `sys-core` for CPU, `gpu-local` for GPU, `@memory`, `@disk`,
`@network`, `ai-proxy/NAME` for an account balance and
`@today:ai-proxy/NAME` for daily usage. Two metrics may share a monitor.
Network rates use K, M and G for KiB/s, MiB/s and GiB/s. On macOS, enable
`tray_graphs` for compact history bars. Other desktops use the tooltip
or tray menu. Disabled sources stop collecting and disappear from summaries.
Use the Menu bar arrows to change priority. With multiple readings, a compact
two-line status item shows as many complete readings as fit. +N indicates
overflow. Click +N more in the panel header to open Settings → Menu bar.
This lists every pin with its value, including those
that do not fit. macOS reserves space for app menus and the camera area.
In very tight spaces the icon can stand alone. The settings preview preserves the status item’s
line breaks. Drag the horizontal scrollbar to see the rest of a wide title.

```toml
tray = ["sys-core", "@network"]
tray_graphs = true
panel_order = ["@memory", "sys-core", "gpu-local"]
panel_hidden = ["@disk"]
```

Omitted items follow the ordered items. Select either arrow to move an
item up or down. Consecutive CPU, GPU and memory readings share a row.
Open Memory for swap. The network bars share a scale across both directions.
Hover a history chart to see a sample and its age relative to the latest
reading. The time axis uses the actual interval between received samples. Charts scale
to recent activity. One sample is a point, not an extrapolated history.
Use disabled to stop monitors by ID. Defaults are sys-core, gpu-local, codex-subscription, claude-subscription and antigravity-subscription.
Installed official CLIs may contact their services using their existing login.
See [subscription sources](docs/subscriptions.md). Pin Codex or Claude by subscription ID
for the five-hour window or prefix it with `@week:` for weekly remaining. When Codex reports only a weekly window, a legacy Codex pin displays that window without changing the saved configuration.
For Antigravity, select a reported model group and window in Menu bar. AG-A and AG-B refer to separate agy profiles.
In Settings use Menu bar for pins, Overview for visibility and order, and
General to stop a monitor entirely.

Open Codex and turn on **Extra reset forecast** for public announcements
and signals from [Codex Resets](https://codex-resets.com/). This optional
third-party lookup is off by default. The top-level setting
`codex_reset_forecast = true` enables it for both the dashboard and
`pulsebar status` while the Codex monitor is enabled. No account data or
credentials go to the site. Personal 5h and weekly limits and the **Next
reset** footer still come from the provider. See [forecast details](docs/subscriptions.md#extra-reset-forecast).

Add new-api, sub2api and one-api accounts in Settings → General → AI accounts. Save
starts collection unless paused. Retry uses the existing refresh limits. Use
Balance or Today to pin a reading. Q in the status item means raw quota.
New credentials use opaque pb1- references bound to the exact service URL,
provider and authentication header. Use Edit to rotate them. Changing a
destination requires fresh credentials. Existing entries remain in the
store after replacement or removal so shared references keep working.
A concurrent change to the account blocks saving until you cancel and reopen.

You may also add one [[sources]] table per account. Use unique names. Legacy
unbound CLI secrets are ignored, including after restart. Re-enter a token or
cookie in Edit or use secret set after declaring its reference in exactly one
source and header. CLI records use the separate pulsebar.bound service and
are bound to that source's provider, complete URL and header. Choose a fresh
reference when changing destinations. Original keychain records remain intact.

Each ordinary CLI reference must appear exactly once across the entire
configuration, including paused accounts. Resolve duplicates by assigning
separate references and entering each value again. Only generated pb1-
references may be shared, and only with the same provider, exact URL,
user ID and header type. An ambiguous declaration blocks affected monitors
before any vault lookup. Other accounts continue independently.

A missing binding can mean a missing entry or an old unbound entry. PulseBar
does not probe the old service to distinguish these. Confirm the destination
and re-enter the value. A locally verified binding does not guarantee that
the remote provider will accept it.

Check both fields in Edit. A verified entry can be kept by leaving it blank.
Re-enter each missing or legacy value, confirm the destination for any
mismatch, then Save. An incomplete migration stays in the editor without
changing the config. Unlock the local store before retrying a storage error.

Fresh configs omit empty sources. A legacy inline sources array is converted
to table arrays on the next successful account edit. Before appending
[[sources]] manually, remove an empty sources = [] or first edit an existing
inline account in Settings. Never mix the two representations.

Do not put credentials in URLs. PulseBar rejects embedded
usernames, passwords, fragments and common credential query keys. Remote
HTTP requires TLS. Plain HTTP is allowed for loopback development.
Only configured proxy sources make proxy requests. Redirects are disabled.
Use a service base URL without query parameters for providers that append
API paths. Ollama forwards the same configured authentication to the
listed model's unload endpoint on the same origin.

### Store a secret

From the extracted directory, choose a unique reference instead of
`team-access`. This example uses macOS zsh with tracing disabled. Setting
a reference replaces its previous bound value. Declare it in the config
before setting it. Run check separately for each configured header.
It verifies local availability and the exact provider, URL and header
without a network request. It does not verify remote authentication.
Success prints Credential available. Undeclared or ambiguous references,
missing or legacy entries, invalid data, mismatches and local storage
failures return exit 1 with an explanation on stderr. A credential failure
during status also returns 1 while keeping snapshot output on stdout,
including the original JSON array for status --json.

```zsh
set +x
read -rs 'pbsecret?Provider token or Cookie header value: '
print
print -rn -- "$pbsecret" | ./pulsebar secret set team-access
unset pbsecret
./pulsebar secret check team-access
```

Use the same reference in key_ref or cookie_ref. The CLI reads one
nonempty line from piped stdin, capped at 16 KiB. Do not put secrets in
arguments. macOS uses Keychain, Windows uses Credential Manager, and Linux uses the kernel keyring. Linux entries are volatile
and can expire on logout or reboot. PULSEBAR_HOME does not isolate the
system keyring. Keep references unique across configuration directories.
Refresh all respects a 30 s per-account minimum and server backoff.
An early attempt shows the retry time in UTC.
The hint clears at the account deadline, even while the dashboard is
hidden. It does not count down or issue another request on expiry.
A scheduled poll can still become due at the same instant. Disabling and
re-enabling the same account and endpoint in this process preserves its
cooldown. Separate CLI runs and restarted processes do not share timers.

* ai-proxy/NAME polls every 60 seconds (seconds minimum 30, exponential
  retry delay on HTTP 429, respecting longer numeric Retry-After values). new-api and one-api use /api/user/self with
  account access token or cookie and display raw data.quota. user_id sets
  New-Api-User. sub2api uses /api/v1/auth/me and data.balance.
  openai, anthropic and custom take a full GET URL with gateway-specific
  JSONPath strings balance, today and reset (Unix seconds). OpenAI uses
  Bearer, Anthropic uses x-api-key. No universal billing endpoint is assumed.
  Missing fields are unknown. Lifetime usage is never treated as daily cost.
* ai-cli-usage/NAME reads a JSONL file or recursively scans an explicit
  directory for .jsonl files every 10 seconds. Each file has an in-memory
  cursor. Incomplete lines wait for a newline. Lines over 4 MiB are skipped.
  Rollover preserves session totals until the monitor is stopped or restarted.
  Codex cumulative totals use per-session deltas and reset detection,
  falling back to the file path when session metadata is absent. Other
  records use message ID, record ID or a complete record hash. The CLI
  scans currently available files. A running monitor retains prior totals
  after rotation until restarted. claude uses message.usage, codex uses
  payload.info.last_token_usage. cursor accepts exported usage with prompt_tokens
  and completion_tokens. opencode accepts exported tokens.input and tokens.output.
  Prices are optional USD per million tokens. Estimates exclude cache pricing.
* llm-local/NAME reads ollama /api/ps or vllm and mlx /v1/models every
  10 seconds. VRAM appears only when the server supplies size_vram in bytes.
  Unload model sends an explicit Ollama /api/generate request with keep_alive zero.

## External programs

Install a trusted executable like [clock](examples/clock) in the plugins
subdirectory and set external = ["clock"] at the TOML root. Use clock.exe on
Windows. Programs run with your permissions and no sandbox. They inherit only PATH,
LANG, LC_ALL, TZ, temporary directory variables, Windows system paths and
the effective PULSEBAR_HOME. Review executables before enabling them.
Every 30 seconds PulseBar writes one JSON line to stdin
`{"version":1,"method":"collect"}` and expects a JSON array of cards on stdout
and exit code zero within three seconds. Limit 64 KiB. See Card in crates/core.
External IDs are external/NAME.

## Remote monitoring and preferences

Use kind = "exporter" with an HTTPS URL for an NVIDIA DCGM Exporter
Prometheus endpoint. remote-node/NAME polls every 15 seconds and reads
GPU utilization, temperature and framebuffer used/free MiB by gpu label.
For a local tunnel use a loopback URL. PulseBar does not manage SSH sessions.

The Settings panel switches appearance, enables or disables monitors and
toggles CPU, memory and dedicated VRAM alerts. Shared RAM is counted once as
memory. The optional vram_alert percentage applies separately to each device.
A per-source balance_alert is a low limit in raw quota for new-api and one-api
or the provider's native units for sub2api. Missing data and cached refresh
messages do not trigger alerts. A valid recovery rearms an alert. Use + or − to adjust an enabled threshold
by one percentage point. Pin readings to the tray. Unpin all
for icon-only mode. Set cpu_alert or memory_alert at the TOML
root to a percentage between 0 and 100. The UI enables alerts at 90%.
Changing an unrelated plugin preserves the other monitors’ log offsets,
request deadlines and charts. Notifications trigger on entry into the high state.
macOS Reduce Transparency overrides the visual preference.

New API and One API request daily quota since UTC midnight from /api/log/self/stat.
Sub2API reads today_actual_cost from /api/v1/usage/dashboard/stats using
the server day. Configure today to override with a JSONPath on the
primary response. Unavailable reset timestamps remain unknown.

Protocol references used during development include the
[New API log handler](https://github.com/QuantumNous/new-api/blob/main/controller/log.go),
[quota model](https://github.com/QuantumNous/new-api/blob/main/model/log.go),
[One API routes](https://github.com/songquanpeng/one-api/blob/main/router/api.go),
[One API statistics](https://github.com/songquanpeng/one-api/blob/main/controller/log.go),
[Sub2API authentication](https://github.com/Wei-Shaw/sub2api/blob/main/backend/internal/handler/auth_handler.go)
and [usage routes](https://github.com/Wei-Shaw/sub2api/blob/main/backend/internal/server/routes/user.go).
Check deployed versions before configuring credentials.

The macOS workflow uses `scripts/package.py --target <Rust target> --output package`
for a single architecture. It uploads that directory after verification and
negative signature tests. Each job produces one ZIP with the app, CLI and
examples plus a separate SHA256SUMS and installation notes.

For local packaging, build both architectures first. On an Apple Silicon
Mac with the Intel Rust target installed and Rosetta available, run:

```sh
cargo build --release --locked --workspace
cargo build --release --locked --workspace --target x86_64-apple-darwin
python3 scripts/package.py --output target/package
python3 scripts/package_regression.py target/package/*.zip
(cd target/package && shasum -a 256 -c SHA256SUMS)
```

The Python 3.11+ script uses temporary staging directories, signs the
staged CLI and app ad hoc and verifies both after extraction. The panel
checks run locally with isolated configuration. See [installation instructions](TRY.md).

See [acceptance notes](ACCEPTANCE.md) for validation steps.


## Language

In **Settings → General → Language**, choose **System**, **简体中文** or **English**.
The desktop updates the open panel, menu and pinned readings in place. The CLI
reads the same preference on each invocation. Under the existing `[appearance]`
table in `config.toml`, set `language = "system"`, `"zh-CN"` or `"en"`.
Omitting the key follows the system. The explicit choice wins. System mode
reads the first UI language at startup on macOS (including Finder launches)
and Windows. On Linux, LANGUAGE takes precedence over LC_ALL, LC_MESSAGES
and LANG except for the C/POSIX locale. Simplified Chinese includes zh,
zh-Hans, zh_CN.UTF-8, zh-SG and zh-MY. Other locales fall back to English.
Restart after changing the OS language. Commands, JSON, IDs, user names,
model names and external plugin data keep their original representation.

To add a language, extend the paired messages in
[`messages.in`](crates/core/src/messages.in), keeping the English keys and the
number and order of `{}` arguments. Extend locale selection and catalogue
lookup in [i18n.rs](crates/core/src/i18n.rs), add a native language name to the
General picker, then run `cargo test --workspace` and check both panel widths.

## Appearance and terminal output

Select System, Light or Dark in Settings. New configurations follow System.
Existing appearance.light values remain explicit (true for Light, false for
Dark). Choosing System removes this key and leaves reduce_transparency
unchanged. PulseBar observes AppKit effective appearance, Windows app theme
registry changes, or GNOME and GTK theme signals. A Linux desktop without a
matching signal may require manual selection. Menu bar colors belong to the OS.

Run `pulsebar status` for grouped readings. Narrow terminals use wrapped
rows or stacked fields. Pipes default to 96 columns and respect COLUMNS.
Use `pulsebar status --json` for machine-readable snapshots and inspect
the exit code for configuration and credential errors.

An active threshold remains latched while the same monitor is paused or
its limit changes without a recovery. A normal reading rearms the alert.
Removing the alert or changing accounts clears its state.

### Display and indicator behavior

- On macOS the panel uses the status item and the screen's visible frame in
  points. In mirrored menu bars, a pointer on another menu bar selects that
  screen. The button inherits system tint independently of the panel theme.
- Windows uses the notification icon rectangle when available and the cursor
  otherwise. Placement uses the nearest monitor's work area and DPI. Acrylic
  failure and Reduce transparency select an opaque panel.
- Linux needs GTK 3 and a display. For the tray use an AppIndicator host plus
  libayatana-appindicator3.so.1 or libappindicator3.so.1. Select **Show PulseBar**
  or **Settings** in its menu. The host owns button mappings. X11 uses the
  pointer at menu activation and the monitor work area because AppIndicator
  does not expose the icon rectangle. Wayland places the window itself.
  No compositor or RGBA visual means an opaque background. Without a tray
  host, bind `pulsebar-desktop --panel` to a launcher. This Linux-only
  command skips indicator creation and exits on blur. It is a separate
  single-use session. Use it instead of starting a background instance.

Packaging collects the target's normal Rust dependencies from the locked
Cargo tree offline after the build. Keep LICENSE and ThirdPartyNotices
alongside the binaries. The macOS bundle includes its own copy in Resources
before signing. See third-party/README.md for supplemental sources and scope.
For other targets run `python scripts/notices.py stage package TARGET` and
`python scripts/notices.py verify package TARGET` from the repository root,
replacing TARGET with the Rust target triple used to build the binaries.
