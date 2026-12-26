"""Read the isolated trial archives and capture only their own application windows."""
import json
import os
import shutil
import subprocess as sp
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from measure import process, wait_for, send
from window_check import capture, compile_probe

out = Path("dist/local-trial/0.1.2").resolve()
evidence = out / "evidence"
evidence.mkdir(exist_ok=True)
requests = []


class Stub(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        requests.append(self.path)
        data = {"quota": 17 if "/stat?" in self.path else 450,
                "balance": 12.75, "today_actual_cost": "2.35"}
        if self.path.startswith("/missing/"):
            data.pop("today_actual_cost")
        if self.path.startswith("/format/"):
            data["today_actual_cost"] = "not-numeric"
        self.send_response(403 if self.path.startswith("/deny/api/log/") else 200)
        self.end_headers()
        self.wfile.write(json.dumps({"data": data}).encode())


def plain(arch, directory):
    home = directory.parent / ("home-" + arch)
    home.mkdir()
    (home / "config.toml").write_text('disabled=["codex-subscription","claude-subscription"]\n')
    env = dict(os.environ, PULSEBAR_HOME=str(home))
    result = sp.check_output(["./pulsebar", "status", "--json"], cwd=directory, env=env)
    gpu = next(s for s in json.loads(result) if s["id"] == "gpu-local")
    assert "%" in gpu["summary"]
    print(arch, "GPU title", gpu["summary"], flush=True)
    with sp.Popen(["./PulseBar.app/Contents/MacOS/pulsebar-desktop", "--show"],
                  env=env, cwd=directory) as app:
        try:
            capture(probe, app, evidence / f"{arch}-try.png")
        finally:
            app.terminate()
    (home / "config.toml").write_text("tray=[")
    for extra in [[], ["--json"]]:
        result = sp.run(["./pulsebar", "status", *extra], cwd=directory, env=env, capture_output=True)
        assert result.returncode == 2
        if extra:
            assert json.loads(result.stdout) == {"error": "invalid_config"}
    print(arch, "invalid config rejected in text and JSON mode", flush=True)


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Stub) as server:
    root = Path(tmp)
    probe = compile_probe(root)
    for arch in ("x86_64", "arm64"):
        archive = out / f"PulseBar-0.1.2-macOS-{arch}.zip"
        sp.run(["ditto", "-x", "-k", archive, root], check=True)
        folder = root / archive.stem
        plain(arch, folder)

    binary = folder / "PulseBar.app/Contents/MacOS/pulsebar-desktop"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = 'disabled=["sys-core","gpu-local","codex-subscription","claude-subscription"]\ntray=["ai-proxy/A","ai-proxy/B"] # pinned\n[appearance]\nlight=false # keep\n'

    def source(name, kind, route):
        return f'[[sources]]\nname="{name}"\nkind="{kind}"\nurl="http://127.0.0.1:{server.server_port}/{route}"\n'

    accounts = base + source("A", "new-api", "a") + source("B", "sub2api", "b")
    extra = source("C", "new-api", "deny") + source("D", "sub2api", "missing") + source("E", "sub2api", "format")
    (root / "config.toml").write_text(accounts + extra)
    result = sp.check_output([folder / "pulsebar", "status", "--json"], env=dict(os.environ, PULSEBAR_HOME=tmp))
    data = {s["name"]: s for s in json.loads(result)}
    for key, value in zip("ABCDE", ["17", "2.35", "Access denied", "Not supplied", "Invalid amount"]):
        assert data[key]["cards"][1]["value"] == value
        assert data[key]["summary"].startswith(key+" ")
    (evidence / "accounts.json").write_text(json.dumps(data, indent=2))
    requests.clear()
    with process(["--pin", "--local-click", "--timing"], accounts, binary) as (app, log, _):
        wait_for(app, log, "Snapshot open=", 2, timeout=25)
        wait_for(app, log, "Glass true")
        window = capture(probe, app, evidence / "accounts.png")
        send(app, "solid")
        wait_for(app, log, "Glass false")
        capture(probe, app, evidence / "accounts-solid.png", window)
        send(app, "solid")
        wait_for(app, log, "Glass true", 2)
        capture(probe, app, evidence / "accounts-restored.png", window)
        send(app, "refresh")
        wait_for(app, log, "Snapshot open=", 4)
        capture(probe, app, evidence / "refresh.png", window)
        assert len(requests) == 4
        send(app, "light")
        wait_for(app, log, "Config light=true")
        cfg = log.parent / "config.toml"
        assert "# keep" in cfg.read_text() and "# pinned" in cfg.read_text()
        send(app, "hide")
        wait_for(app, log, "Closed")
        send(app, "toggle")
        wait_for(app, log, "Panel visible=true", 2)
        capture(probe, app, evidence / "reopened.png")
        print("Two accounts, three error cases, live transparency both ways, early refresh, comments and reopen passed")
    server.shutdown()
