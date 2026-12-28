"""Run against a specified CLI binary. No key references, only local HTTP."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread


class Stub(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        case = self.path.split("/")[1]
        daily = "/api/log/" in self.path
        code = {"auth": 401, "limit": 429, "partial": 403 if daily else 200}.get(
            case, 200
        )
        if case == "offline":
            self.close_connection = True
            return
        self.send_response(code)
        self.end_headers()
        self.wfile.write(
            b'{"data":{"quota":42}}' if code == 200 else b"private-response"
        )


def check(names):
    config = 'disabled=["sys-core","gpu-local","codex-subscription","claude-subscription","antigravity-subscription","antigravity-subscription-b"]\n'
    for name in names:
        config += f'[[sources]]\nkind="new-api"\nname="{name}"\nurl="http://127.0.0.1:{server.server_port}/{name}/private-path"\n'
    Path(home, "config.toml").write_text(config + '\n[appearance]\nlanguage="en"\n')

    def run(*args):
        result = subprocess.run(
            [sys.argv[1], "status", *args],
            env=dict(
                HOME=home, LANG="en_US.UTF-8", PULSEBAR_HOME=home, NO_PROXY="*", no_proxy="*", COLUMNS="96"
            ),
            capture_output=True,
            text=True,
            timeout=15,
        )
        assert result.returncode == 0 and not result.stderr
        assert "private-" not in result.stdout and "127.0.0.1" not in result.stdout
        return result.stdout

    text = run()
    data = json.loads(run("--json"))
    assert [item["name"] for item in data] == sorted(names)
    for item in data:
        cards = item["cards"]
        name = item["name"]
        print(name, [(c["label"], c["status"]) for c in cards], flush=True)
        if name in ("ok", "partial"):
            assert (
                cards[0]["status"] == "normal"
                and cards[0]["value"] == "42"
                and cards[0]["unit"] == "quota"
            )
            assert cards[2]["value"] == "Unknown" and cards[2]["status"] == "normal"
            if name == "ok":
                assert cards[1]["value"] == "42" and cards[1]["status"] == "normal"
                continue
            error = cards[1]
            assert error["label"] == "Today (UTC)"
        else:
            assert len(cards) == 1 and cards[0]["label"] == "Unknown"
            error = cards[0]
        reason = {
            "auth": "Authentication required",
            "limit": "Rate limited",
            "partial": "Access denied",
            "offline": "Connection failed",
        }[name]
        assert (
            error["type"] == "MetricValue"
            and error["value"] == reason
            and reason in text
        )
        assert error["status"] == "warn"


with tempfile.TemporaryDirectory() as home, ThreadingHTTPServer(
    ("127.0.0.1", 0), Stub
) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        for names in [
            ["auth"],
            ["ok"],
            ["limit"],
            ["offline"],
            ["ok", "auth", "partial", "limit"],
        ]:
            check(names)
    finally:
        server.shutdown()
