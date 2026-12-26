"""macOS protocol fixture. No login, model, credentials or real CLI."""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time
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


with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
    d = Path(tmp)
    (d / "home/.claude").mkdir(parents=True)
    sp.run(["cc", "scripts/control_fixture.c", "-o", d / "claude"], check=True)
    pid = d / "child"
    env = dict(HOME=str(d / "home"), PATH=tmp, PULSEBAR_HOME=tmp, PB_COUNTER=str(pid))
    cfg = 'disabled=["sys-core","gpu-local","codex-subscription"]'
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
