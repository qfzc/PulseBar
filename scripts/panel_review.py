"""Real panel clicks plus opt-in, isolated input/size fixtures for edge layouts."""

from memory_trial import extract, process, wait_for, send, compile_probe
from window_check import capture
from pathlib import Path
import json, time, tempfile, sys, tomllib, subprocess as sp, re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread


def command(value):
    send(a, value)
    time.sleep(0.42)
    return tomllib.loads((l.parent / "config.toml").read_text())


def shot(name, action=None):
    if action:
        command(action)
    capture(probe, a, out / (name + ".png"))


def frame(key, values, rate=None):
    cpu = key == "sys-core"
    label = "CPU" if cpu else "GPU"
    value = f"{values[-1]}%" if values else "Unknown"
    cards = (
        [dict(type="Sparkline", label=label, points=values, current_text=value)]
        if cpu
        else [dict(type="MetricValue", label=label, value=value, unit="")]
    )
    if cpu:
        cards.append(
            dict(
                type="MetricValue",
                label="Down / Up",
                value=rate or "Unknown",
                unit="KiB/s",
            )
        )
    send(
        a,
        "frame "
        + json.dumps(
            dict(name=label, id=key, summary=label + " " + value, cards=cards)
        ),
    )


def tray(name, i):
    send(a, "size")
    wait_for(a, l, "Tray rect ", i)
    rect = re.findall("Tray rect ([0-9,]+)", l.read_text())[-1]
    x, y, w, h = map(int, rect.split(","))
    print(name, "width", w, flush=True)
    assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
    sp.run(["screencapture", "-x", "-R" + rect, out / (name + ".png")], check=True)


class Local(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(
            json.dumps(
                {
                    "data": {
                        "balance": 1234567890123456789,
                        "today_actual_cost": "900000000001.25",
                    }
                }
            ).encode()
        )


out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    probe = compile_probe(root)
    if "dev" in sys.argv:
        b, c = (
            "target/release/pulsebar-desktop",
            Path("examples/config.toml").read_text(),
        )
    else:
        b, c, _ = extract(
            root,
            "arm64",
            (
                "0.2.10"
                if "0.2.10" in sys.argv
                else ("0.1.7" if "0.1.7" in sys.argv else "0.1.6")
            ),
        )
    if "normal" in sys.argv:
        with process(["--show", "--pin"], c, b) as (a, l, _):
            wait_for(a, l, "Glass true")
            time.sleep(7)
            shot("overview")
            shot("hover", "hover 94 155")
            shot("memory", "click 130 232")
            shot("back", "click 27 29")
            shot("disk", "click 110 355")
            command("click 27 29")
            shot("settings", "click 310 30")
            shot("order", "scroll 1")
            if "sort" in sys.argv:
                before = command("click 207 305")
                assert not before.get("panel_order")
                after = command("click 246 305")
                print("down", after.get("panel_order"), flush=True)
                assert (
                    after["panel_order"][:2] == ["gpu-local", "sys-core"]
                    and after["tray"] == before["tray"]
                )
                shot("moved")
                restored = command("click 207 341")
                assert restored["panel_order"][:2] == ["sys-core", "gpu-local"]
                assert (
                    command("click 246 443")["panel_order"] == restored["panel_order"]
                )
                assert command("click 246 305")["panel_order"] == after["panel_order"]
                assert command("pin @memory")["panel_order"] == after["panel_order"]
                command("show")
                shot("reordered")
                persisted = (l.parent / "config.toml").read_text()
        if "sort" in sys.argv:
            with process(["--pin", "--show"], persisted, b) as (a, l, _):
                wait_for(a, l, "Glass true")
                assert command("size")["tray"] == ["sys-core", "@memory"]
                shot("persisted")
    if "tray" in sys.argv:
        with process([], c, b) as (a, l, _):
            wait_for(a, l, "Tray created")
            command("pin gpu-local")
            command("graphs")
            time.sleep(9)
            tray("tray-live", 1)
            command("pin gpu-local")
            command("pin @network")
            time.sleep(2)
            tray("tray-network", 2)
            command("pin @network")
            command("pin @memory")
            command("graphs")
            cfg = command("size")
            assert cfg["tray"] == ["sys-core", "@memory"]
            tray("tray-compact", 4)
    if "theme" in sys.argv:
        with process(["--show", "--pin"], c, b) as (a, l, _):
            wait_for(a, l, "Glass true")
            command("click 310 28")
            assert command(
                "click 171 105" if "0.2.10" in sys.argv else "click 297 105"
            )["appearance"]["light"]
            command("click 28 30")
            shot("light")
            shot("light-memory", "click 130 231")
            command("click 27 28")
            command("solid")
            wait_for(a, l, "Glass false")
            shot("opaque")
            command("solid")
            wait_for(a, l, "Glass true", 2)
            shot("glass-restored")
        sp.run(["python3", "scripts/focus.py", b, out / "focus-reopen.png"], check=True)
    if "small" in sys.argv:
        with process(["--show", "--pin", "--compact-probe"], c, b) as (a, l, _):
            wait_for(a, l, "Glass true")
            time.sleep(2)
            shot("small")
            shot("small-bottom", "scroll 1")
            command("scroll 0")
            shot("small-memory", "click 100 222")
            shot("small-return", "click 26 26")
            shot("small-settings", "click 290 28")
            shot("small-order", "scroll 1")
    if "replay" in sys.argv:
        cfg = 'tray=["sys-core","gpu-local"]\ntray_graphs=true\npanel_hidden=["@disk","@memory"]'
        with process(
            ["--show", "--pin", "--compact-probe", "--layout-replay"], cfg, b
        ) as (a, l, _):
            wait_for(a, l, "Glass true")
            for i, v in enumerate([0, 9, 99, 100], 1):
                frame("sys-core", [0, 9, 99, 100][:i], "1023.9 / 0.0")
                frame("gpu-local", [v])
                time.sleep(0.45)
                if i in (1, 4):
                    shot("fixture-" + str(v))
                tray("metric-" + str(v), i)
            command("pin gpu-local")
            command("pin @network")
            for i, rate in enumerate(
                ["0.0 / 0.0", "1023.9 / 1024000.0", "1024.0 / 1024.0", None], 5
            ):
                frame("sys-core", [100], rate)
                time.sleep(0.5)
                tray("network-" + str(i), i)
            frame("gpu-local", [])
            time.sleep(0.45)
            shot("fixture-gap")
    if "account" in sys.argv:
        with ThreadingHTTPServer(("127.0.0.1", 0), Local) as server:
            Thread(target=server.serve_forever, daemon=True).start()
            name = "LongAccountNameThatWillNotFitIntoOneLineOfTheDashboard"
            cfg = f'disabled=["sys-core","gpu-local"]\ntray=["ai-proxy/{name}","@today:ai-proxy/{name}"]\n[[sources]]\nname="{name}"\nkind="sub2api"\nurl="http://127.0.0.1:{server.server_port}/"'
            with process(["--show", "--pin", "--compact-probe"], cfg, b) as (a, l, _):
                wait_for(a, l, "Glass true")
                time.sleep(0.8)
                shot("account")
                tray("balance-tray", 1)
                shot("account-detail", "click 130 112")
                shot("account-return", "click 26 28")
            server.shutdown()
