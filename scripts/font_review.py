"""Paired macOS short probes. Compare the same window with different labels."""

import json, tempfile, time
from pathlib import Path
from threading import Thread
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from tray_pairs import stats
from memory_trial import (
    counters,
    send,
    wait_for,
    process,
    panel,
    compile_probe,
    extract,
)


class Stub(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":{"quota":1250}}')


with tempfile.TemporaryDirectory() as t, ThreadingHTTPServer(
    ("127.0.0.1", 0), Stub
) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    root = Path(t)
    probe = compile_probe(root)
    binaries = {v: extract(root, "arm64", v)[0] for v in ("0.1.8", "0.1.9")}
    cases = [("0.1.8", "Team"), ("0.1.9", "Team"), ("0.1.9", "甲组")]
    for n in range(3):
        for version, name in cases[n:] + cases[:n]:
            config = f'disabled=["sys-core","gpu-local"]\ntray=[]\n[[sources]]\nname="{name}"\nkind="new-api"\nurl="http://127.0.0.1:{server.server_port}"'
            with process(
                ["--pin", "--temporary-credentials"], config, binaries[version]
            ) as (app, log, _):
                wait_for(app, log, "Snapshot open=false")
                time.sleep(0.75)
                rss = counters(app)[0]
                before = stats(app)
                start = time.monotonic()
                send(app, "toggle")
                wait_for(app, log, "Surface bytes=")
                first = time.monotonic() - start
                time.sleep(0.75)
                assert panel(probe, app)
                shown = counters(app)[0]
                after = stats(app)
                send(app, "hide")
                wait_for(app, log, "Closed")
                time.sleep(0.75)
                assert not panel(probe, app)
                print(
                    json.dumps(
                        dict(
                            round=n + 1,
                            version=version,
                            label=name,
                            rss=rss,
                            open=shown,
                            delta=shown - rss,
                            physical_delta=after[-1] - before[-1],
                            cpu_ms=after[0] - before[0],
                            surface_ms=first * 1000,
                            closed=counters(app)[0],
                        )
                    ),
                    flush=True,
                )
    server.shutdown()
