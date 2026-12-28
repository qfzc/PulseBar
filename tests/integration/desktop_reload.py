"""macOS release integration tests. Uses an isolated config and loopback only."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import os
import subprocess
import tempfile
import threading
import time
import tomllib


class Stub(BaseHTTPRequestHandler):
    calls = 0

    def do_GET(self):
        Stub.calls += 1
        self.send_response(429)
        self.end_headers()
        self.wfile.write(b'{"error":"private-marker"}')

    def log_message(self, *args):
        pass


def eventually(check, reason, timeout=5):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        if check():
            return
        time.sleep(.05)
    raise AssertionError(reason)


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Stub) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    root = Path(tmp)
    cfg = root / "config.toml"
    probe = root / "plugins" / "probe"
    probe.parent.mkdir()
    probe.write_text("""#!/bin/sh
read -r line
echo $$ >> "$PULSEBAR_HOME/pids"
if test -f "$PULSEBAR_HOME/block"; then exec sleep 20; fi
echo '[]'
""")
    probe.chmod(0o700)
    active = f'''# keep this note
disabled = ["sys-core"]
cpu_alert = 100.0
external = ["probe"]
[[sources]]
name = "stub"
kind = "custom"
seconds = 30
url = "http://127.0.0.1:{server.server_port}/private-path"
'''
    cfg.write_text(active)
    log = root / "diagnostics"
    pids = root / "pids"

    def runs():
        return pids.read_text().splitlines() if pids.exists() else []

    def evidence(event, n=1):
        eventually(lambda: log.read_text().count(event) >= n, event)

    def send(command):
        print(command, file=app.stdin, flush=True)

    with log.open("w") as output, subprocess.Popen(
            ["target/release/pulsebar-desktop", "--diagnostics", "--probe"],
            stdin=subprocess.PIPE, stderr=output, text=True,
            env=dict(HOME=tmp, PULSEBAR_HOME=tmp, PATH="/usr/bin:/bin", NO_PROXY="*")) as app:
        try:
            eventually(lambda: len(runs()) == 1 and Stub.calls == 1, "initial collection")
            cfg.write_text('tray = [')
            evidence("Rejected")
            send("refresh")
            eventually(lambda: len(runs()) == 2, "refresh after invalid reload")
            cfg.write_text(active + "\n[appearance]\nlight = true\n")
            evidence("Config light=true")
            send("light")
            eventually(lambda: not tomllib.loads(cfg.read_text())["appearance"]["light"], "settings write")
            evidence("Config light=false", 2)
            assert "# keep this note" in cfg.read_text()
            send("pin-system")
            eventually(lambda: tomllib.loads(cfg.read_text()).get("tray") == [], "icon only")
            send("pin-gpu")
            send("pin-system")
            eventually(lambda: tomllib.loads(cfg.read_text()).get("tray") == ["gpu-local", "sys-core"], "two summaries")
            send("cpu-minus")
            eventually(lambda: tomllib.loads(cfg.read_text()).get("cpu_alert") == 99, "CPU adjustment")
            (root / "block").touch()
            send("refresh")
            eventually(lambda: len(runs()) == 3, "blocking plugin")
            pid = int(runs()[-1])
            start = time.monotonic()
            cfg.write_text(active.replace('["sys-core"]', '["sys-core", "external/probe"]'))

            def stopped():
                try:
                    os.kill(pid, 0)
                    return False
                except ProcessLookupError:
                    return True

            eventually(stopped, "abort in-flight plugin", 1.5)
            print("Cancellation observed after", round(time.monotonic() - start, 3), "s")
            send("refresh")
            time.sleep(.4)
            assert len(runs()) == 3
            (root / "block").unlink()
            cfg.write_text(active)
            eventually(lambda: len(runs()) == 4, "restart")
            assert Stub.calls == 1
            assert all(key not in log.read_text() for key in ("private-marker", "private-path"))
            for i in range(1, 4):
                send("toggle")
                evidence("Panel visible=true activationPolicy=1", i)
                time.sleep(.5)
                send("blur")
                evidence("Closed", i)
            assert Stub.calls == 1
            print("Refresh, recovery, settings, 429 isolation, redaction and three focus cycles passed")
        finally:
            app.terminate()
            server.shutdown()
