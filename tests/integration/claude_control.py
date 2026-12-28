"""macOS protocol fixture. No login, model, credentials or real CLI."""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from measure import process, send, wait_for


def ended(path):
    pid = int(path.read_text())
    for _ in range(30):
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.1)
    raise AssertionError("control child still running")


with tempfile.TemporaryDirectory() as tmp:
    d = Path(tmp)
    (d / "home/.claude").mkdir(parents=True)
    sp.run(["cc", Path(__file__).with_name("fixtures") / "control_fixture.c", "-o", d / "claude"], check=True)
    pid = d / "child"
    env = dict(HOME=str(d / "home"), PATH=tmp, PULSEBAR_HOME=tmp, PB_COUNTER=str(pid))
    cfg = 'disabled=["sys-core","gpu-local","codex-subscription","antigravity-subscription","antigravity-subscription-b"]'
    (d / "config.toml").write_text(cfg)
    for mode, expected in [
        ("null", "control_empty"),
        ("false", "control_not_available"),
        ("hang", "timeout"),
    ]:
        out = sp.check_output(
            [sys.argv[1], "status", "--json"], env=dict(env, PB_FIXTURE=mode), timeout=22
        )
        r = json.loads(out)[0]["subscription"]
        assert r["error"] == expected and not r["available"], r["error"]
        if mode == "hang":
            ended(pid)
            pid.unlink()
        print(mode, expected, "OK")
    profile = d / "profile"
    profile.mkdir()
    epoch = int(time.time())
    out = sp.check_output(
        [sys.argv[1], "status", "--json"],
        env=dict(env, CLAUDE_CONFIG_DIR=str(profile), PB_EPOCH=str(epoch)),
        timeout=22,
    )
    reading = json.loads(out)[0]["subscription"]
    assert reading["source"] == "claude-control"
    for key, seconds, left in [("five_hour", 8100, 12), ("seven_day", 363600, 78)]:
        assert reading[key]["resets_at"] == epoch + seconds
        assert reading[key]["remaining_percent"] == left
    assert pid.read_text() == "usage\n"
    pid.unlink()
    os.environ.clear()
    os.environ.update(env, PB_FIXTURE="hang")
    with process(["--subscriptions", "--temporary-credentials"], cfg, sys.argv[2]) as (app, log, _):
        wait_for(app, log, "Tray created")
        for _ in range(50):
            if pid.exists():
                break
            time.sleep(0.1)
        assert pid.exists()
        send(app, "toggle claude-subscription")
        ended(pid)
        print("Disabling Claude cancelled the isolated control request")
