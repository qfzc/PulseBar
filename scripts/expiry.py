"""Isolated refresh deadline and screenshot checks against extracted ARM trials."""
import argparse
import hashlib
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from measure import process, send, wait_for
from window_check import capture, compile_probe

parser = argparse.ArgumentParser()
parser.add_argument("--baseline", action="store_true")
args = parser.parse_args()
version = "0.1.1" if args.baseline else "0.1.2"
out = Path("dist/local-trial")
archive = (out if args.baseline else out / version) / f"PulseBar-{version}-macOS-arm64.zip"
evidence = out / "0.1.2" / "evidence"
evidence.mkdir(exist_ok=True, parents=True)


class Handler(BaseHTTPRequestHandler):
    calls = []

    def log_message(self, *args):
        pass

    def do_GET(self):
        Handler.calls.append((self.path, time.monotonic()))
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":{"balance":42}}')


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
    root = Path(tmp)
    probe = compile_probe(root)
    subprocess.run(["ditto", "-x", "-k", archive, root], check=True)
    desktop = root / archive.stem / "PulseBar.app/Contents/MacOS/pulsebar-desktop"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    config = 'disabled=["sys-core","gpu-local"]\ntray=["ai-proxy/A","ai-proxy/B"]\n'
    for name in "AB":
        config += f'[[sources]]\nname="{name}"\nkind="custom"\nurl="http://127.0.0.1:{server.server_port}/{name}"\n'
    with process(["--show", "--pin"], config, desktop) as (app, log, _):
        wait_for(app, log, "Snapshot open=", 2, timeout=25)
        wait_for(app, log, "Panel visible=true", timeout=25)
        start = time.monotonic()
        def shot(stage):
            file = evidence / f"{version}-{stage}.png"
            capture(probe, app, file)
            return hashlib.sha256(file.read_bytes()).digest()
        original = shot("ready")
        send(app, "refresh")
        wait_for(app, log, "Snapshot open=", 4)
        time.sleep(1)
        send(app, "refresh")
        wait_for(app, log, "Snapshot open=", 6)
        blocked = shot("waiting")
        assert blocked != original
        time.sleep(max(0, start+31-time.monotonic()))
        cleared = shot("expired")
        print(version, "GETs at expiry", len(Handler.calls), "same as waiting", blocked == cleared,
              "same as ready", original == cleared, flush=True)
        assert len(Handler.calls) == 2
        assert (blocked == cleared) == args.baseline
        if not args.baseline:
            assert original == cleared
            assert log.read_text().count("Snapshot open=") == 8
        send(app, "refresh")
        wait_for(app, log, "Snapshot open=", 8 if args.baseline else 10)
        assert len(Handler.calls) == 4
        print("Refresh accepted at", round(Handler.calls[-1][1]-start,2), "s")
    server.shutdown()
