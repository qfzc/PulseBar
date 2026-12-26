"""macOS appearance events scoped to the extracted child, no system changes."""

from memory_trial import extract, process, send, wait_for, compile_probe
from window_check import capture
from pathlib import Path
from threading import Thread
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import time, tempfile, tomllib, re, subprocess as sp

out = Path("dist/local-trial/0.2.10/evidence")


def cmd(command):
    send(app, command)
    time.sleep(0.55)
    return tomllib.loads((log.parent / "config.toml").read_text())["appearance"]


def snap(name):
    capture(probe, app, out / (name + ".png"))


def system(style):
    prev = log.read_text().count("System light=")
    cmd("app-" + style)
    assert [l for l in log.read_text().splitlines() if l.startswith("System light=")][
        -1
    ] == "System light=" + str(style == "light").lower()
    print(
        "AppKit event",
        style,
        "changes",
        log.read_text().count("System light=") - prev,
        flush=True,
    )


def tray(style):
    cmd("size")
    rect = re.findall(r"Tray rect ([0-9,]+)", log.read_text())[-1]
    x, y, w, h = map(int, rect.split(","))
    assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
    sp.run(
        ["screencapture", "-x", "-R" + rect, out / ("mini-" + style + ".png")],
        check=True,
    )


class Local(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":{"quota":1234}}')


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(
    ("127.0.0.1", 0), Local
) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    probe = compile_probe(Path(tmp))
    b = extract(Path(tmp), "arm64", "0.2.10")[0]
    flags = ["--show", "--pin", "--temporary-credentials"]
    with process(flags, None, b) as (app, log, _):
        wait_for(app, log, "Glass true")
        time.sleep(6)
        assert "light" not in cmd("pin gpu-local")
        cmd("graphs")
        for style in ["dark", "light"]:
            system(style)
            cmd("hover 11 40")
            snap("system-" + style)
            tray(style)
            cmd("hover 95 151")
            snap("hover-" + style)
            cmd("settings")
            cmd("hover 154 26")
            snap("system-settings-" + style)
            cmd("click 291 191")
            snap("form-" + style)
            cmd("click 26 28")
            cmd("show")
        cmd("settings")
        for x, mode in [(263, False), (172, True)]:
            assert cmd(f"click {x} 104")["light"] == mode
            system("dark" if mode else "light")
            snap("forced-" + ("light" if mode else "dark"))
        assert cmd("click 291 138")["reduce_transparency"]
        cfg = cmd("click 79 104")
        assert "light" not in cfg and cfg["reduce_transparency"]
        for style in ["dark", "light"]:
            system(style)
            snap("solid-" + style)
        assert not cmd("click 291 138")["reduce_transparency"]
        cmd("hide")
        wait_for(app, log, "Closed")
        system("dark")
        cmd("toggle")
        snap("system-reopen")
    raw = f'disabled=["sys-core","gpu-local"]\n[appearance]\nlight=false # legacy\n[[sources]]\nname="团队 Alpha"\nkind="new-api"\nurl="http://127.0.0.1:{server.server_port}"\nbalance_alert=1500\n'
    with process(flags, raw, b) as (app, log, _):
        wait_for(app, log, "Simulated threshold notification")
        system("light")
        snap("alert-dark")
        (log.parent / "config.toml").write_text(
            raw.replace("light=false", "light=true")
        )
        wait_for(app, log, "Config light=true")
        system("dark")
        snap("alert-light")
        assert log.read_text().count("Simulated threshold notification") == 1
        print("Legacy preferences, hot reload and simulated balance alert passed.")
    server.shutdown()
