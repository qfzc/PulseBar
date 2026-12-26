"""Isolated macOS visual review. All three CLI commands are local stubs."""

from pathlib import Path
import sys, tempfile, time, os, json, random, tomllib, re, subprocess
from measure import process, send, wait_for
from window_check import compile_probe, capture

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
binary = Path(sys.argv[2]).resolve()
mode = sys.argv[3]
baseline = "--baseline" in sys.argv
flags = ["--pin", "--show", "--temporary-credentials"]


def stub(name, body):
    p = root / name
    p.write_text("#!/bin/sh\nset -eu\n" + body)
    p.chmod(0o700)


def frame(i):
    n = points[i]
    cards = [
        dict(
            type="Sparkline", label="CPU", points=points[: i + 1], current_text=f"{n}%"
        ),
        dict(
            type="MetricValue",
            label="Down / Up",
            value=f"{down[i]} / {up[i]}",
            unit="KiB/s",
        ),
        dict(
            type="StatusList",
            items=[
                dict(title=f"CPU {j}", badge=f"{v}%", subtitle="", action_id=None)
                for j, v in enumerate([14, 24, 53, 17, 20, 35, 10, 32, 11, 16])
            ],
        ),
    ]
    for key, u, t in [("Disk", 584, 1024), ("Memory", 20, 30), ("Swap", 1, 8)]:
        cards.append(dict(type="ProgressBar", label=key, used=u, total=t, unit="GiB"))
    send(
        app,
        "frame "
        + json.dumps(
            dict(id="sys-core", name="System", summary=f"CPU {n:.0f}%", cards=cards)
        ),
    )


def cmd(command):
    send(app, command)
    time.sleep(0.35)
    return tomllib.loads((log.parent / "config.toml").read_text())


def shot(label, command=None):
    if command:
        cmd(command)
    dest = out / f"{mode}-{label}.png"
    capture(probe, app, dest)
    if label in ("light", "dark"):
        expected = {
            "before": (320, 300),
            "compact": (320, 300),
            "combined": (352, 458),
            "wide": (360, 458),
            "narrow": (320, 458),
            "custom": (352, 480),
        }
        if mode in expected:
            png = dest.read_bytes()
            w, h = (int.from_bytes(png[i : i + 4], "big") for i in (16, 20))
            assert (w, h) in [
                (a * scale, b * scale) for a, b in [expected[mode]] for scale in (1, 2)
            ], (mode, w, h)


