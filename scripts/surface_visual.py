"""Capture isolated real windows. Force the error branch separately."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from memory_trial import extract, process, send, wait_for, panel, compile_probe
from memory_footprint import footprint
from window_check import capture
import tempfile, threading, time, subprocess, json


class Local(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"quota":45,"balance":12.75,"today_actual_cost":2.35}')


out = Path("dist/local-trial/0.1.4/evidence").resolve()
out.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(
    ("127.0.0.1", 0), Local
) as server:
    root = Path(tmp)
    probe = compile_probe(root)
    b, c, _ = extract(root, "arm64", "0.1.4")
    threading.Thread(target=server.serve_forever, daemon=True).start()
    extra = "".join(
        f'\n[[sources]]\nname="Demo {i}"\nkind="sub2api"\nurl="http://127.0.0.1:{server.server_port}/{i}"\n'
        for i in range(6)
    )
    with process(["--pin", "--show"], c + extra, b) as (a, l, _):
        wait_for(a, l, "Glass true")
        wait_for(a, l, "Snapshot open=true", 8)
        win = capture(probe, a, out / "top.png")
        start = time.monotonic()
        peaks = []
        for i in range(121):
            time.sleep(max(0, start + i / 60 - time.monotonic()))
            send(a, f"scroll {i/120}")
            peaks.append(footprint(a))
        capture(probe, a, out / "bottom.png", win)
        send(a, "solid")
        wait_for(a, l, "Glass false")
        capture(probe, a, out / "opaque.png", win)
        send(a, "solid")
        wait_for(a, l, "Glass true", 2)
        capture(probe, a, out / "restored.png", win)
        assert "Surface fallback" not in l.read_text()
        print(
            "peak MiB", max(peaks), "submissions", l.read_text().count("Surface bytes=")
        )
    server.shutdown()
    with process(["--pin", "--show", "--fallback"], c, b) as (a, l, _):
        wait_for(a, l, "Surface fallback")
        capture(probe, a, out / "fallback.png")
    with process(["--pin"], c, b) as (a, l, _):
        wait_for(a, l, "Tray created")
        for n in range(1, 41):
            send(a, "toggle")
            wait_for(a, l, "Panel visible=true", n)
            assert panel(probe, a)
            send(a, "hide")
            wait_for(a, l, "Closed", n)
            assert panel(probe, a) is None
            if n in (1, 10, 20, 40):
                print("fast", n, footprint(a), flush=True)
        assert "Surface fallback" not in l.read_text()
        time.sleep(5)
        print("rest", footprint(a))
    subprocess.run(
        ["python3", "scripts/focus.py", b, out / "focus-reopen.png"], check=True
    )
