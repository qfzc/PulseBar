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