with tempfile.TemporaryDirectory() as t:
    root = Path(t)
    probe = compile_probe(root)
    for k in list(os.environ):
        if k.startswith(("PULSEBAR_", "ANTHROPIC_", "CLAUDE_", "CODEX_", "GEMINI_")):
            del os.environ[k]
    os.environ.update(HOME=t, PATH=f"{t}:/usr/bin:/bin:/usr/sbin")
    stub(
        "codex",
        """read -r init
echo '{"id":1,"result":{}}'
read -r ready
read -r limits
echo '{"id":2,"result":{"rateLimits":{"primary":{"windowDurationMins":300,"usedPercent":99.5,"resetsAt":RESET},"secondary":{"windowDurationMins":10080,"usedPercent":32}}}}'
""".replace(
            "RESET", str(int(time.time()) + 7600)
        ),
    )
    stub(
        "claude",
        r"""case "$1" in
    --version) echo 2.1.357;;
    auth) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty"}';;
    --safe-mode)
      printf 'Claude Code v2.1.357\n>\n'
      IFS= read -r line
      test "$line" = /usage
      printf 'Current session\n25%% used\nCurrent week (all models)\n74%% used\n'
      exec /bin/sleep 2;;
    *) exit 3;;
    esac""",
    )
    groups = [
        dict(
            name=name,
            buckets=[
                dict(window="5h", remaining_fraction=x),
                dict(window="weekly", remaining_fraction=y),
            ],
        )
        for name, x, y in [
            ("Gemini Models", 0.62, 0.81),
            ("Claude and GPT models", 0.47, 0.33),
        ]
    ]
    if mode == "edge":
        groups[0]["buckets"] = [dict(window="weekly", remaining_fraction=0.9999)]
        groups[1]["buckets"] = [
            dict(window="5h", remaining_fraction=0),
            dict(window="weekly", remaining_fraction=1),
        ]
        groups.append(
            dict(
                name="Very Long Research Models With A Complicated Title",
                buckets=[dict(window="daily", remaining_count=8)],
            )
        )
        stub(
            "claude",
            """case "$1" in
          --version) echo 2.1.357;;
          auth) echo '{"loggedIn":false}';;
          *) exit 3;;
        esac""",
        )
    if mode in ("combined", "history", "narrow"):
        for i, g in enumerate(groups):
            for j, b in enumerate(g["buckets"]):
                b["reset_time"] = time.strftime(
                    "%Y-%m-%dT%H:%M:%SZ",
                    time.gmtime(time.time() + 11280 + 900 * i + 172800 * j),
                )
    data = json.dumps(
        dict(status="SUCCESS", num_turns=0, command=dict(data=dict(groups=groups)))
    )
    stub(
        "agy",
        """case "$*" in
 --help) echo 'usage Show account quota usage';;
 'usage --help') echo '--json';;
 'usage --json') echo '%s';;
 *) exit 1;;
esac"""
        % data,
    )
    if mode != "hardware":
        flags += ["--layout-replay", "--subscriptions"]
    if mode in ("wide", "old", "narrow", "compact"):
        flags += ["--" + ("wide" if mode == "old" else mode) + "-probe"]
    if mode == "narrowmulti":
        flags += ["--narrow-probe"]
    if mode == "limited":
        flags += ["--narrow-probe", "--small-tray"]
    if mode == "before":
        flags += ["--compact-probe"]
    config = "tray=[]\n"
    if mode == "hardware":
        config = ""
    if mode == "subscriptions":
        config += 'disabled=["sys-core","gpu-local"]\n'
    if mode == "custom":
        config += 'panel_order=["codex-subscription","@network","@disk","sys-core","@memory","gpu-local","claude-subscription","antigravity-subscription"]\n'
    random.seed(20)
    points = [round(random.uniform(10, 28), 1) for i in range(59)] + [23.2]
    points[33:39] = [39, 51, 73.4, 61, 45, 28]
    down = [
        int(random.uniform(100, 17000 if 32 < i < 42 else 6500)) for i in range(59)
    ] + [12698]
    up = [int(random.uniform(10, 7000 if 32 < i < 42 else 2800)) for i in range(59)] + [
        1843
    ]
    with process(flags, config, binary) as (app, log, _):
        wait_for(app, log, "Glass true")
        if mode not in ("hardware", "subscriptions"):
            for i in range(60):
                frame(i)
                time.sleep(0.02 if mode != "history" else 0.5)
            cmd(
                "frame "
                + json.dumps(
                    dict(
                        id="gpu-local",
                        name="Graphics",
                        summary="GPU 10%",
                        cards=[
                            dict(type="MetricValue", label="GPU", unit="%", value="10")
                        ],
                    )
                )
            )
        time.sleep(1.7)
        cmd("show")
        cmd("hover 165 22")
        cmd("app-light")
        if "--i18n" in sys.argv and mode in ("combined", "narrow"):
            from i18n_review import review

            review(app, log, probe, out, mode, cmd, shot)
            sys.exit(0)
        shot("light", "hover 165 22")
        cmd("app-dark")
        shot("dark", "hover 165 22")
        if mode in ("multi", "limited", "narrowmulti"):
            import multi_review

            keys, saved = multi_review.check(app, log, probe, out, mode, cmd, shot)
        if mode in ("combined", "history", "narrow", "hardware"):
            cmd("app-light")
            shot("cpu", "click 57 92")
            shot("hover", "hover 205 156")
            cmd("click 28 23")
            if mode != "hardware":
                cmd("app-dark")
                shot("group", "click 86 343")
            if mode in ("combined", "narrow"):
                pin_x = 280 if mode == "narrow" else 312
                first = "@agy-a:Gemini Models · 5h"
                second = "@agy-a:Claude and GPT models · 7d"
                assert cmd(f"click {pin_x} 87")["tray"] == [first]
                assert cmd(f"click {pin_x} 293")["tray"] == [first, second]
                shot("pinned", "hover 125 23")
                cmd("size")
                rect = re.findall("Tray rect ([0-9,]+)", log.read_text())[-1]
                x, y, w, h = map(int, rect.split(","))
                assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
                subprocess.run(
                    ["screencapture", "-x", "-R" + rect, out / f"{mode}-tray.png"],
                    check=True,
                )
                cmd("click 28 23")
                shot("quota-hover", "hover 181 287")
                shot("missing-time", "hover 267 288")
                for x in [171, 263] * 8:
                    send(app, f"hover {x} 317")
                shot("fast-return", "hover 172 316")
                shot("model-week", "hover 266 399")
                shot("reset-restored", "hover 124 20")
                shot("codex", "click 95 290")
                cmd("click 28 23")
            shot("settings", "click " + ("285" if mode == "narrow" else "318") + " 21")
            if mode in ("combined", "narrow"):
                shot("picks", "scroll 1")
                cmd("app-light")
                shot("settings-light", "scroll 0")
                if not baseline:
                    assert cmd(f"click {pin_x-98} 204")["tray"] == [second]
                    shot("removed", "hover 112 21")
                    assert cmd(f"click {pin_x-98} 204")["tray"] == []
                    shot("empty", "hover 112 21")
                    cmd("pin " + first)
                    assert cmd("pin " + second)["tray"] == [first, second]
                shot("light-bottom", "scroll 1")
                if not baseline:
                    shot("sticky-switch", "click 159 56")
                    cmd("click 64 55")
                cmd("app-dark")
                cmd("scroll 0")
                shot("overview-options", "click 167 56")
                shot("general", "click 280 56")
                cmd("click 28 23")
                cmd("status-click")
                wait_for(app, log, "Closed")
                cmd("status-click")
                wait_for(app, log, "Local status hit true", 2)
                wait_for(app, log, "Panel visible=true", 2)
                shot("reopened")
                persisted = (log.parent / "config.toml").read_text()
                cmd("app-light")
                shot("network", "click 120 171")
                shot("network-hover", "hover 198 125")
                shot("upload-hover", "hover 219 275")
                cmd("show")
                shot("memory", "click 275 87")
        if mode == "edge":
            shot("bottom", "scroll 1")
            shot("single-week", "hover 267 370")
            shot("missing-window", "hover 175 370")
            shot("group", "detail antigravity-subscription")
            cmd("show")
            for key in ("sys-core", "gpu-local"):
                cmd("frame " + json.dumps(dict(id=key, name=key, summary="", cards=[])))
            shot("gap", "scroll 0")
        if mode in ("before", "compact", "custom"):
            shot("bottom", "scroll 1")
        if mode == "compact":
            shot("footer", "hover 155 129")
        if mode == "hardware":
            cmd("hover 160 20")
            for k in ("@memory", "@disk", "gpu-local", "@network"):
                shot(k.strip("@"), "detail " + k)
        assert "Surface fallback" not in log.read_text()
    if mode in ("combined", "narrow"):
        with process(flags, persisted, binary) as (app, log, _):
            wait_for(app, log, "Glass true")
            time.sleep(2)
            assert cmd("settings")["tray"] == [first, second]
            shot("persisted", "scroll 0")

    if mode in ("multi", "limited", "narrowmulti"):
        with process(flags, saved, binary) as (app, log, _):
            wait_for(app, log, "Glass true")
            for i in range(60):
                frame(i)
                time.sleep(0.02)
            cmd(
                "frame "
                + json.dumps(
                    dict(
                        id="gpu-local",
                        name="Graphics",
                        summary="GPU 10%",
                        cards=[
                            dict(type="MetricValue", label="GPU", unit="%", value="10")
                        ],
                    )
                )
            )
            time.sleep(2)
            cfg = cmd("settings")
            assert cfg["tray"] == keys and cfg["tray_graphs"]
            multi_review.capture(log, out, mode, cmd, "restarted")
            shot("restart", "hover 140 22")
            for key in keys:
                cfg = cmd("pin " + key)
            assert cfg["tray"] == []
            shot("cleared", "scroll 0")
        if mode == "multi":
            with process(["--pin", "--temporary-credentials"], "", binary) as (
                app,
                log,
                _,
            ):
                multi_review.menu(app, log, probe, out)
