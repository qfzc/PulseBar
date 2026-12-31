# PulseBar 0.3.2 for macOS · installation and verification

Choose arm64 for Apple Silicon or x86_64 for Intel. Both the app and CLI
have local ad hoc signatures. There is no Developer ID signature or Apple
notarization. Check the zip with the supplied SHA256SUMS before extracting.
If macOS blocks a downloaded build, use a trusted source build instead.
Do not disable Gatekeeper.

Open Terminal in the extracted directory. These commands use an isolated
temporary directory for configuration. Alongside hardware, PulseBar checks
subscription limits via installed Codex, Claude Code and Antigravity CLIs. These programs
can use your existing sign-in and contact their own services. No proxy setup
is required. To skip all subscription checks, set the copied config's disabled list to
["codex-subscription", "claude-subscription", "antigravity-subscription", "antigravity-subscription-b"] before running either program.
PULSEBAR_HOME isolates PulseBar settings only.

```sh
export PULSEBAR_HOME="$(mktemp -d)"
cp config.toml "$PULSEBAR_HOME/config.toml"
./pulsebar --version
./PulseBar.app/Contents/MacOS/pulsebar-desktop --version
./pulsebar status --json
./PulseBar.app/Contents/MacOS/pulsebar-desktop --show
```

Click the status icon to toggle the dashboard. It hides on focus loss,
including when a second copy takes focus. Try one architecture at a time. Right-click to refresh,
open settings or quit. Use Settings to pin summaries, adjust
thresholds or change appearance. Hardware metrics may be unavailable.

Double-clicking PulseBar.app in Finder normally uses the default
~/.config/pulsebar directory. It may activate previously configured
providers or external programs. Use the Terminal instructions for an isolated
run. No installation or account is required. See README.md for details.

## Local subscription limits

The overview shows reported windows only for Codex. A weekly-only response uses the weekly column and any existing default Codex pin. See [coding plan setup](docs/coding-plans.md) for optional providers. A missing window means the CLI
did not supply it. It is never inferred from usage logs or proxy balances.
For 79% used, both the overview and detail bars fill to 79%. Check the second line in details or hover a quota cell to see 21% remaining and local reset time in the footer. Only the earliest known
future reset is highlighted on the overview. Click the provider for
grouped windows, pin actions, source and sample time.
After switching accounts in the official app, refresh or restart PulseBar.
Manual refresh has a 30-second minimum and respects provider throttling.

Open Settings → Menu bar to pin any available windows. Overview lets you
reorder or hide rows. To stop collection, disable the monitor in General.
See docs/subscriptions.md for CLI requirements and snapshot limitations.

## Optional proxy account setup

Open Settings → General → AI accounts → + Add. Select new-api, sub2api or one-api.
Give the account a unique name and an HTTPS base URL. Enter the provider's
numeric user ID if needed, then its access token or Cookie header value.
The system credential store is shared even when PULSEBAR_HOME is isolated.
To check the interface without a real account, leave these fields empty and use only
a loopback fixture you control. Save starts collection immediately.

Choose Balance or Today below the account to pin it. Two pins are allowed.
Q means raw quota. The low balance limit uses the same units as the provider
balance. Leave it empty to disable. A reading at or below the limit can
notify once until it recovers. CPU, memory and dedicated VRAM use upper
percentage limits. Apple shared RAM is covered by Memory.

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

Edit checks the token and Cookie separately. Leave a verified field blank
to keep its current value at the same destination. Enter every missing
or legacy value before saving. If one is still needed, the draft stays
open and the original configuration is unchanged. After a store error,
unlock the system store and retry. Verify the URL and provider before
replacing any mismatched credential.
Changing the provider or URL clears both fields and requires fresh credentials
if previously configured. Back or Escape discards unsaved changes. Use
Tab and Shift+Tab to move between inputs. Remove requires confirmation.
The app keeps old credential entries because another configuration may use them.
For additional provider types and custom fields see README.md.

Switching providers resets user ID, custom field mappings, credential inputs
and the old alert. Saving commits the reset. Back cancels it. Focus loss
hides the panel and keeps the masked draft in memory until you return,
cancel, save or quit. Legacy unbound CLI entries must be entered again.
For CLI setup, declare the reference in the config before running secret set.

In the menu bar ! means a failed reading and — means missing or pending data.
When a provider is cooling down, Refresh all shows the retry time in UTC. The notice disappears once another request is
allowed. Repeated clicks do not restart the cooldown.

## Explore the dashboard

Hover over a chart to read a sample. Click CPU for individual cores,
Memory for capacity and swap, or Network for split rate histories.
The back arrow returns to the overview. The refresh check mark confirms
a request, and account limits still apply.

In Settings → Menu bar, select any readings. Use Remove near the
preview to unpin a reading. Scroll a wide preview horizontally to see its end. Toggle Mini charts, then select the Overview
tab and use the arrows to move rows up or down.
Hiding a row keeps collection active. Turn the monitor off to stop it.

Memory and disk detail show usage rings and capacities in GiB.
Swap shows a single status row when there is no allocation. The disk bar fills as usage increases.
The overview arrows only move overview rows. Use the arrows in Menu bar to change the separate pin order.
A +N suffix counts readings that do not fit. Open Settings → Menu bar to
see the entire list. Remove all readings for icon-only mode. Long account amounts may use
scientific notation in the menu bar. Open the account for the full value.

On Apple Silicon, Shared memory is the machine-wide pool used by the CPU
and GPU. Open GPU to see its own load sample and a reminder about the shared
pool. The default CPU status item and live mini charts use native macOS titles.


## Appearance and terminal output

Select System, Light or Dark in Settings → General. New configurations follow System.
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

## Subscription limits

Open Antigravity, Codex or Claude to see the current source and last check. A dash means
the CLI did not supply a reading. A missing reset time stays unknown.

**Already signed in?** In Claude → Choose profile, use Browse… to choose the
Claude Code configuration folder, or drop it or paste its absolute path.
Preview limits checks the folder. Only Use profile saves the switch.

**Separate sign-in on macOS**. In Choose profile, select Sign in… and review
the explanation. Only Open sign-in launches the verified official client.
Complete the browser step yourself. Reopen PulseBar → Preview limits →
Use profile. Never paste a password, token or verification code into PulseBar.
Your default CLI login and the previous source stay unchanged during sign-in.

The launcher requires the signed native Claude Code 2.1.358 at
~/.local/bin/claude. If verification fails or the CLI needs an interactive
Terminal, choose Copy command and review it before running it yourself.
The Terminal fallback uses ~/.claude-pulsebar. Use only a trusted folder.
A separate login does not guarantee limits. Restore default CLI removes
the selection without deleting any profile. See docs/subscriptions.md.

### macOS editing

Use Command-Z and Shift-Command-Z to undo or redo ordinary account fields
and the Claude profile path. History lasts for this draft only and holds
up to 32 changes per field. Values over 4096 bytes reset history, as do
URLs with userinfo, query or fragment. Token and cookie fields have no history.
Editing the profile path requires another preview before switching.

## Licenses

Keep LICENSE and ThirdPartyNotices with the standalone CLI. The signed app
also contains both under PulseBar.app/Contents/Resources. The modified
iced_winit license is in ThirdPartyNotices/iced_winit/LICENSE.
