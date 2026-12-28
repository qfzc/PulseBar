"""Exercise real timers and cancellation with a disposable Bailian CLI."""

from pathlib import Path
import os, sys, tempfile, time, tomllib

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from measure import process, send, wait_for

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    os.environ.clear()
    os.environ.update(HOME=tmp, TMPDIR=tmp, PATH=tmp + ":/usr/bin:/bin:/usr/sbin")
    stub = root / "bl"
    stub.write_text(
        """#!/bin/sh
set -eu
echo $$ >> "$HOME/calls"
if test -e "$HOME/block"; then echo $$ > "$HOME/pid"; exec /bin/sleep 60; fi
echo '{"hasQuotaData":true,"per1WeekPercentage":0.9}'
"""
    )
    stub.chmod(0o700)
    cfg = """disabled=['codex-subscription','claude-subscription','antigravity-subscription','antigravity-subscription-b','sys-core','gpu-local']
tray=['@quota:7d:plan/Trial']
[[sources]]
name='Trial'
kind='bl-token'
seconds=30
balance_alert=15.0
url='https://bailian.console.aliyun.com'
"""

    def calls():
        return len((root / "calls").read_text().splitlines())

    with process(
        ["--pin", "--show", "--subscriptions", "--temporary-credentials"],
        cfg,
        "target/release/pulsebar-desktop",
    ) as (app, log, _):
        wait_for(app, log, "Simulated threshold notification")
        for _ in range(4):
            send(app, "refresh")
        time.sleep(1)
        assert calls() == 1
        deadline = time.monotonic() + 34
        while calls() < 2 and time.monotonic() < deadline:
            time.sleep(0.2)
        time.sleep(0.5)
        assert (
            calls() == 2
            and log.read_text().count("Simulated threshold notification") == 1
        )
        print("Automatic poll, manual cooldown and alert dedup passed", flush=True)
        (root / "block").touch()
        send(app, "toggle plan/Trial")
        time.sleep(0.6)
        assert (
            "plan/Trial"
            in tomllib.loads((log.parent / "config.toml").read_text())["disabled"]
        )
        send(app, "toggle plan/Trial")
        # The previous identity retains the manual deadline across a quick toggle.
        deadline = time.monotonic() + 33
        while not (root / "pid").exists() and time.monotonic() < deadline:
            time.sleep(0.2)
        pid = int((root / "pid").read_text())
        send(app, "toggle plan/Trial")
        time.sleep(1)
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            print("Pausing killed the outstanding CLI", flush=True)
        else:
            raise AssertionError("CLI still running")
        assert calls() == 3
