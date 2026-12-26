"""Isolated CLI fixtures and manual refresh boundary for the shipped ARM zip."""
import json
import os
import subprocess
import tempfile
import time
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from measure import process, wait_for, send


class Handler(BaseHTTPRequestHandler):
    calls = []

    def log_message(self, *args):
        pass

    def do_GET(self):
        Handler.calls.append(time.monotonic())
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":{"balance":1}}')


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
    root = Path(tmp)
    zipfile = Path("dist/local-trial/0.1.2/PulseBar-0.1.2-macOS-arm64.zip")
    subprocess.run(["ditto", "-x", "-k", zipfile, root], check=True)
    directory = root / zipfile.stem
    desktop = directory / "PulseBar.app/Contents/MacOS/pulsebar-desktop"
    env = dict(os.environ, PULSEBAR_HOME=tmp)
    disabled = 'disabled=["sys-core","gpu-local","codex-subscription","claude-subscription"]\n'
    config = root / "config.toml"
    fixture = root / "session.jsonl"
    config.write_text(disabled + f'[[sources]]\nname="Demo"\nkind="codex"\npath="{fixture}"\n')
    count = {"input_tokens": 12, "output_tokens": 3}
    fixture.write_text("".join(json.dumps({"timestamp": t, "payload": {"info": {
        "last_token_usage": count, "total_token_usage": count}}}) + "\n" for t in [1, 2]))

    def status():
        return json.loads(subprocess.check_output([directory / "pulsebar", "status", "--json"], env=env))

    assert [c["value"] for c in status()[0]["cards"][:2]] == ["12", "3"]
    config.write_text(disabled + 'external=["demo"]\n')
    (root / "plugins").mkdir()
    plugin = root / "plugins/demo"
    plugin.write_text("""#!/bin/sh
read -r request
echo '[{"type":"StatusList","items":[{"title":"Test","subtitle":"","badge":"","action_id":"unsupported"}]}]'
""")
    plugin.chmod(0o700)
    assert status()[0]["cards"][0]["items"][0]["action_id"] is None
    print("Codex repeated total 12/3 counted once. External unsupported action suppressed.", flush=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/balance"
    with process([], disabled + f'[[sources]]\nname="Demo"\nkind="custom"\nurl="{url}"\n', desktop) as (app, log, _):
        wait_for(app, log, "Snapshot open=false", timeout=25)
        send(app, "refresh")
        wait_for(app, log, "Snapshot open=false", 2)
        assert len(Handler.calls) == 1
        time.sleep(30.2)
        send(app, "refresh")
        wait_for(app, log, "Snapshot open=false", 4)
        assert len(Handler.calls) == 2
        elapsed = Handler.calls[1] - Handler.calls[0]
        assert 30 <= elapsed < 60
        print(f"Early refresh cached, second GET after {elapsed:.2f} seconds, before automatic 60 s poll.")
    server.shutdown()
