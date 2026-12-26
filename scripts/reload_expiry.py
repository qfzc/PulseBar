"""Hidden refresh expiry while another job is replaced and a 429 job is restarted."""
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from measure import process, wait_for, send
from window_check import capture, compile_probe


class Server(BaseHTTPRequestHandler):
    calls = []

    def log_message(self, *args):
        pass

    def do_GET(self):
        Server.calls.append(self.path)
        self.send_response(429 if self.path == "/B" else 200)
        if self.path == "/B":
            self.send_header("Retry-After", "95")
        self.end_headers()
        self.wfile.write(b'{"data":{"balance":100}}')


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Server) as http:
    root = Path(tmp)
    probe = compile_probe(root)
    out = Path("dist/local-trial/0.1.2")
    archive = out / "PulseBar-0.1.2-macOS-arm64.zip"
    subprocess.run(["ditto", "-x", "-k", archive, root], check=True)
    binary = root / archive.stem / "PulseBar.app/Contents/MacOS/pulsebar-desktop"
    threading.Thread(target=http.serve_forever, daemon=True).start()
    config = 'disabled=["sys-core","gpu-local"]\ntray=[]\n'
    for name in "ABC":
        config += (f'[[sources]]\nname="{name}"\nkind="custom"\n'
                   f'url="http://127.0.0.1:{http.server_port}/{name}"\n')
        if name == "B":
            config += "seconds=30\n"
    with process(["--pin"], config, binary) as (app, log, _):
        def samples(n):
            wait_for(app, log, "Snapshot open=false", n, timeout=35)

        samples(3)
        send(app, "refresh")
        samples(6)
        path = log.parent / "config.toml"
        path.write_text(config.replace('"gpu-local"', '"gpu-local","ai-proxy/B","ai-proxy/C"'))
        wait_for(app, log, "disabled=4")
        path.write_text(config.replace('/C"', '/replacement"'))
        samples(8)
        assert sorted(Server.calls) == ["/A", "/B", "/C", "/replacement"]
        path.write_text(path.read_text() + "\n[appearance]\nlight=true\n")
        wait_for(app, log, "Config light=true")
        samples(9)
        time.sleep(1)
        assert log.read_text().count("Snapshot open=false") == 9
        assert len(Server.calls) == 4
        send(app, "show")
        wait_for(app, log, "Panel visible=true")
        capture(probe, app, out / "evidence/hidden-expiry.png")
        print("One hidden expiry, no stale C update, B restart respected 95 s backoff, four GETs total.")
    http.shutdown()
