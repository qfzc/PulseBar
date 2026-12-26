"""Per-process notification receivers, clocks, servers and temp homes."""

import sys, tempfile, time
from pathlib import Path
from memory_trial import extract, process, send, wait_for
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from concurrent.futures import ThreadPoolExecutor


def case(wait):
    calls = []

    class Stub(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def do_GET(self):
            calls.append(time.monotonic())
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b'{"data":{"quota":42500}}')

    with tempfile.TemporaryDirectory() as t, ThreadingHTTPServer(
        ("127.0.0.1", 0), Stub
    ) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        b = (
            Path("target/release/pulsebar-desktop")
            if "dev" in sys.argv
            else extract(Path(t), "arm64", sys.argv[1])[0]
        )
        c = f'disabled=["sys-core","gpu-local"]\n[[sources]]\nname="Studio"\nkind="new-api"\nurl="http://127.0.0.1:{server.server_port}"\nbalance_alert=50000\n'
        with process(["--temporary-credentials"], c, b) as (a, l, _):
            wait_for(a, l, "Simulated threshold notification")
            cfg = l.parent / "config.toml"
            for lim in [48000, 47000]:
                cfg.write_text(c.replace("50000", str(lim)))
                time.sleep(0.45)
            time.sleep(max(0, calls[0] + wait - time.monotonic()))
            for _ in range(2):
                send(a, "toggle ai-proxy/Studio")
                time.sleep(0.45)
            time.sleep(5)
            print(
                wait,
                [round(x - calls[0], 2) for x in calls],
                l.read_text().count("Simulated threshold notification"),
                flush=True,
            )
            if "0.1.11" not in sys.argv:
                assert l.read_text().count("Simulated threshold notification") == 1
                assert len(calls) == (2 if wait == 8 else 4)
        server.shutdown()


with ThreadPoolExecutor(4) as pool:
    list(pool.map(case, [8, 27, 28, 29]))
