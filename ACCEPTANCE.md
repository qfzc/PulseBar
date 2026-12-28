# PulseBar acceptance checks

Use a clean checkout with stable Rust and the committed Cargo.lock. See
[README](README.md) for platform packages and [TRY](TRY.md) for an isolated run.

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --release --locked
```

## Desktop checks

- Start hidden. On macOS click the status icon, title, value and mini chart
  separately. Each should open the overview at the top. Click again to close.
- Open a detail or Settings, then click the status item to return home.
  Repeat after using the right-click Settings action. Check that the menu
  offers Refresh all, Settings and Quit.
- Leave a draft with a dummy account name. After losing focus, reopen the
  overview, go to Settings → General and resume the draft. Cancel without saving.
- Test zero, one and several pinned readings. Check reordering, removal,
  persistence and the horizontal preview against the menu bar. Verify that
  network rates and mini charts stay in their columns in both light and dark themes.
- Use a test configuration and synthetic fixtures for subscription checks.
  Consult [subscription sources](docs/subscriptions.md) before enabling providers.
  Missing windows should never be shown as zero usage.

## Packaging

The Package workflow tests and builds the desktop and CLI for both macOS
architectures, Windows and Linux. See the README for local macOS packaging and
negative archive checks. Keep generated archives and screenshots outside Git.

## Build scripts and optional integration tests

The Package workflow uses `scripts/package.py`, `scripts/package_regression.py`
and `scripts/notices.py`. The macOS checks import `measure.py` and
`window_check.py`. Local window checks also compile `window_pixels.swift`.
Developer scripts and test fixtures do not ship in the release archives.

Run the following checks separately from the repository root. The standard
Rust suite covers weekly-only and dual-window Codex responses, provider
parsing, notification recovery and disabled collectors.

- On macOS with Python 3.11+ and a release build, run
  `python3 -I tests/integration/plan_lifecycle.py`. It uses a disposable
  CLI to check refresh cooldown, alert deduplication and cancellation.
- With tccli, the Tencent Cloud Python SDK and requests available in an
  isolated Python environment, run `python3 -I tests/integration/tencent_sdk.py`.
  It uses synthetic STS data and a stub HTTP transport, and blocks socket connections.

## Maintaining checks

Keep packaging and smoke-test entry points in `scripts/`. Put new repeatable
regressions next to the Rust code or in `tests/integration/` when they need
separate processes or a native fixture. Check in only reusable tests with
synthetic inputs, documented prerequisites and a reproducible command.
Keep one-off screen captures, machine-specific probes and reports under
the ignored `scripts/local/` directory.

Run these checks from the repository root after a locked release build.
Use Python 3.11+ and a graphical macOS session for the full set.

- `python3 -I scripts/smoke.py` checks external plugin isolation, invalid
  output, timeouts and reload. It also runs on graphical Linux.
- `python3 -I tests/integration/desktop_reload.py` exercises configuration
  recovery, cancellation and HTTP 429 handling.
- `python3 -I tests/integration/cli_status.py target/release/pulsebar`
  verifies CLI text and JSON errors against a loopback server.
- `python3 -I tests/integration/credentials.py --desktop` builds a temporary
  workspace offline with a file-backed mock keyring. Cache dependencies with
  `cargo fetch --locked` first. Omit `--desktop` for CLI-only checks.
- `python3 -I tests/integration/claude_control.py target/release/pulsebar target/release/pulsebar-desktop`
  uses a C compiler and the macOS sandbox to check the Claude control protocol,
  timeout and cancellation without a real login.
- `python3 scripts/measure.py --seconds 60 hidden open cycled` measures
  macOS process CPU, RSS and redraws. For fixed input intervals run
  `python3 -I tests/benchmarks/tray_replay.py --ticks 30`. Run benchmarks
  separately from builds and other tests.
