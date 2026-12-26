"""Isolated macOS checks on the extracted dashboard, including local-only input."""

from memory_trial import process, send, wait_for, extract, compile_probe
from window_check import capture
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import tempfile, threading, time, json, tomllib, subprocess as sp, re, sys

out = Path("dist/local-trial/0.1.5/evidence").resolve()
out.mkdir(parents=True, exist_ok=True)


class Stub(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(403 if "deny" in self.path else 200)
        self.end_headers()
        self.wfile.write(
            json.dumps(
                {
                    "data": {
                        "quota": 2345678 if "log" not in self.path else 4520,
                        "balance": (
                            123456789012345678 if "big" in self.path else "142.70"
                        ),
                        "today_actual_cost": "8.62",
                    }
                }
            ).encode()
        )


def run(command):
    send(app, command)
    time.sleep(0.42)


def snap(name, cmd=None):
    if cmd:
        run(cmd)
    capture(probe, app, out / (name + ".png"))


def check(**values):
    cfg = tomllib.loads((log.parent / "config.toml").read_text())
    for key, value in values.items():
        assert cfg.get(key) == value, (key, cfg.get(key))
    return cfg


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    probe = compile_probe(root)
    binary, config, _ = extract(root, "arm64", "0.1.5")
    if "pages" in sys.argv:
        with process(["--show", "--pin"], config, binary) as (app, log, _):
            wait_for(app, log, "Glass true")
            snap("first")
            time.sleep(16)
            snap("overview")
            snap("hover", "hover 92 156")
            snap("cpu", "click 80 108")
            run("click 27 28")
            snap("memory", "click 110 238")
            run("click 27 28")
            snap("network", "click 98 421")
            run("click 27 28")
            snap("settings", "click 312 29")
            snap("light-settings", "click 298 106")
            assert check()["appearance"]["light"]
            snap("light", "click 26 29")
            run("click 310 29")
            run("click 298 106")
            run("click 298 137")
            assert check()["appearance"]["reduce_transparency"]
            snap("solid", "click 28 30")
            run("solid")
            wait_for(app, log, "Glass true", 2)
            snap("restored")
            snap("refresh", "click 274 29")
            run("settings")
            snap("customize", "scroll 1")
            run("pin @memory")
            check(tray=["sys-core", "@memory"])
            run("pin @disk")
            check(tray=["sys-core", "@memory"])
            run("raise gpu-local")
            assert check()["panel_order"][0] == "gpu-local"
            run("panel @disk")
            check(panel_hidden=["@disk"])
            run("graphs")
            check(tray_graphs=True)
            snap("customized")
            run("toggle gpu-local")
            check(disabled=["gpu-local"])
            snap("single", "show")
            run("toggle gpu-local")
            check(disabled=[])
            run("hide")
            wait_for(app, log, "Closed")
            run("toggle")
            wait_for(app, log, "Panel visible=true", 2)
            snap("reopened")
            persisted = (log.parent / "config.toml").read_text()
            assert "Surface fallback" not in log.read_text()
        with process(["--show", "--pin"], persisted, binary) as (app, log, _):
            wait_for(app, log, "Glass true")
            time.sleep(2)
            snap("persisted")
            check(
                panel_hidden=["@disk"], tray=["sys-core", "@memory"], tray_graphs=True
            )
    if "accounts" in sys.argv:
        with ThreadingHTTPServer(("127.0.0.1", 0), Stub) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            base = 'disabled=["sys-core","gpu-local"]\ntray=[]\n'

            def source(name, url, kind="sub2api"):
                return f'[[sources]]\nname="{name}"\nkind="{kind}"\nurl="http://127.0.0.1:{server.server_port}/{url}"\n'

            for label, c in [
                (
                    "accounts",
                    base + source("Studio", "a") + source("Research", "b", "new-api"),
                ),
                (
                    "long",
                    base
                    + source(
                        "BigAccountWithALongNameThatMustNotOverflowThePanel", "big"
                    )
                    + source("Restricted", "deny"),
                ),
                ("empty", base),
            ]:
                with process(["--show", "--pin"], c, binary) as (app, log, _):
                    wait_for(app, log, "Glass true")
                    time.sleep(0.8)
                    snap(label)
                    if label == "accounts":
                        snap("account-detail", "click 98 109")
                        run("pin ai-proxy/Studio")
                        run("pin @today:ai-proxy/Studio")
                        check(tray=["ai-proxy/Studio", "@today:ai-proxy/Studio"])
                        run("show")
                        snap("limited", "refresh")
            server.shutdown()
    if "focus" in sys.argv:
        sp.run(
            ["python3", "scripts/focus.py", binary, out / "focus-reopen.png"],
            check=True,
        )
    if "tray" in sys.argv:
        c = config.replace(
            'tray = ["sys-core"]', 'tray=["sys-core","@network"]\ntray_graphs=true'
        )
        with process([], c, binary) as (app, log, _):
            wait_for(app, log, "Tray created")
            time.sleep(8)
            for i, (name, change) in enumerate(
                [
                    ("network", "pin @network"),
                    ("cpu", "pin @memory"),
                    ("memory", "pin sys-core"),
                    ("ram", "pin @memory"),
                    ("icon", None),
                ]
            ):
                send(app, "size")
                wait_for(app, log, "Tray rect ", i + 1)
                rect = re.findall("Tray rect ([0-9,]+)", log.read_text())[-1]
                x, y, w, h = map(int, rect.split(","))
                assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
                sp.run(
                    ["screencapture", "-x", "-R" + rect, out / f"tray-{name}.png"],
                    check=True,
                )
                if change:
                    run(change)
