"""Isolated local-only dashboard fixtures for an unconfigured desktop."""

import time, sys, tempfile, os
from pathlib import Path
from measure import process, send, wait_for
from window_check import compile_probe, capture

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)


def cmd(v):
    send(app, v)
    time.sleep(0.35)


def shot(n):
    capture(probe, app, out / (n + ".png"))


def stub(name, body):
    path = Path(t) / name
    path.write_text("#!/bin/sh\nset -eu\n" + body)
    path.chmod(0o700)


def count():
    return (Path(t) / "calls").read_text().count("start")


binary = os.getenv("PB_TEST_APP", "target/release/pulsebar-desktop")
with tempfile.TemporaryDirectory() as t:
    probe = compile_probe(Path(t))
    stub(
        "codex",
        """
echo start >> "$PB_TEST/calls"
if test -f "$PB_TEST/block"; then echo $$ > "$PB_TEST/job"; exec /bin/sleep 30; fi
read -r init
echo '{"id":1,"result":{}}'
read -r ready
read -r limits
echo '{"id":2,"result":{"rateLimits":{"primary":{"windowDurationMins":300,"usedPercent":99.5,"resetsAt":RESET},"secondary":{"windowDurationMins":10080,"usedPercent":32}},"rateLimitsByLimitId":{"extra":{"primary":{"windowDurationMins":300,"usedPercent":36}}}}}'
""".replace(
            "RESET", str(int(time.time()) + 7600)
        ),
    )
    stub("agy", "exit 1")
    os.environ.pop("PULSEBAR_AGY_HOME_B", None)
    stub("claude", r"""case "$1" in
    --version) echo 2.1.357;;
    auth) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty"}';;
    --safe-mode)
      printf 'Claude Code v2.1.357\n>\n'
      IFS= read -r line
      test "$line" = /usage
      printf 'Current session\n25%% used\nCurrent week (all models)\n74%% used\n'
      exec /bin/sleep 2;;
    *) touch "$PB_TEST/unsafe"; exit 3;;
    esac""")
    for key in list(os.environ):
        if key.startswith(("ANTHROPIC_", "CLAUDE_", "PULSEBAR_CLAUDE_", "CODEX_")):
            del os.environ[key]
    os.environ.update(PB_TEST=t, HOME=t, PATH=t + os.pathsep + os.environ["PATH"])
    with process(
        [
            "--pin",
            "--show",
            "--subscriptions",
            "--temporary-credentials",
            *sys.argv[2:],
        ],
        'tray=["codex-subscription","claude-subscription"]\ntray_graphs=true\npanel_order=["codex-subscription","claude-subscription"]\n',
        binary,
    ) as (app, log, _):
        wait_for(app, log, "Glass true")
        time.sleep(2)
        for _ in range(5):
            send(app, "refresh")
        time.sleep(1)
        assert count() == 1
        cmd("app-light")
        shot("light")
        cmd("app-dark")
        shot("dark")
        cmd("click 121 89")
        shot("detail")
        cmd("settings")
        shot("settings")
        cmd("show")
        cmd("pin claude-subscription")
        cmd("pin @week:codex-subscription")
        assert "@week:codex-subscription" in (log.parent / "config.toml").read_text()
        cmd("settings")
        shot("week")
        cmd("click 155 62")
        shot("order")
        import tomllib

        def config():
            return tomllib.loads((log.parent / "config.toml").read_text())

        width = (
            320
            if "--narrow-probe" in sys.argv
            else 360 if "--wide-probe" in sys.argv else 352
        )
        cmd(f"click {width-96} 131")
        assert config()["panel_order"][:2] == [
            "claude-subscription",
            "codex-subscription",
        ]
        cmd(f"click {width-53} 131")
        assert config()["panel_hidden"] == ["claude-subscription"]
        cmd(f"click {width-53} 131")
        cmd(f"click {width-131} 165")
        assert config()["panel_order"][:2] == [
            "codex-subscription",
            "claude-subscription",
        ]
        cmd("click 265 62")
        shot("general")
        cmd("show")
        cmd("toggle codex-subscription")
        assert "codex-subscription" in config()["disabled"]
        shot("disabled")
        Path(t, "block").touch()
        cmd("toggle codex-subscription")
        for _ in range(40):
            if Path(t, "job").exists():
                break
            time.sleep(0.1)
        pid = int(Path(t, "job").read_text())
        cmd("toggle codex-subscription")
        time.sleep(0.5)
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            pass
        else:
            raise AssertionError("child not reaped")
        assert not Path(t, "unsafe").exists()
        Path(t, "block").unlink()
        cmd("toggle codex-subscription")
        persisted = (log.parent / "config.toml").read_text()
        print(
            "Refresh coalesced, isolated CLI, disable and child reaping passed"
        )
    stub(
        "claude",
        """case "$1" in
    --version) echo 2.1.357;;
    auth) echo '{"loggedIn":false}';;
    esac""",
    )
    with process(
        ["--show", "--subscriptions", "--pin", "--temporary-credentials"],
        persisted,
        binary,
    ) as (app, log, _):
        wait_for(app, log, "Glass true")
        time.sleep(1)
        assert config()["tray"] == ["codex-subscription", "@week:codex-subscription"]
        shot("restart")
        cmd("settings")
        shot("saved")
